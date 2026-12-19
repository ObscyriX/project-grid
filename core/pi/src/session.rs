use std::collections::{HashMap, VecDeque};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::{timeout, timeout_at, Instant};

use crate::{LaunchCommand, PiError, Record, RecordReader};

#[derive(Debug, Clone)]
pub struct SessionEvent {
    pub seq: u64,
    pub at_ms: u64,
    pub kind: EventKind,
}

#[derive(Debug, Clone)]
pub enum EventKind {
    Pi(serde_json::Value),
    BadRecord(String),
    Exited {
        code: Option<i32>,
        stderr_tail: String,
    },
}

pub struct PiSession {
    control: UnboundedSender<Control>,
    state: watch::Receiver<SessionState>,
    shared: Arc<Shared>,
}

impl PiSession {
    pub async fn start(
        cmd: LaunchCommand,
    ) -> Result<(PiSession, UnboundedReceiver<SessionEvent>), PiError> {
        let mut command = tokio::process::Command::new(cmd.program);
        command
            .args(cmd.args)
            .current_dir(cmd.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        for (key, value) in cmd.env {
            command.env(key, value);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.as_std_mut().process_group(0);
        }

        let mut child = command
            .spawn()
            .map_err(|error| PiError::StartFailed(error.to_string()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| PiError::StartFailed("Pi stdin was not piped".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| PiError::StartFailed("Pi stdout was not piped".to_string()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| PiError::StartFailed("Pi stderr was not piped".to_string()))?;
        let pid = child.id();

        let (events_tx, events_rx) = mpsc::unbounded_channel();
        let (control_tx, control_rx) = mpsc::unbounded_channel();
        let (state_tx, state_rx) = watch::channel(SessionState::Running);
        let shared = Arc::new(Shared {
            waiters: Mutex::new(HashMap::new()),
            stderr: Mutex::new(VecDeque::new()),
            next_id: AtomicU64::new(1),
            next_seq: AtomicU64::new(1),
        });

        let stdout_task = tokio::spawn(read_stdout(stdout, shared.clone(), events_tx.clone()));
        let stderr_task = tokio::spawn(read_stderr(stderr, shared.clone()));
        tokio::spawn(run_session(
            child,
            pid,
            stdin,
            control_rx,
            shared.clone(),
            events_tx,
            state_tx,
            stdout_task,
            stderr_task,
        ));

        Ok((
            PiSession {
                control: control_tx,
                state: state_rx,
                shared,
            },
            events_rx,
        ))
    }

    pub async fn send(
        &self,
        mut command: serde_json::Value,
        response_timeout: Duration,
    ) -> Result<Option<serde_json::Value>, PiError> {
        if let SessionState::Ended(_) = *self.state.borrow() {
            return Err(PiError::SessionEnded);
        }

        let object = command
            .as_object_mut()
            .ok_or_else(|| PiError::Io("a Pi command must be a JSON object".to_string()))?;
        let id_number = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        let id = format!("aic-{id_number}");
        object.insert("id".to_string(), Value::String(id.clone()));

        let mut line = serde_json::to_vec(&command)
            .map_err(|error| PiError::Io(format!("could not encode Pi command: {error}")))?;
        line.push(b'\n');

        let (waiter_tx, waiter_rx) = oneshot::channel();
        let (write_tx, write_rx) = oneshot::channel();
        let deadline = Instant::now() + response_timeout;
        self.shared
            .waiters
            .lock()
            .unwrap()
            .insert(id.clone(), waiter_tx);

        if self
            .control
            .send(Control::Send {
                line,
                deadline,
                reply: write_tx,
            })
            .is_err()
        {
            self.shared.waiters.lock().unwrap().remove(&id);
            return Err(PiError::SessionEnded);
        }

        let result = timeout(response_timeout, async {
            match write_rx.await {
                Ok(Ok(())) => match waiter_rx.await {
                    Ok(result) => result,
                    Err(_) => Err(PiError::SessionEnded),
                },
                Ok(Err(error)) => Err(error),
                Err(_) => Err(PiError::SessionEnded),
            }
        })
        .await;

        match result {
            Ok(result) => {
                self.shared.waiters.lock().unwrap().remove(&id);
                result
            }
            Err(_) => {
                self.shared.waiters.lock().unwrap().remove(&id);
                Err(PiError::Timeout)
            }
        }
    }

    pub async fn prompt(&self, message: &str) -> Result<Option<serde_json::Value>, PiError> {
        self.send(
            serde_json::json!({"type": "prompt", "message": message}),
            Duration::from_secs(30),
        )
        .await
    }

    pub async fn abort(&self) -> Result<Option<serde_json::Value>, PiError> {
        self.send(
            serde_json::json!({"type": "abort"}),
            Duration::from_secs(30),
        )
        .await
    }

    pub async fn stop(mut self, grace: Duration) -> Result<Option<i32>, PiError> {
        if let SessionState::Ended(code) = *self.state.borrow() {
            return Ok(code);
        }

        let (reply_tx, reply_rx) = oneshot::channel();
        if self
            .control
            .send(Control::Stop {
                grace,
                reply: reply_tx,
            })
            .is_err()
        {
            return wait_for_exit(&mut self.state).await;
        }
        match reply_rx.await {
            Ok(code) => Ok(code),
            Err(_) => wait_for_exit(&mut self.state).await,
        }
    }
}

#[derive(Clone, Copy)]
enum SessionState {
    Running,
    Ended(Option<i32>),
}

enum Control {
    Send {
        line: Vec<u8>,
        deadline: Instant,
        reply: oneshot::Sender<Result<(), PiError>>,
    },
    Stop {
        grace: Duration,
        reply: oneshot::Sender<Option<i32>>,
    },
}

type Waiter = oneshot::Sender<Result<Option<Value>, PiError>>;

struct Shared {
    waiters: Mutex<HashMap<String, Waiter>>,
    stderr: Mutex<VecDeque<String>>,
    next_id: AtomicU64,
    next_seq: AtomicU64,
}

async fn read_stdout(
    mut stdout: tokio::process::ChildStdout,
    shared: Arc<Shared>,
    events: UnboundedSender<SessionEvent>,
) {
    let mut reader = RecordReader::new();
    let mut buffer = [0_u8; 8192];
    loop {
        let read = match stdout.read(&mut buffer).await {
            Ok(0) => break,
            Ok(read) => read,
            Err(_) => break,
        };
        for record in reader.push(&buffer[..read]) {
            dispatch_record(&shared, &events, record);
        }
    }
}

fn dispatch_record(shared: &Shared, events: &UnboundedSender<SessionEvent>, record: Record) {
    match record {
        Record::Bad(text) => send_event(shared, events, EventKind::BadRecord(text)),
        Record::Json(value) => {
            if value.get("type").and_then(Value::as_str) == Some("response") {
                if let Some(id) = value.get("id").and_then(Value::as_str) {
                    let waiter = shared.waiters.lock().unwrap().remove(id);
                    if let Some(waiter) = waiter {
                        let result = if value.get("success").and_then(Value::as_bool) == Some(false)
                        {
                            let text = value
                                .get("error")
                                .and_then(Value::as_str)
                                .unwrap_or("command rejected")
                                .to_string();
                            Err(PiError::CommandRejected(text))
                        } else {
                            Ok(value.get("data").cloned())
                        };
                        if waiter.send(result).is_ok() {
                            return;
                        }
                    }
                }
            }
            send_event(shared, events, EventKind::Pi(value));
        }
    }
}

fn send_event(shared: &Shared, events: &UnboundedSender<SessionEvent>, kind: EventKind) {
    let event = SessionEvent {
        seq: shared.next_seq.fetch_add(1, Ordering::Relaxed),
        at_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        kind,
    };
    let _ = events.send(event);
}

async fn read_stderr(mut stderr: tokio::process::ChildStderr, shared: Arc<Shared>) {
    let mut reader = BufReader::new(&mut stderr);
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = match reader.read_until(b'\n', &mut line).await {
            Ok(0) => break,
            Ok(read) => read,
            Err(_) => break,
        };
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        let mut tail = shared.stderr.lock().unwrap();
        tail.push_back(String::from_utf8_lossy(&line).into_owned());
        if tail.len() > 20 {
            tail.pop_front();
        }
        let _ = read;
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_session(
    mut child: Child,
    pid: Option<u32>,
    stdin: ChildStdin,
    mut control: UnboundedReceiver<Control>,
    shared: Arc<Shared>,
    events: UnboundedSender<SessionEvent>,
    state: watch::Sender<SessionState>,
    stdout_task: JoinHandle<()>,
    stderr_task: JoinHandle<()>,
) {
    let mut stdin = Some(stdin);
    let mut controls_open = true;
    loop {
        tokio::select! {
            status = child.wait() => {
                let code = status.ok().and_then(|status| status.code());
                finish_session(code, shared, events, state, stdout_task, stderr_task).await;
                return;
            }
            message = control.recv(), if controls_open => {
                match message {
                    Some(Control::Send {
                        line,
                        deadline,
                        reply,
                    }) => {
                        let result = match stdin.as_mut() {
                            Some(stdin) => match timeout_at(deadline, stdin.write_all(&line)).await {
                                Ok(result) => result.map_err(|error| PiError::Io(error.to_string())),
                                Err(_) => Err(PiError::Timeout),
                            },
                            None => Err(PiError::SessionEnded),
                        };
                        let _ = reply.send(result);
                    }
                    Some(Control::Stop { grace, reply }) => {
                        stdin.take();
                        let (code, forced) = match timeout(grace, child.wait()).await {
                            Ok(status) => (status.ok().and_then(|status| status.code()), false),
                            Err(_) => {
                                kill_process_tree(&mut child, pid).await;
                                let code = child.wait().await.ok().and_then(|status| status.code());
                                (code, true)
                            }
                        };
                        finish_session(code, shared, events, state, stdout_task, stderr_task).await;
                        let _ = reply.send(if forced { None } else { code });
                        return;
                    }
                    None => {
                        controls_open = false;
                        stdin.take();
                    }
                }
            }
        }
    }
}

async fn finish_session(
    code: Option<i32>,
    shared: Arc<Shared>,
    events: UnboundedSender<SessionEvent>,
    state: watch::Sender<SessionState>,
    mut stdout_task: JoinHandle<()>,
    mut stderr_task: JoinHandle<()>,
) {
    state.send_replace(SessionState::Ended(code));
    for (_, waiter) in shared.waiters.lock().unwrap().drain() {
        let _ = waiter.send(Err(PiError::SessionEnded));
    }

    let readers = async {
        let (stdout, stderr) = tokio::join!(&mut stdout_task, &mut stderr_task);
        let _ = stdout;
        let _ = stderr;
    };
    if timeout(Duration::from_secs(2), readers).await.is_err() {
        stdout_task.abort();
        stderr_task.abort();
        let _ = stdout_task.await;
        let _ = stderr_task.await;
    }

    let stderr_tail = shared
        .stderr
        .lock()
        .unwrap()
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    send_event(&shared, &events, EventKind::Exited { code, stderr_tail });
}

async fn kill_process_tree(child: &mut Child, pid: Option<u32>) {
    #[cfg(unix)]
    {
        if let Some(pid) = pid {
            let result = unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
            if result == 0 {
                return;
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(pid) = pid {
            let result = tokio::process::Command::new("taskkill")
                .args(["/T", "/F", "/PID"])
                .arg(pid.to_string())
                .status()
                .await;
            if matches!(result, Ok(status) if status.success()) {
                return;
            }
        }
    }
    #[cfg(not(any(unix, windows)))]
    let _ = pid;
    let _ = child.start_kill();
}

async fn wait_for_exit(state: &mut watch::Receiver<SessionState>) -> Result<Option<i32>, PiError> {
    loop {
        if let SessionState::Ended(code) = *state.borrow_and_update() {
            return Ok(code);
        }
        if state.changed().await.is_err() {
            return Err(PiError::SessionEnded);
        }
    }
}
