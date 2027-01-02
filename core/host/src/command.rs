use std::collections::HashMap;
use std::path::{Component, Path};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::watch;
use tokio_stream::wrappers::UnboundedReceiverStream;

use crate::{Host, HostCommand, HostError, Os, SshHost};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostCommandRequest {
    pub command: HostCommand,
    pub working_dir: String,
    pub timeout: Option<Duration>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputStream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostCommandEvent {
    Output { stream: OutputStream, text: String },
    Finished(CommandResult),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandResult {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u64,
}

pub struct HostProcess {
    pub id: String,
    pub events: UnboundedReceiverStream<HostCommandEvent>,
}

static NEXT_PROCESS: AtomicU64 = AtomicU64::new(1);
const MAX_TRACKED_PROCESSES: usize = 256;

fn processes() -> &'static Mutex<HashMap<String, watch::Sender<bool>>> {
    static PROCESSES: OnceLock<Mutex<HashMap<String, watch::Sender<bool>>>> = OnceLock::new();
    PROCESSES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_process_id() -> String {
    format!(
        "host-process-{}",
        NEXT_PROCESS.fetch_add(1, Ordering::Relaxed)
    )
}

fn resolve_local_working_dir(
    working_dir: &str,
    command_dir: Option<&str>,
) -> Result<String, HostError> {
    let root = Path::new(working_dir);
    let root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| HostError::Io(error.to_string()))?
            .join(root)
    };

    let resolved = match command_dir {
        None => root.clone(),
        Some(dir) => {
            let dir = Path::new(dir);
            if dir.is_absolute() {
                dir.to_path_buf()
            } else {
                if dir
                    .components()
                    .any(|component| matches!(component, Component::ParentDir))
                {
                    return Err(HostError::Failed(
                        "working directory escapes the supplied project or card root".into(),
                    ));
                }
                root.join(dir)
            }
        }
    };

    let root_text = root.canonicalize().unwrap_or(root.clone());
    let resolved_text = resolved.canonicalize().unwrap_or(resolved.clone());
    if resolved_text != root_text && !resolved_text.starts_with(&root_text) {
        return Err(HostError::Failed(
            "working directory escapes the supplied project or card root".into(),
        ));
    }
    Ok(resolved_text.to_string_lossy().into_owned())
}

fn resolve_remote_working_dir(
    working_dir: &str,
    command_dir: Option<&str>,
    os: Os,
) -> Result<String, HostError> {
    let separator = match os {
        Os::Linux => '/',
        Os::Windows => '\\',
    };
    let requested = match command_dir {
        None => working_dir,
        Some(dir) => dir,
    };

    if requested.is_empty() {
        return Err(HostError::Failed("working directory is empty".into()));
    }

    let absolute = match os {
        Os::Linux => requested.starts_with('/'),
        Os::Windows => {
            requested.len() >= 3
                && requested.as_bytes()[1] == b':'
                && matches!(requested.as_bytes()[2], b'\\' | b'/')
        }
    };

    let resolved = if absolute {
        requested
            .replace('/', &separator.to_string())
            .replace('\\', &separator.to_string())
    } else {
        if requested.split(['/', '\\']).any(|part| part == "..") {
            return Err(HostError::Failed(
                "working directory escapes the supplied project or card root".into(),
            ));
        }
        let mut root = working_dir
            .replace('/', &separator.to_string())
            .replace('\\', &separator.to_string());
        if !root.ends_with(separator) {
            root.push(separator);
        }
        root.push_str(requested);
        root
    };

    let root_normalized = working_dir
        .replace('/', &separator.to_string())
        .replace('\\', &separator.to_string());
    if resolved != root_normalized
        && !resolved.starts_with(&format!("{root_normalized}{}", separator))
    {
        return Err(HostError::Failed(
            "working directory escapes the supplied project or card root".into(),
        ));
    }
    Ok(resolved)
}

async fn pump_output(
    pipe: impl tokio::io::AsyncRead + Unpin,
    stream: OutputStream,
    sender: tokio::sync::mpsc::UnboundedSender<HostCommandEvent>,
) {
    let mut reader = BufReader::new(pipe);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) => break,
            Ok(_) => {
                if sender
                    .send(HostCommandEvent::Output {
                        stream,
                        text: line.clone(),
                    })
                    .is_err()
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

pub(crate) async fn spawn_local(request: HostCommandRequest) -> Result<HostProcess, HostError> {
    let mut command = request.command;
    let cwd = resolve_local_working_dir(&request.working_dir, command.cwd.as_deref())?;
    command.cwd = Some(cwd);
    spawn_resolved(command, request.timeout).await
}

async fn spawn_resolved(
    command: HostCommand,
    timeout: Option<Duration>,
) -> Result<HostProcess, HostError> {
    {
        let map = processes()
            .lock()
            .map_err(|_| HostError::Failed("process registry lock is poisoned".into()))?;
        if map.len() >= MAX_TRACKED_PROCESSES {
            return Err(HostError::Failed(
                "too many processes are tracked by the host".into(),
            ));
        }
    }
    let mut process = Command::new(&command.program);
    process
        .args(&command.args)
        .current_dir(command.cwd.as_deref().unwrap_or("."))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in &command.env {
        process.env(name, value);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        process.process_group(0);
    }
    #[cfg(windows)]
    let native_job = prepare_windows_job();
    #[cfg(unix)]
    let native_job: Option<()> = None;

    let mut child = process.spawn().map_err(|error| {
        HostError::Io(format!(
            "failed to start '{}' in '{}': {error}",
            command.program,
            command.cwd.as_deref().unwrap_or(".")
        ))
    })?;
    #[cfg(windows)]
    let native_job = assign_windows_job(&child, native_job);
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let id = next_process_id();
    let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel();
    let (stop_tx, mut stop_rx) = watch::channel(false);

    {
        let mut map = processes()
            .lock()
            .map_err(|_| HostError::Failed("process registry lock is poisoned".into()))?;
        map.insert(id.clone(), stop_tx);
    }

    if let Some(stdout) = stdout {
        let tx = event_tx.clone();
        tokio::spawn(pump_output(stdout, OutputStream::Stdout, tx));
    }
    if let Some(stderr) = stderr {
        let tx = event_tx.clone();
        tokio::spawn(pump_output(stderr, OutputStream::Stderr, tx));
    }

    let process_id = id.clone();
    let timeout = timeout;
    let event_tx_wait = event_tx.clone();
    tokio::spawn(async move {
        let start = Instant::now();
        let status = if let Some(timeout) = timeout {
            tokio::select! {
                status = child.wait() => (status, false, false),
                changed = stop_rx.changed() => {
                    if changed.is_ok() && *stop_rx.borrow() {
                        terminate_child(&mut child, pid, native_job.as_ref()).await;
                        (wait_after_termination(&mut child).await, false, true)
                    } else {
                        (child.wait().await, false, false)
                    }
                }
                _ = tokio::time::sleep(timeout) => {
                    terminate_child(&mut child, pid, native_job.as_ref()).await;
                    (wait_after_termination(&mut child).await, true, false)
                }
            }
        } else {
            tokio::select! {
                status = child.wait() => (status, false, false),
                changed = stop_rx.changed() => {
                    if changed.is_ok() && *stop_rx.borrow() {
                        terminate_child(&mut child, pid, native_job.as_ref()).await;
                        (wait_after_termination(&mut child).await, false, true)
                    } else {
                        (child.wait().await, false, false)
                    }
                }
            }
        };

        let (status, timed_out, _stopped) = status;
        let exit_code = status.ok().and_then(|status| status.code());
        let _ = event_tx_wait.send(HostCommandEvent::Finished(CommandResult {
            exit_code,
            timed_out,
            duration_ms: start.elapsed().as_millis().try_into().unwrap_or(u64::MAX),
        }));
        #[cfg(windows)]
        close_windows_job(native_job);
        if let Ok(mut map) = processes().lock() {
            map.remove(&process_id);
        }
    });

    Ok(HostProcess {
        id,
        events: UnboundedReceiverStream::new(event_rx),
    })
}

#[cfg(windows)]
#[derive(Clone, Copy)]
struct WindowsJobHandle(isize);

#[cfg(windows)]
unsafe fn create_windows_job() -> Option<WindowsJobHandle> {
    use std::ffi::c_void;
    use std::ptr;
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};

    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> HANDLE;
    }

    let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        None
    } else {
        Some(WindowsJobHandle(handle as isize))
    }
}

#[cfg(windows)]
fn prepare_windows_job() -> Option<WindowsJobHandle> {
    unsafe { create_windows_job() }
}

#[cfg(windows)]
fn assign_windows_job(child: &Child, job: Option<WindowsJobHandle>) -> Option<WindowsJobHandle> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;

    let Some(job) = job else {
        return None;
    };
    let Some(child_handle) = child.raw_handle() else {
        unsafe {
            let _ = CloseHandle(job.0 as *mut c_void);
        }
        return None;
    };
    let assigned =
        unsafe { AssignProcessToJobObject(job.0 as *mut c_void, child_handle as *mut c_void) };
    if assigned == 0 {
        unsafe {
            let _ = CloseHandle(job.0 as *mut c_void);
        }
        None
    } else {
        Some(job)
    }
}

#[cfg(windows)]
fn terminate_windows_job(job: WindowsJobHandle) -> bool {
    use std::ffi::c_void;
    use windows_sys::Win32::System::JobObjects::TerminateJobObject;
    unsafe { TerminateJobObject(job.0 as *mut c_void, 1) != 0 }
}

#[cfg(windows)]
fn close_windows_job(job: Option<WindowsJobHandle>) {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    if let Some(job) = job {
        unsafe {
            let _ = CloseHandle(job.0 as *mut c_void);
        }
    }
}

async fn terminate_child(
    child: &mut Child,
    pid: Option<u32>,
    #[cfg(unix)] _job: Option<&()>,
    #[cfg(windows)] job: Option<&WindowsJobHandle>,
) {
    #[cfg(unix)]
    if let Some(pid) = pid {
        unsafe {
            let _ = libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    {
        let _ = pid;
        let terminated = job.copied().is_some_and(|job| terminate_windows_job(job));
        if !terminated {
            let _ = child.kill().await;
        }
    }
    #[cfg(unix)]
    {
        let _ = child.kill().await;
    }
}

async fn wait_after_termination(child: &mut Child) -> std::io::Result<std::process::ExitStatus> {
    match tokio::time::timeout(Duration::from_secs(2), child.wait()).await {
        Ok(status) => status,
        Err(_) => {
            let _ = child.start_kill();
            Err(std::io::Error::other(
                "process did not exit after termination",
            ))
        }
    }
}

pub(crate) async fn spawn_ssh(
    host: &SshHost,
    mut request: HostCommandRequest,
) -> Result<HostProcess, HostError> {
    let cwd = resolve_remote_working_dir(
        &request.working_dir,
        request.command.cwd.as_deref(),
        host.target.os,
    )?;
    request.command.cwd = Some(cwd);
    request.command = host.wrap(request.command)?;
    spawn_resolved(request.command, request.timeout).await
}

pub(crate) fn stop_process(id: &str) -> Result<(), HostError> {
    let map = processes()
        .lock()
        .map_err(|_| HostError::Failed("process registry lock is poisoned".into()))?;
    let sender = map
        .get(id)
        .ok_or_else(|| HostError::Failed("process is not running".into()))?;
    sender
        .send(true)
        .map_err(|_| HostError::Failed("process is no longer running".into()))
}
