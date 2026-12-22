use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::approvals::ApprovalGate;
use aic_agent::{
    Agent, AgentError, AgentEvent, AgentSpec, AgentTap, ApprovalDecision, ApprovalMode,
    ApprovalRequest, ApprovalRisk, CommandWrapper, Engine, ModelInfo, TapKind,
};
use aic_coord::{problem_message, report_message, Block, WorkerInfo};
use aic_debug::{DebugLog, Direction, Entry, Level};
use aic_host::{Host, HostCommand, LocalHost, Os, SshHost, SshTarget};
use aic_pi::PiEngine;
use aic_store::{is_thinking_level, parse_plan, Card, CardFile, Device, NewCard, Project, Store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{broadcast, mpsc::UnboundedReceiver, Mutex as AsyncMutex};

/// How long recent token samples count toward the rolling tokens-per-second rate.
const TOKEN_RATE_WINDOW: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardState {
    Stopped,
    Idle,
    Running,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunningTool {
    pub call_id: String,
    pub name: String,
    pub args: Value,
    pub started_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardStatus {
    pub state: CardState,
    /// What the agent is doing now, in a few words. None when idle or stopped.
    pub action: Option<String>,
    pub cost: f64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Rolling token throughput during an active run; 0.0 when not running.
    #[serde(default)]
    pub tokens_per_sec: f64,
    pub running_tools: Vec<RunningTool>,
    pub last_reply: Option<String>,
    /// The number of the last event in the card's log.
    pub last_seq: u64,
    /// Why the card failed, when it did.
    pub detail: Option<String>,
    /// What the provider said when the model call of the last run failed. Cleared when the next run starts.
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssignmentStatus {
    Sent,
    Reported,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assignment {
    pub id: u64,
    pub project: String,
    pub lead: String,
    pub worker: String,
    pub task: String,
    pub status: AssignmentStatus,
    pub created_ms: u64,
    pub finished_ms: Option<u64>,
}

/// One logged event on its way to live subscribers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub project: String,
    pub card: String,
    pub seq: u64,
    pub at_ms: u64,
    pub event: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid: {0}")]
    Invalid(String),
    #[error("limit reached: {0}")]
    Limit(String),
    #[error("agent: {0}")]
    Agent(String),
    #[error("store: {0}")]
    Store(String),
}

/// Chooses the device a card runs on.
pub trait HostProvider: Send + Sync {
    fn host_for(&self, project: &Project, card: &Card) -> Result<Arc<dyn Host>, String>;
}

/// "local" gives this device; any other name is looked up in the project's devices and reached over SSH.
pub struct DefaultHosts;

impl HostProvider for DefaultHosts {
    fn host_for(&self, project: &Project, card: &Card) -> Result<Arc<dyn Host>, String> {
        if card.device == "local" {
            return Ok(Arc::new(LocalHost));
        }
        let device = project
            .devices
            .iter()
            .find(|device| device.id == card.device)
            .ok_or_else(|| format!("device '{}'", card.device))?;
        let os = Os::parse(&device.os).map_err(|error| error.to_string())?;
        Ok(Arc::new(SshHost {
            target: SshTarget {
                host: device.host.clone(),
                os,
            },
        }))
    }
}

pub struct RuntimeOptions {
    /// Engines by the name a card uses, for example "pi".
    pub engines: HashMap<String, Arc<dyn Engine>>,
    /// The command that starts each engine on this device, for example "pi" -> ["pi"].
    /// A device's own `engine_command` wins for cards on that device.
    pub engine_commands: HashMap<String, Vec<String>>,
    pub hosts: Arc<dyn HostProvider>,
    /// Assignments one lead may make between two human messages to it.
    pub max_chain: u32,
    /// How long a stopping agent gets before it is killed.
    pub stop_grace: Duration,
    /// How long to wait before each automatic restart of an agent on another device that ended
    /// unexpectedly. Its length is how many restarts in a row are tried. Empty means never restart.
    pub restart_delays: Vec<Duration>,
    /// Where debug mode writes. `DebugLog::off()` unless the program was started in debug mode.
    pub debug: aic_debug::DebugLog,
}

impl RuntimeOptions {
    /// The usual setup: the Pi engine started with `engine_command`, `DefaultHosts`,
    /// a chain cap of 20 and a stop grace of 5 seconds.
    pub fn with_pi(engine_command: Vec<String>) -> RuntimeOptions {
        RuntimeOptions {
            engines: HashMap::from([("pi".to_string(), Arc::new(PiEngine) as Arc<dyn Engine>)]),
            engine_commands: HashMap::from([("pi".to_string(), engine_command)]),
            hosts: Arc::new(DefaultHosts),
            max_chain: 20,
            stop_grace: Duration::from_secs(5),
            restart_delays: vec![
                Duration::from_secs(2),
                Duration::from_secs(5),
                Duration::from_secs(10),
            ],
            debug: aic_debug::DebugLog::off(),
        }
    }
}

/// What checking a device found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceCheck {
    pub ok: bool,
    /// The first line the engine printed for `--version`.
    pub engine: Option<String>,
    pub error: Option<String>,
}

impl Runtime {
    /// Runs the engine's command with `--version` on a device: "local" or one of the project's.
    pub async fn check_device(
        &self,
        project: &str,
        device: &str,
    ) -> Result<DeviceCheck, RuntimeError> {
        let project_data = self
            .inner
            .store
            .load_project(project)
            .map_err(map_store_error)?;
        let device_data = if device == "local" {
            None
        } else {
            Some(
                project_data
                    .devices
                    .iter()
                    .find(|candidate| candidate.id == device)
                    .ok_or_else(|| RuntimeError::NotFound(format!("device '{device}'")))?,
            )
        };
        let engine_command = device_data
            .and_then(|device| device.engine_command.clone())
            .or_else(|| self.inner.options.engine_commands.get("pi").cloned())
            .ok_or_else(|| RuntimeError::NotFound("command for engine 'pi'".to_string()))?;
        let Some(program) = engine_command.first() else {
            return Err(RuntimeError::Invalid(
                "empty command for engine 'pi'".to_string(),
            ));
        };
        let temporary = Card {
            id: "device-check".to_string(),
            name: "Device check".to_string(),
            engine: "pi".to_string(),
            device: device.to_string(),
            working_dir: None,
            model: None,
            tools: None,
            thinking: None,
            parent: None,
            replace_system_prompt: false,
            created_by: "runtime".to_string(),
            position: None,
            depends_on: Vec::new(),
        };
        let host = self
            .inner
            .options
            .hosts
            .host_for(&project_data, &temporary)
            .map_err(RuntimeError::NotFound)?;
        let wrapped = host
            .wrap(HostCommand {
                program: program.clone(),
                args: engine_command
                    .iter()
                    .skip(1)
                    .cloned()
                    .chain(std::iter::once("--version".to_string()))
                    .collect(),
                cwd: None,
                env: Vec::new(),
            })
            .map_err(|error| RuntimeError::Agent(error.to_string()))?;

        let mut command = tokio::process::Command::new(&wrapped.program);
        command
            .args(&wrapped.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(cwd) = &wrapped.cwd {
            command.current_dir(cwd);
        }
        for (name, value) in &wrapped.env {
            command.env(name, value);
        }
        let check = match command.spawn() {
            Err(error) => DeviceCheck {
                ok: false,
                engine: None,
                error: Some(error.to_string()),
            },
            Ok(child) => {
                match tokio::time::timeout(Duration::from_secs(20), child.wait_with_output()).await
                {
                    Err(_) => DeviceCheck {
                        ok: false,
                        engine: None,
                        error: Some("device check took too long".to_string()),
                    },
                    Ok(Err(error)) => DeviceCheck {
                        ok: false,
                        engine: None,
                        error: Some(error.to_string()),
                    },
                    Ok(Ok(output)) if output.status.success() => DeviceCheck {
                        ok: true,
                        engine: String::from_utf8_lossy(&output.stdout)
                            .lines()
                            .next()
                            .map(str::trim)
                            .map(str::to_string),
                        error: None,
                    },
                    Ok(Ok(output)) => {
                        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                        let error = if stderr.is_empty() {
                            format!("engine command exited with {}", output.status)
                        } else {
                            stderr
                        };
                        DeviceCheck {
                            ok: false,
                            engine: None,
                            error: Some(error),
                        }
                    }
                }
            }
        };
        if self.inner.options.debug.enabled() {
            self.inner.options.debug.log(
                Entry::new(
                    if check.ok { Level::Info } else { Level::Warn },
                    "device.check",
                    format!(
                        "Device {} check is {}: {}.",
                        device,
                        if check.ok { "ok" } else { "failed" },
                        check
                            .engine
                            .as_deref()
                            .or(check.error.as_deref())
                            .unwrap_or("no output")
                    ),
                )
                .project(project)
                .data(json!({
                    "device": device,
                    "ok": check.ok,
                    "engine": check.engine,
                    "error": check.error
                })),
            );
        }
        Ok(check)
    }
}

impl Runtime {
    /// Copies the notes, detailed notes and plan of every card on another device into the
    /// project folder, so they can be saved with git. Returns the IDs of the cards it copied.
    pub async fn sync_remote_files(&self, project: &str) -> Result<Vec<String>, RuntimeError> {
        self.inner.sync_remote_files(project).await
    }

    /// The scripts a card can use: shared ones first, then its own. Read from the card's device.
    pub async fn scripts(
        &self,
        project: &str,
        card: &str,
    ) -> Result<Vec<aic_store::Script>, RuntimeError> {
        self.inner.scripts(project, card).await
    }
}

pub struct Runtime {
    inner: Arc<RuntimeInner>,
}

struct RuntimeInner {
    store: Arc<Store>,
    options: RuntimeOptions,
    slots: Mutex<HashMap<(String, String), Arc<CardSlot>>>,
    live: broadcast::Sender<Envelope>,
    assignments: Mutex<Vec<Assignment>>,
    next_assignment: AtomicU64,
    approvals: Arc<ApprovalGate>,
    active_chats: Mutex<HashMap<(String, String), tokio::sync::oneshot::Sender<()>>>,
}

struct CardSlot {
    project: String,
    card: String,
    event_lock: Mutex<()>,
    lifecycle: AsyncMutex<()>,
    agent: AsyncMutex<Option<Box<dyn Agent>>>,
    data: Mutex<CardData>,
}

struct CardData {
    status: CardStatus,
    active: bool,
    starting: bool,
    stopping: bool,
    pending_restart: bool,
    restart_tries: usize,
    restart_generation: u64,
    pending_drop_restart: bool,
    chain_count: u32,
    /// How many fresh sessions were started for the card. The session ID gets
    /// a suffix from it, so a new session does not continue the old chat.
    session_generation: u64,
    last_plan: Option<String>,
    paths: Option<ResolvedPaths>,
    open_assignments: Vec<u64>,
    assignment_replies: Vec<String>,
    run_model_error: bool,
    /// Recent actual output-token usage samples: (when, tokens).
    token_samples: Vec<(Instant, f64)>,
    /// Recent streamed text/thinking characters used as a live estimate: (when, chars).
    delta_samples: Vec<(Instant, f64)>,
    /// Detects consecutive identical tool calls and triggers an automatic abort.
    loop_guard: LoopGuard,
}

#[derive(Clone)]
struct ResolvedPaths {
    project: String,
    card: String,
    debug: DebugLog,
    chat_dir: PathBuf,
    working_dir: PathBuf,
    prompt: PathBuf,
    system_prompt: PathBuf,
    notes: PathBuf,
    notes_detail: PathBuf,
    plan: PathBuf,
    shared_scripts: PathBuf,
    scripts: PathBuf,
    host: Option<Arc<dyn Host>>,
}

struct CardDebugTap {
    debug: DebugLog,
    project: String,
    card: String,
    slot: Arc<CardSlot>,
}

impl fmt::Debug for CardDebugTap {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CardDebugTap")
            .field("project", &self.project)
            .field("card", &self.card)
            .finish()
    }
}

impl AgentTap for CardDebugTap {
    fn record(&self, kind: TapKind, text: &str) {
        let (direction, event, msg) = match kind {
            TapKind::Launch => (
                Direction::Launch,
                Some("engine.launch"),
                "The engine was launched.",
            ),
            TapKind::ToEngine => (Direction::ToEngine, None, ""),
            TapKind::FromEngine => (Direction::FromEngine, None, ""),
            TapKind::Exit => (Direction::Exit, Some("engine.exit"), "The engine exited."),
        };
        self.debug
            .engine(&self.project, &self.card, direction, text);
        let Some(event) = event else {
            return;
        };
        let data = serde_json::from_str(text).unwrap_or_else(|_| json!({"record": text}));
        let level = if kind == TapKind::Exit
            && !self
                .slot
                .data
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .stopping
        {
            Level::Error
        } else {
            Level::Info
        };
        let msg = match kind {
            TapKind::Launch => data
                .get("program")
                .and_then(Value::as_str)
                .map(|program| format!("The engine started {}.", program))
                .unwrap_or_else(|| "The engine started.".to_string()),
            TapKind::Exit => format!(
                "The engine of {} ended with code {}: {}.",
                self.card,
                data.get("code")
                    .map(Value::to_string)
                    .unwrap_or_else(|| "null".to_string()),
                data.get("stderr").and_then(Value::as_str).unwrap_or("")
            ),
            _ => msg.to_string(),
        };
        self.debug.log(
            Entry::new(level, event, msg)
                .card(&self.project, &self.card)
                .data(data),
        );
    }
}

struct HostWrapper(Arc<dyn Host>);

impl fmt::Debug for HostWrapper {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HostWrapper")
            .field("host", &self.0.label())
            .finish()
    }
}

impl CommandWrapper for HostWrapper {
    fn wrap(
        &self,
        program: &str,
        args: &[String],
        cwd: &str,
        env: &[(String, String)],
    ) -> Result<(String, Vec<String>), String> {
        let wrapped = self
            .0
            .wrap(HostCommand {
                program: program.to_string(),
                args: args.to_vec(),
                cwd: Some(cwd.to_string()),
                env: env.to_vec(),
            })
            .map_err(|error| error.to_string())?;
        Ok((wrapped.program, wrapped.args))
    }
}

/// A live chunk emitted while a project chat turn is running.
#[derive(Debug, Clone)]
pub enum AskOnceEvent {
    ThinkingDelta(String),
    TextDelta(String),
}

/// The final outcome of a single project chat turn.
#[derive(Debug, Clone)]
pub struct AskOnceResult {
    pub reply: String,
    pub thinking: String,
    pub aborted: bool,
}

impl Runtime {
    pub fn new(store: Arc<Store>, options: RuntimeOptions) -> Arc<Runtime> {
        let (live, _) = broadcast::channel(4096);
        Arc::new(Runtime {
            inner: Arc::new(RuntimeInner {
                store,
                options,
                slots: Mutex::new(HashMap::new()),
                live,
                assignments: Mutex::new(Vec::new()),
                next_assignment: AtomicU64::new(1),
                approvals: Arc::new(ApprovalGate::new(ApprovalMode::Auto)),
                active_chats: Mutex::new(HashMap::new()),
            }),
        })
    }

    pub fn approvals(&self) -> Arc<ApprovalGate> {
        self.inner.approvals.clone()
    }

    /// Signals an active project chat turn to abort its engine run immediately.
    pub fn abort_project_chat(&self, project: &str, chat_id: &str) -> bool {
        let sender = self
            .inner
            .active_chats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&(project.to_string(), chat_id.to_string()));
        if let Some(tx) = sender {
            let _ = tx.send(());
            true
        } else {
            false
        }
    }

    /// Runs a single conversational turn on the configured engine without creating
    /// a canvas card (used by the right-side Project Assistant chat).
    pub async fn ask_once(
        &self,
        project: &str,
        chat_id: &str,
        model: Option<String>,
        thinking: Option<String>,
        system_prompt: &str,
        message: &str,
    ) -> Result<AskOnceResult, RuntimeError> {
        self.ask_once_streaming(
            project,
            chat_id,
            model,
            thinking,
            system_prompt,
            message,
            None,
        )
        .await
    }

    /// Same as [`Self::ask_once`], optionally forwarding live thinking and text deltas
    /// and supporting immediate cancellation via [`Self::abort_project_chat`].
    #[allow(clippy::too_many_arguments)]
    pub async fn ask_once_streaming(
        &self,
        project: &str,
        chat_id: &str,
        model: Option<String>,
        thinking: Option<String>,
        system_prompt: &str,
        message: &str,
        on_event: Option<tokio::sync::mpsc::UnboundedSender<AskOnceEvent>>,
    ) -> Result<AskOnceResult, RuntimeError> {
        let project_data = self
            .inner
            .store
            .load_project(project)
            .map_err(|err| RuntimeError::Store(err.to_string()))?;
        let engine_name = project_data
            .cards
            .first()
            .map(|c| c.engine.as_str())
            .unwrap_or("pi");
        let engine = self
            .inner
            .options
            .engines
            .get(engine_name)
            .cloned()
            .ok_or_else(|| RuntimeError::NotFound(format!("engine '{engine_name}'")))?;
        let engine_command = self
            .inner
            .options
            .engine_commands
            .get(engine_name)
            .cloned()
            .ok_or_else(|| RuntimeError::NotFound(format!("command for engine '{engine_name}'")))?;

        let chats_dir = self.inner.store.project_dir(project).join("chats");
        std::fs::create_dir_all(&chats_dir)
            .map_err(|err| RuntimeError::Agent(err.to_string()))?;
        let prompt_file = chats_dir.join(format!("{chat_id}.system-prompt.md"));
        std::fs::write(&prompt_file, system_prompt)
            .map_err(|err| RuntimeError::Agent(err.to_string()))?;

        let working_dir = project_data
            .working_dir
            .clone()
            .unwrap_or_else(|| self.inner.store.project_dir(project).join("work"));
        std::fs::create_dir_all(&working_dir)
            .map_err(|err| RuntimeError::Agent(err.to_string()))?;

        let spec = AgentSpec {
            engine_command,
            working_dir,
            session_id: format!("assistant-{chat_id}-{}", now_ms()),
            session_dir: chats_dir,
            model,
            tools: None,
            thinking,
            system_prompt_file: Some(prompt_file),
            replace_system_prompt: true,
            skill_dirs: Vec::new(),
            env: Vec::new(),
            wrapper: None,
            tap: None,
        };

        let (agent, mut events) = engine
            .start(spec)
            .await
            .map_err(|err| map_agent_error("start", err))?;

        let chat_key = (project.to_string(), chat_id.to_string());
        let (abort_tx, mut abort_rx) = tokio::sync::oneshot::channel::<()>();
        {
            let mut active = self
                .inner
                .active_chats
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(prev) = active.insert(chat_key.clone(), abort_tx) {
                let _ = prev.send(());
            }
        }

        if let Err(err) = agent.send(message).await {
            self.inner
                .active_chats
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .remove(&chat_key);
            let _ = agent.stop(self.inner.options.stop_grace).await;
            return Err(map_agent_error("send", err));
        }

        let mut reply = String::new();
        let mut thinking_text = String::new();
        let mut model_error: Option<String> = None;
        let mut aborted = false;

        let result = tokio::time::timeout(Duration::from_secs(180), async {
            loop {
                tokio::select! {
                    _ = &mut abort_rx => {
                        aborted = true;
                        let _ = agent.abort().await;
                        break;
                    }
                    maybe_event = events.recv() => {
                        let Some(event) = maybe_event else {
                            break;
                        };
                        match event {
                            AgentEvent::ThinkingDelta { text } => {
                                thinking_text.push_str(&text);
                                if let Some(tx) = &on_event {
                                    let _ = tx.send(AskOnceEvent::ThinkingDelta(text));
                                }
                            }
                            AgentEvent::TextDelta { text } => {
                                reply.push_str(&text);
                                if let Some(tx) = &on_event {
                                    let _ = tx.send(AskOnceEvent::TextDelta(text));
                                }
                            }
                            AgentEvent::AssistantMessage { text } => reply = text,
                            AgentEvent::ModelError { text } => model_error = Some(text),
                            AgentEvent::RunSettled { aborted: was_aborted } => {
                                if was_aborted {
                                    aborted = true;
                                }
                                break;
                            }
                            AgentEvent::Exited { .. } => break,
                            _ => {}
                        }
                    }
                }
            }
        })
        .await;

        self.inner
            .active_chats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&chat_key);
        let _ = agent.stop(self.inner.options.stop_grace).await;

        if result.is_err() {
            return Err(RuntimeError::Agent("assistant reply timed out".to_string()));
        }
        if let Some(err) = model_error {
            return Err(RuntimeError::Agent(err));
        }
        Ok(AskOnceResult {
            reply,
            thinking: thinking_text,
            aborted,
        })
    }

    pub fn store(&self) -> &Store {
        &self.inner.store
    }

    /// The debug log this runtime writes to; off unless debug mode is on.
    pub fn debug(&self) -> &aic_debug::DebugLog {
        &self.inner.options.debug
    }

    /// Every event of every card, as it is logged.
    pub fn subscribe(&self) -> broadcast::Receiver<Envelope> {
        self.inner.live.subscribe()
    }

    pub async fn start_card(&self, project: &str, card: &str) -> Result<(), RuntimeError> {
        self.inner.start_card(project, card).await
    }

    pub async fn send(&self, project: &str, card: &str, text: &str) -> Result<(), RuntimeError> {
        self.inner.send(project, card, text, true).await
    }

    pub async fn abort(&self, project: &str, card: &str) -> Result<(), RuntimeError> {
        self.inner.abort(project, card).await
    }

    pub async fn stop_card(&self, project: &str, card: &str) -> Result<(), RuntimeError> {
        self.inner.stop_card(project, card).await
    }

    pub async fn restart_card(&self, project: &str, card: &str) -> Result<(), RuntimeError> {
        self.inner.restart_card(project, card).await
    }

    /// Stops the card if it is running, then starts it on a fresh chat session;
    /// its notes, plan and scripts stay on disk.
    pub async fn new_session(&self, project: &str, card: &str) -> Result<(), RuntimeError> {
        self.inner.new_session(project, card).await
    }

    /// Stops every card of a project, for example before the project is pulled or removed.
    pub async fn stop_project(&self, project: &str) {
        let cards = self
            .inner
            .store
            .load_project(project)
            .map(|project| project.cards)
            .unwrap_or_default();
        for card in cards {
            let _ = self.inner.stop_card(project, &card.id).await;
        }
    }

    /// Clears stopped/failed/aborted display state and stale open assignments on all
    /// non-running cards in `project`, leaving chat history and files on disk untouched.
    pub async fn reset_project_status(&self, project: &str) -> Result<Vec<String>, RuntimeError> {
        let project_data = self
            .inner
            .store
            .load_project(project)
            .map_err(|error| RuntimeError::Store(error.to_string()))?;
        let mut cleared = Vec::new();
        for card in &project_data.cards {
            let slot = self.inner.slot_for(project, &card.id)?;
            let (is_running, next_state, open_ids) = {
                let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                if data.status.state == CardState::Running {
                    continue;
                }
                let next_state = if data.active {
                    CardState::Idle
                } else {
                    CardState::Stopped
                };
                data.status.state = next_state;
                data.status.detail = None;
                data.status.action = None;
                data.status.last_error = None;
                data.status.last_reply = None;
                data.status.running_tools.clear();
                data.pending_restart = false;
                let open_ids = std::mem::take(&mut data.open_assignments);
                data.assignment_replies.clear();
                (false, next_state, open_ids)
            };
            if !is_running {
                for id in open_ids {
                    self.inner
                        .finish_assignment(id, AssignmentStatus::Failed);
                }
                let _ = self.inner.record_event(
                    &slot,
                    json!({"type": "state", "state": next_state, "detail": Value::Null}),
                );
                cleared.push(card.id.clone());
            }
        }
        Ok(cleared)
    }

    /// Resets every card's chat session in `project` (`new_session`), keeping notes, plan,
    /// and scripts on disk.
    pub async fn reset_project_chats(&self, project: &str) -> Result<Vec<String>, RuntimeError> {
        let project_data = self
            .inner
            .store
            .load_project(project)
            .map_err(|error| RuntimeError::Store(error.to_string()))?;
        let mut reset = Vec::new();
        for card in &project_data.cards {
            self.inner.new_session(project, &card.id).await?;
            reset.push(card.id.clone());
        }
        Ok(reset)
    }

    pub async fn shutdown(&self) {
        let slots: Vec<(String, String)> = self
            .inner
            .slots
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .keys()
            .cloned()
            .collect();
        for (project, card) in slots {
            let _ = self.inner.stop_card(&project, &card).await;
        }
    }

    pub fn status(&self, project: &str, card: &str) -> Result<CardStatus, RuntimeError> {
        let slot = self.inner.slot_for(project, card)?;
        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
        update_tokens_per_sec(&mut data, Instant::now());
        Ok(data.status.clone())
    }

    /// True when any card of the project has an agent process running.
    pub fn any_running(&self, project: &str) -> bool {
        self.inner
            .slots
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .any(|((candidate, _), slot)| {
                candidate == project
                    && slot
                        .data
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .active
            })
    }

    pub fn assignments(&self, project: &str) -> Vec<Assignment> {
        self.inner
            .assignments
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .filter(|assignment| assignment.project == project)
            .cloned()
            .collect()
    }

    pub async fn models(&self, project: &str, card: &str) -> Result<Vec<ModelInfo>, RuntimeError> {
        self.inner.models(project, card).await
    }

    pub async fn set_model(
        &self,
        project: &str,
        card: &str,
        provider: &str,
        id: &str,
    ) -> Result<(), RuntimeError> {
        self.inner.set_model(project, card, provider, id).await
    }

    pub async fn set_thinking(
        &self,
        project: &str,
        card: &str,
        thinking: Option<String>,
    ) -> Result<(), RuntimeError> {
        self.inner.set_thinking(project, card, thinking).await
    }

    /// The whole system prompt the card's agent is given: its own prompt, then the tool's rules.
    pub async fn system_prompt(&self, project: &str, card: &str) -> Result<String, RuntimeError> {
        self.inner.system_prompt(project, card).await
    }

    pub async fn set_prompt(
        &self,
        project: &str,
        card: &str,
        text: &str,
    ) -> Result<(), RuntimeError> {
        self.inner.set_prompt(project, card, text).await
    }

    pub async fn card_file(
        &self,
        project: &str,
        card: &str,
        file: CardFile,
    ) -> Result<String, RuntimeError> {
        self.inner.card_file(project, card, file).await
    }
}

impl RuntimeInner {
    fn project_and_card(&self, project: &str, card: &str) -> Result<(Project, Card), RuntimeError> {
        let project_data = self.store.load_project(project).map_err(map_store_error)?;
        let card_data = project_data
            .cards
            .iter()
            .find(|candidate| candidate.id == card)
            .cloned()
            .ok_or_else(|| RuntimeError::NotFound(card.to_string()))?;
        Ok((project_data, card_data))
    }

    fn slot_for(&self, project: &str, card: &str) -> Result<Arc<CardSlot>, RuntimeError> {
        self.project_and_card(project, card)?;
        let key = (project.to_string(), card.to_string());
        let mut slots = self.slots.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(slot) = slots.get(&key) {
            return Ok(slot.clone());
        }
        let last_seq = self
            .store
            .read_events(project, card, 0)
            .map_err(map_store_error)?
            .last()
            .map(|event| event.seq)
            .unwrap_or(0);
        let slot = Arc::new(CardSlot {
            project: project.to_string(),
            card: card.to_string(),
            event_lock: Mutex::new(()),
            lifecycle: AsyncMutex::new(()),
            agent: AsyncMutex::new(None),
            data: Mutex::new(CardData {
                status: CardStatus {
                    state: CardState::Stopped,
                    action: None,
                    cost: 0.0,
                    input_tokens: 0,
                    output_tokens: 0,
                    tokens_per_sec: 0.0,
                    running_tools: Vec::new(),
                    last_reply: None,
                    last_seq,
                    detail: None,
                    last_error: None,
                },
                active: false,
                starting: false,
                stopping: false,
                pending_restart: false,
                restart_tries: 0,
                restart_generation: 0,
                pending_drop_restart: false,
                chain_count: 0,
                session_generation: 0,
                last_plan: None,
                paths: None,
                open_assignments: Vec::new(),
                assignment_replies: Vec::new(),
                run_model_error: false,
                token_samples: Vec::new(),
                delta_samples: Vec::new(),
                loop_guard: LoopGuard::default(),
            }),
        });
        slots.insert(key, slot.clone());
        Ok(slot)
    }

    async fn start_card(self: &Arc<Self>, project: &str, card: &str) -> Result<(), RuntimeError> {
        let slot = self.slot_for(project, card)?;
        let _lifecycle = slot.lifecycle.lock().await;
        {
            let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            data.restart_generation = data.restart_generation.wrapping_add(1);
            data.pending_drop_restart = false;
        }
        self.start_locked(project, card, slot.clone()).await
    }

    async fn start_locked(
        self: &Arc<Self>,
        project: &str,
        card: &str,
        slot: Arc<CardSlot>,
    ) -> Result<(), RuntimeError> {
        if slot
            .data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .active
        {
            return Ok(());
        }

        let (project_data, card_data) = self.project_and_card(project, card)?;
        let engine = self
            .options
            .engines
            .get(&card_data.engine)
            .cloned()
            .ok_or_else(|| RuntimeError::NotFound(format!("engine '{}'", card_data.engine)))?;

        let device = if card_data.device == "local" {
            None
        } else {
            Some(
                project_data
                    .devices
                    .iter()
                    .find(|device| device.id == card_data.device)
                    .cloned()
                    .ok_or_else(|| {
                        RuntimeError::NotFound(format!("device '{}'", card_data.device))
                    })?,
            )
        };
        {
            let slots = self.slots.lock().unwrap_or_else(|error| error.into_inner());
            let running = slots
                .iter()
                .filter(|((candidate, _), slot)| {
                    candidate == project && {
                        let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        data.active || data.starting
                    }
                })
                .count();
            if running as u32 >= project_data.limits.max_running {
                return Err(RuntimeError::Limit("running cards".to_string()));
            }
            slot.data
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .starting = true;
        }

        let result = async {
            let paths = self.resolve_paths(&project_data, &card_data).await?;
            let prompt = self
                .system_prompt_for(&project_data, &card_data, &paths)
                .await?;
            paths
                .write_file(&paths.system_prompt, &prompt)
                .await
                .map_err(|error| RuntimeError::Store(error))?;
            if let Some(host) = paths.host.as_ref() {
                host.ensure_dir(&paths.working_dir.to_string_lossy())
                    .await
                    .map_err(|error| RuntimeError::Agent(error.to_string()))?;
                host.ensure_dir(&paths.chat_dir.to_string_lossy())
                    .await
                    .map_err(|error| RuntimeError::Agent(error.to_string()))?;
            }
            let engine_command = device
                .as_ref()
                .and_then(|device: &Device| device.engine_command.clone())
                .or_else(|| self.options.engine_commands.get(&card_data.engine).cloned())
                .ok_or_else(|| {
                    RuntimeError::NotFound(format!("command for engine '{}'", card_data.engine))
                })?;
            if engine_command.is_empty() {
                return Err(RuntimeError::Invalid(format!(
                    "empty command for engine '{}'",
                    card_data.engine
                )));
            }
            let skill_dirs = self.script_dirs_for(&paths).await?;
            let wrapper = paths
                .host
                .clone()
                .map(|host| Arc::new(HostWrapper(host)) as Arc<dyn CommandWrapper>);
            let session_id = {
                let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                if data.session_generation == 0 {
                    card_data.id.clone()
                } else {
                    format!("{}-{}", card_data.id, data.session_generation)
                }
            };
            let spec = AgentSpec {
                engine_command,
                working_dir: paths.working_dir.clone(),
                session_id,
                session_dir: paths.chat_dir.clone(),
                model: card_data.model.clone(),
                tools: card_data.tools.clone(),
                thinking: card_data.thinking.clone(),
                system_prompt_file: Some(paths.system_prompt.clone()),
                replace_system_prompt: card_data.replace_system_prompt,
                skill_dirs,
                env: Vec::new(),
                wrapper,
                tap: self.options.debug.enabled().then(|| {
                    Arc::new(CardDebugTap {
                        debug: self.options.debug.clone(),
                        project: project.to_string(),
                        card: card.to_string(),
                        slot: slot.clone(),
                    }) as Arc<dyn AgentTap>
                }),
            };
            if self.options.debug.enabled() {
                self.options.debug.log(
                    Entry::new(
                        Level::Info,
                        "card.start",
                        format!(
                            "{} is starting on {} with model {}.",
                            card,
                            card_data.device,
                            card_data.model.as_deref().unwrap_or("default")
                        ),
                    )
                    .card(project, card)
                    .data(json!({
                        "device": card_data.device,
                        "model": card_data.model,
                        "thinking": card_data.thinking
                    })),
                );
            }
            let (agent, events) = engine.start(spec).await.map_err(|error| {
                self.debug_agent_error(project, card, "start", &error);
                map_agent_error("start", error)
            })?;
            {
                let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                data.paths = Some(paths);
                data.active = true;
                data.stopping = false;
                data.status.detail = None;
            }
            *slot.agent.lock().await = Some(agent);
            self.set_state(&slot, CardState::Idle, None);
            tokio::spawn(Self::pump(self.clone(), slot.clone(), events));
            Ok(())
        }
        .await;

        slot.data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .starting = false;
        result
    }

    async fn send(
        self: &Arc<Self>,
        project: &str,
        card: &str,
        text: &str,
        human: bool,
    ) -> Result<(), RuntimeError> {
        let slot = self.slot_for(project, card)?;
        if human {
            slot.data
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .chain_count = 0;
        }
        self.start_card(project, card).await?;
        let _lifecycle = slot.lifecycle.lock().await;
        let agent = slot.agent.lock().await;
        let agent = agent
            .as_ref()
            .ok_or_else(|| RuntimeError::Agent("the agent is not running".to_string()))?;
        agent.send(text).await.map_err(|error| {
            self.debug_agent_error(project, card, "send", &error);
            map_agent_error("send", error)
        })
    }

    async fn abort(&self, project: &str, card: &str) -> Result<(), RuntimeError> {
        self.approvals.cancel_for_card(project, card);
        let slot = self.slot_for(project, card)?;
        let _lifecycle = slot.lifecycle.lock().await;
        let agent = slot.agent.lock().await;
        let agent = agent
            .as_ref()
            .ok_or_else(|| RuntimeError::Agent("the agent is not running".to_string()))?;
        agent.abort().await.map_err(|error| {
            self.debug_agent_error(project, card, "abort", &error);
            map_agent_error("abort", error)
        })
    }

    async fn stop_card(self: &Arc<Self>, project: &str, card: &str) -> Result<(), RuntimeError> {
        let slot = self.slot_for(project, card)?;
        let _lifecycle = slot.lifecycle.lock().await;
        self.stop_locked(&slot, project, card).await
    }

    /// Stops the card while its lifecycle lock is already held.
    async fn stop_locked(
        self: &Arc<Self>,
        slot: &Arc<CardSlot>,
        project: &str,
        card: &str,
    ) -> Result<(), RuntimeError> {
        self.approvals.cancel_for_card(project, card);
        if !slot
            .data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .active
        {
            let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            data.restart_generation = data.restart_generation.wrapping_add(1);
            data.pending_drop_restart = false;
            return Ok(());
        }
        slot.data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .stopping = true;
        {
            let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            data.restart_generation = data.restart_generation.wrapping_add(1);
            data.pending_drop_restart = false;
        }
        if self.options.debug.enabled() {
            self.options.debug.log(
                Entry::new(
                    Level::Info,
                    "card.stop",
                    format!("{} was asked to stop.", card),
                )
                .card(project, card),
            );
        }
        let agent = slot.agent.lock().await.take();
        if let Some(agent) = agent {
            let _ = agent.stop(self.options.stop_grace).await;
        }
        let deadline = Instant::now() + self.options.stop_grace + Duration::from_secs(2);
        while slot
            .data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .active
            && Instant::now() < deadline
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let still_active = slot
            .data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .active;
        if still_active {
            self.record_event(
                &slot,
                json!({"type":"exited","code":null,"detail":"stopped"}),
            )?;
            {
                let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                data.active = false;
                data.stopping = false;
            }
            self.set_state(&slot, CardState::Stopped, None);
        }
        Ok(())
    }

    /// Stops the card if it is running, then starts it on a fresh chat session:
    /// a new session ID, so the old chat is not continued. Its notes, detailed
    /// notes, plan and scripts stay on disk.
    async fn new_session(self: &Arc<Self>, project: &str, card: &str) -> Result<(), RuntimeError> {
        let slot = self.slot_for(project, card)?;
        let _lifecycle = slot.lifecycle.lock().await;
        self.stop_locked(&slot, project, card).await?;
        {
            let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            data.session_generation = data.session_generation.saturating_add(1);
            data.status.last_reply = None;
            data.status.last_error = None;
            data.status.action = None;
            data.status.running_tools.clear();
            data.pending_restart = false;
        }
        // A task the card was working on does not survive its session, so it is
        // failed here, before a new task could be recorded against the worker.
        self.fail_worker_assignments(&slot, "its session was reset")
            .await;
        self.record_event(&slot, json!({"type":"session_reset"}))?;
        self.start_locked(project, card, slot.clone()).await?;
        Ok(())
    }

    async fn restart_card(self: &Arc<Self>, project: &str, card: &str) -> Result<(), RuntimeError> {
        self.stop_card(project, card).await?;
        self.start_card(project, card).await
    }

    async fn models(
        self: &Arc<Self>,
        project: &str,
        card: &str,
    ) -> Result<Vec<ModelInfo>, RuntimeError> {
        self.start_card(project, card).await?;
        let slot = self.slot_for(project, card)?;
        let _lifecycle = slot.lifecycle.lock().await;
        let agent = slot.agent.lock().await;
        agent
            .as_ref()
            .ok_or_else(|| RuntimeError::Agent("the agent is not running".to_string()))?
            .models()
            .await
            .map_err(|error| {
                self.debug_agent_error(project, card, "list models", &error);
                map_agent_error("list models", error)
            })
    }

    async fn set_model(
        &self,
        project: &str,
        card: &str,
        provider: &str,
        id: &str,
    ) -> Result<(), RuntimeError> {
        let slot = self.slot_for(project, card)?;
        let _lifecycle = slot.lifecycle.lock().await;
        let active = slot
            .data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .active;
        if active {
            let agent = slot.agent.lock().await;
            agent
                .as_ref()
                .ok_or_else(|| RuntimeError::Agent("the agent is not running".to_string()))?
                .set_model(provider, id)
                .await
                .map_err(|error| {
                    self.debug_agent_error(project, card, "set model", &error);
                    map_agent_error("set model", error)
                })?;
        }
        let (_, mut saved) = self.project_and_card(project, card)?;
        saved.model = Some(format!("{provider}/{id}"));
        self.store
            .update_card(project, saved)
            .map_err(map_store_error)
    }

    async fn set_thinking(
        self: &Arc<Self>,
        project: &str,
        card: &str,
        thinking: Option<String>,
    ) -> Result<(), RuntimeError> {
        if let Some(level) = &thinking {
            if !is_thinking_level(level) {
                return Err(RuntimeError::Invalid(format!(
                    "unknown thinking level: {level}"
                )));
            }
        }
        let slot = self.slot_for(project, card)?;
        let lifecycle = slot.lifecycle.lock().await;
        let (active, state) = {
            let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            (data.active, data.status.state)
        };
        let (_, mut saved) = self.project_and_card(project, card)?;
        saved.thinking = thinking.clone();
        self.store
            .update_card(project, saved)
            .map_err(map_store_error)?;
        if !active {
            return Ok(());
        }
        match thinking {
            Some(level) => {
                let agent = slot.agent.lock().await;
                agent
                    .as_ref()
                    .ok_or_else(|| RuntimeError::Agent("the agent is not running".to_string()))?
                    .set_thinking(&level)
                    .await
                    .map_err(|error| {
                        self.debug_agent_error(project, card, "set thinking", &error);
                        map_agent_error("set thinking", error)
                    })
            }
            None if state == CardState::Running => {
                slot.data
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .pending_restart = true;
                Ok(())
            }
            None => {
                drop(lifecycle);
                self.restart_card(project, card).await
            }
        }
    }

    async fn system_prompt(&self, project: &str, card: &str) -> Result<String, RuntimeError> {
        let (project_data, card_data) = self.project_and_card(project, card)?;
        let paths = self.resolve_paths(&project_data, &card_data).await?;
        self.system_prompt_for(&project_data, &card_data, &paths)
            .await
    }

    async fn system_prompt_for(
        &self,
        project: &Project,
        card: &Card,
        paths: &ResolvedPaths,
    ) -> Result<String, RuntimeError> {
        let prompt = paths
            .read_file(&paths.prompt)
            .await
            .map_err(RuntimeError::Store)?;
        let workers = project
            .cards
            .iter()
            .filter(|worker| worker.parent.as_deref() == Some(card.id.as_str()))
            .map(|worker| WorkerInfo {
                name: worker.name.clone(),
                about: String::new(),
            })
            .collect::<Vec<_>>();
        let card_text = aic_coord::card_rules(
            &paths.notes.to_string_lossy(),
            &paths.notes_detail.to_string_lossy(),
            &paths.plan.to_string_lossy(),
            &paths.scripts.to_string_lossy(),
        );
        let device_ids: Vec<String> = project
            .devices
            .iter()
            .map(|device| device.id.clone())
            .collect();
        let lead_text = aic_coord::lead_rules_with_devices(
            &workers,
            project.lead_can_add_cards && card.parent.is_none(),
            &device_ids,
        );
        let mut result = prompt;
        if !result.is_empty() && !result.ends_with('\n') {
            result.push('\n');
        }
        if !result.is_empty() {
            result.push('\n');
        }
        result.push_str(&card_text);
        if !lead_text.is_empty() {
            result.push('\n');
            result.push_str(&lead_text);
        }
        Ok(result)
    }

    async fn set_prompt(
        self: &Arc<Self>,
        project: &str,
        card: &str,
        text: &str,
    ) -> Result<(), RuntimeError> {
        let (project_data, card_data) = self.project_and_card(project, card)?;
        let paths = self.resolve_paths(&project_data, &card_data).await?;
        paths
            .write_file(&paths.prompt, text)
            .await
            .map_err(RuntimeError::Store)?;
        let slot = self.slot_for(project, card)?;
        let state_and_active = {
            let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            (data.status.state, data.active)
        };
        if !state_and_active.1 {
            return Ok(());
        }
        if state_and_active.0 == CardState::Running {
            slot.data
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .pending_restart = true;
            return Ok(());
        }
        self.restart_card(project, card).await
    }

    async fn card_file(
        &self,
        project: &str,
        card: &str,
        file: CardFile,
    ) -> Result<String, RuntimeError> {
        let (project_data, card_data) = self.project_and_card(project, card)?;
        let paths = self.resolve_paths(&project_data, &card_data).await?;
        paths
            .read_file(paths.card_file(file))
            .await
            .map_err(RuntimeError::Store)
    }

    async fn sync_remote_files(&self, project: &str) -> Result<Vec<String>, RuntimeError> {
        let project_data = self.store.load_project(project).map_err(map_store_error)?;
        let mut copied = Vec::new();
        for card in &project_data.cards {
            if card.device == "local" {
                continue;
            }
            let paths = self.resolve_paths(&project_data, card).await?;
            let mut found = false;
            for (file, path) in [
                (CardFile::Notes, &paths.notes),
                (CardFile::NotesDetail, &paths.notes_detail),
                (CardFile::Plan, &paths.plan),
            ] {
                let Some(text) = paths
                    .read_optional_file(path)
                    .await
                    .map_err(RuntimeError::Agent)?
                else {
                    continue;
                };
                self.store
                    .write_card_file(project, &card.id, file, &text)
                    .map_err(map_store_error)?;
                found = true;
            }
            if found {
                copied.push(card.id.clone());
            }
        }
        Ok(copied)
    }

    async fn scripts(
        &self,
        project: &str,
        card: &str,
    ) -> Result<Vec<aic_store::Script>, RuntimeError> {
        let (project_data, card_data) = self.project_and_card(project, card)?;
        if card_data.device == "local" {
            return self
                .store
                .list_scripts(project, card)
                .map_err(map_store_error);
        }
        let paths = self.resolve_paths(&project_data, &card_data).await?;
        let host = paths.host.as_ref().expect("remote paths have a host");
        let mut scripts = Vec::new();
        for (base, shared) in [(&paths.shared_scripts, true), (&paths.scripts, false)] {
            for folder in host
                .list_dirs(&base.to_string_lossy())
                .await
                .map_err(|error| RuntimeError::Agent(error.to_string()))?
            {
                let path = PathBuf::from(host.join(&base.to_string_lossy(), &[folder.as_str()]));
                let skill = host.join(&path.to_string_lossy(), &["SKILL.md"]);
                let Some(skill_text) = paths
                    .read_optional_file(Path::new(&skill))
                    .await
                    .map_err(RuntimeError::Agent)?
                else {
                    continue;
                };
                scripts.push(aic_store::script_from_skill(
                    &folder,
                    path,
                    &skill_text,
                    shared,
                ));
            }
        }
        Ok(scripts)
    }

    async fn script_dirs_for(&self, paths: &ResolvedPaths) -> Result<Vec<PathBuf>, RuntimeError> {
        let Some(host) = &paths.host else {
            return Ok([paths.shared_scripts.clone(), paths.scripts.clone()]
                .into_iter()
                .filter(|path| path.is_dir())
                .collect());
        };
        let mut result = Vec::new();
        for base in [&paths.shared_scripts, &paths.scripts] {
            for folder in host
                .list_dirs(&base.to_string_lossy())
                .await
                .map_err(|error| RuntimeError::Agent(error.to_string()))?
            {
                result.push(PathBuf::from(
                    host.join(&base.to_string_lossy(), &[folder.as_str()]),
                ));
            }
        }
        Ok(result)
    }

    async fn resolve_paths(
        &self,
        project: &Project,
        card: &Card,
    ) -> Result<ResolvedPaths, RuntimeError> {
        if card.device == "local" {
            let card_dir = self.store.card_dir(&project.id, &card.id);
            let project_dir = self.store.project_dir(&project.id);
            let working_dir = card
                .working_dir
                .clone()
                .or_else(|| project.working_dir.clone())
                .unwrap_or_else(|| project_dir.join("work"));
            return Ok(ResolvedPaths {
                project: project.id.clone(),
                card: card.id.clone(),
                debug: self.options.debug.clone(),
                chat_dir: self.store.chat_dir(&project.id, &card.id),
                working_dir,
                prompt: card_dir.join("prompt.md"),
                system_prompt: card_dir.join("system-prompt.md"),
                notes: card_dir.join("notes.md"),
                notes_detail: card_dir.join("notes-detail.md"),
                plan: card_dir.join("plan.md"),
                shared_scripts: project_dir.join("scripts"),
                scripts: card_dir.join("scripts"),
                host: None,
            });
        }

        let host = self
            .options
            .hosts
            .host_for(project, card)
            .map_err(RuntimeError::NotFound)?;
        let home = host
            .home()
            .await
            .map_err(|error| RuntimeError::Agent(error.to_string()))?;
        let project_dir = host.join(&home, &[".aic", "projects", project.id.as_str()]);
        let card_dir = host.join(&project_dir, &["cards", card.id.as_str()]);
        let chat_dir = host.join(&project_dir, &["chats", card.id.as_str()]);
        let work_dir = host.join(&project_dir, &["work"]);
        let working_dir = card
            .working_dir
            .as_ref()
            .or(project.working_dir.as_ref())
            .map(|path| PathBuf::from(path.to_string_lossy().into_owned()))
            .unwrap_or_else(|| PathBuf::from(work_dir));
        Ok(ResolvedPaths {
            project: project.id.clone(),
            card: card.id.clone(),
            debug: self.options.debug.clone(),
            chat_dir: PathBuf::from(chat_dir),
            working_dir,
            prompt: PathBuf::from(host.join(&card_dir, &["prompt.md"])),
            system_prompt: PathBuf::from(host.join(&card_dir, &["system-prompt.md"])),
            notes: PathBuf::from(host.join(&card_dir, &["notes.md"])),
            notes_detail: PathBuf::from(host.join(&card_dir, &["notes-detail.md"])),
            plan: PathBuf::from(host.join(&card_dir, &["plan.md"])),
            shared_scripts: PathBuf::from(host.join(&project_dir, &["scripts"])),
            scripts: PathBuf::from(host.join(&card_dir, &["scripts"])),
            host: Some(host),
        })
    }

    fn pump(
        inner: Arc<Self>,
        slot: Arc<CardSlot>,
        events: UnboundedReceiver<AgentEvent>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(Self::pump_impl(inner, slot, events))
    }

    async fn pump_impl(
        self: Arc<Self>,
        slot: Arc<CardSlot>,
        mut events: UnboundedReceiver<AgentEvent>,
    ) {
        while let Some(event) = events.recv().await {
            let event_json = match serde_json::to_value(&event) {
                Ok(value) => value,
                Err(_) => continue,
            };
            if self.record_event(&slot, event_json).is_err() {
                break;
            }
            match event {
                AgentEvent::RunStarted => {
                    {
                        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        data.status.last_error = None;
                        data.run_model_error = false;
                        data.token_samples.clear();
                        data.delta_samples.clear();
                        data.status.tokens_per_sec = 0.0;
                        data.loop_guard.reset();
                    }
                    self.set_state(&slot, CardState::Running, None);
                }
                AgentEvent::UserMessage { .. } => {}
                AgentEvent::TextDelta { text } => {
                    let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                    data.status.action = Some("replying".to_string());
                    record_delta(&mut data, &text);
                }
                AgentEvent::ThinkingDelta { text } => {
                    let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                    record_delta(&mut data, &text);
                }
                AgentEvent::AssistantMessage { text } => {
                    {
                        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        data.status.last_reply = Some(text.clone());
                        if !data.open_assignments.is_empty() {
                            data.assignment_replies.push(text.clone());
                        }
                    }

                    let inner = self.clone();
                    let reply_slot = slot.clone();
                    tokio::spawn(async move {
                        inner.handle_reply(reply_slot, text).await;
                    });
                }
                AgentEvent::ToolStarted {
                    call_id,
                    name,
                    args,
                } => {
                    let tool_action = tool_action(&name, &args);
                    let looped = {
                        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        data.status.action = Some(tool_action.clone());
                        data.status.running_tools.push(RunningTool {
                            call_id,
                            name: name.clone(),
                            args: args.clone(),
                            started_ms: now_ms(),
                        });
                        data.loop_guard.record(&name, &args, LOOP_GUARD_LIMIT)
                    };
                    if looped {
                        let _ = self.record_event(
                            &slot,
                            json!({
                                "type": "notice",
                                "text": format!(
                                    "Loop guard: '{name}' repeated {LOOP_GUARD_LIMIT} times in a row — aborting run."
                                ),
                            }),
                        );
                        let inner = self.clone();
                        let project_id = slot.project.clone();
                        let card_id = slot.card.clone();
                        tokio::spawn(async move {
                            let _ = inner.abort(&project_id, &card_id).await;
                        });
                    } else if self.approvals.mode() != ApprovalMode::Auto {
                        let req = ApprovalRequest {
                            project: slot.project.clone(),
                            card: slot.card.clone(),
                            action: format!("Run tool: {tool_action}"),
                            pattern: name.clone(),
                            risk: classify_tool_risk(&name),
                            preview: serde_json::to_string_pretty(&args).ok(),
                        };
                        let approvals = self.approvals.clone();
                        let inner = self.clone();
                        let abort_slot = slot.clone();
                        let tool_name = name.clone();
                        tokio::spawn(async move {
                            if let ApprovalDecision::Reject { reason } = approvals.request(req).await
                            {
                                let msg = match reason {
                                    Some(text) if !text.trim().is_empty() => format!(
                                        "Approval rejected for '{tool_name}': {text} — aborting run."
                                    ),
                                    _ => format!(
                                        "Approval rejected for '{tool_name}' — aborting run."
                                    ),
                                };
                                let _ = inner.record_event(
                                    &abort_slot,
                                    json!({"type": "notice", "text": msg}),
                                );
                                let _ = inner.abort(&abort_slot.project, &abort_slot.card).await;
                            }
                        });
                    }
                }
                AgentEvent::ToolOutput { .. } => {}
                AgentEvent::ToolFinished { call_id, .. } => {
                    {
                        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        data.status
                            .running_tools
                            .retain(|tool| tool.call_id != call_id);
                    }
                    let _ = self.refresh_plan(&slot).await;
                }
                AgentEvent::Usage {
                    input_tokens,
                    output_tokens,
                    cost,
                } => {
                    let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                    data.status.input_tokens += input_tokens;
                    data.status.output_tokens += output_tokens;
                    data.status.cost += cost;
                    if data.status.state == CardState::Running {
                        let now = Instant::now();
                        data.token_samples.push((now, output_tokens as f64));
                        // The actual usage covers the text streamed so far in this reply.
                        data.delta_samples.clear();
                        update_tokens_per_sec(&mut data, now);
                    }
                }
                AgentEvent::RunSettled { aborted } => {
                    let _ = self.refresh_plan(&slot).await;
                    let model_error = {
                        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        data.status.action = None;
                        data.status.running_tools.clear();
                        if !aborted {
                            data.restart_tries = 0;
                        }
                        data.run_model_error
                    };
                    self.set_state(&slot, CardState::Idle, None);
                    if model_error {
                        let detail = slot
                            .data
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .status
                            .last_error
                            .clone()
                            .unwrap_or_default();
                        let inner = self.clone();
                        let worker = slot.clone();
                        tokio::spawn(async move {
                            inner.fail_worker_assignments(&worker, &detail).await;
                        });
                    } else {
                        let inner = self.clone();
                        let worker = slot.clone();
                        tokio::spawn(async move {
                            inner.handle_settled(&worker).await;
                        });
                    }
                    let restart = {
                        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        std::mem::take(&mut data.pending_restart)
                    };
                    if restart {
                        let inner = self.clone();
                        let project = slot.project.clone();
                        let card = slot.card.clone();
                        tokio::spawn(async move {
                            let _ = inner.restart_card(&project, &card).await;
                        });
                    }
                }
                AgentEvent::Notice { .. } => {}
                AgentEvent::ModelError { text } => {
                    {
                        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        data.status.last_error = Some(text.clone());
                        data.run_model_error = true;
                    }
                    if self.options.debug.enabled() {
                        let model = self
                            .project_and_card(&slot.project, &slot.card)
                            .ok()
                            .and_then(|(_, card)| card.model);
                        self.options.debug.log(
                            Entry::new(
                                Level::Error,
                                "engine.model_error",
                                format!("The model call failed: {}.", text),
                            )
                            .card(&slot.project, &slot.card)
                            .data(json!({"error": text, "model": model})),
                        );
                    }
                }
                AgentEvent::Exited { code, detail } => {
                    let stopping = slot
                        .data
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .stopping;
                    {
                        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        data.active = false;
                        data.stopping = false;
                        data.status.action = None;
                        data.status.running_tools.clear();
                    }
                    let remote = self
                        .project_and_card(&slot.project, &slot.card)
                        .map(|(_, card)| card.device != "local")
                        .unwrap_or(false);
                    if !stopping && remote {
                        self.set_state(&slot, CardState::Stopped, None);
                    } else if !stopping && code.is_some_and(|code| code != 0) {
                        self.set_state(&slot, CardState::Failed, Some(detail.clone()));
                    } else {
                        self.set_state(&slot, CardState::Stopped, None);
                    }
                    {
                        let inner = self.clone();
                        let worker = slot.clone();
                        let detail = detail.clone();
                        tokio::spawn(async move {
                            inner.fail_worker_assignments(&worker, &detail).await;
                        });
                    }
                    if !stopping && remote {
                        self.clone().schedule_drop_restart(slot.clone(), detail);
                    }
                    break;
                }
            }
        }
    }

    fn schedule_drop_restart(self: Arc<Self>, slot: Arc<CardSlot>, detail: String) {
        let (delay, attempt, total, generation, device) = {
            let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            if data.stopping {
                return;
            }
            let Some(delay) = self.options.restart_delays.get(data.restart_tries).copied() else {
                data.pending_drop_restart = false;
                drop(data);
                self.set_state(&slot, CardState::Failed, Some(detail));
                return;
            };
            let attempt = data.restart_tries + 1;
            let generation = data.restart_generation.wrapping_add(1);
            data.restart_tries += 1;
            data.restart_generation = generation;
            data.pending_drop_restart = true;
            let device = data
                .paths
                .as_ref()
                .and_then(|paths| paths.host.as_ref())
                .map(|host| host.label())
                .unwrap_or_else(|| {
                    self.project_and_card(&slot.project, &slot.card)
                        .map(|(_, card)| card.device)
                        .unwrap_or_else(|_| "remote device".to_string())
                });
            (
                delay,
                attempt,
                self.options.restart_delays.len(),
                generation,
                device,
            )
        };
        if self
            .record_event(
                &slot,
                json!({
                    "type": "notice",
                    "text": format!(
                        "Lost the agent on {device}. Restarting, try {attempt} of {total}."
                    )
                }),
            )
            .is_err()
        {
            return;
        }
        if self.options.debug.enabled() {
            self.options.debug.log(
                Entry::new(
                    Level::Warn,
                    "card.restart",
                    format!(
                        "{} restart try {} of {}: {}.",
                        slot.card, attempt, total, detail
                    ),
                )
                .card(&slot.project, &slot.card)
                .data(json!({
                    "try": attempt,
                    "of": total,
                    "detail": detail.clone()
                })),
            );
        }
        tokio::spawn(
            self.clone()
                .restart_after_drop(slot, delay, generation, detail),
        );
    }

    fn restart_after_drop(
        self: Arc<Self>,
        slot: Arc<CardSlot>,
        delay: Duration,
        generation: u64,
        previous_detail: String,
    ) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move {
            tokio::time::sleep(delay).await;
            let lifecycle = slot.lifecycle.lock().await;
            let pending = {
                let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                data.pending_drop_restart
                    && data.restart_generation == generation
                    && !data.stopping
                    && !data.active
            };
            if !pending {
                return;
            }
            slot.data
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .pending_drop_restart = false;
            let result = self
                .start_locked(&slot.project, &slot.card, slot.clone())
                .await;
            drop(lifecycle);
            if let Err(error) = result {
                let detail = format!("{previous_detail}; automatic restart failed: {error}");
                self.schedule_drop_restart(slot, detail);
            }
        })
    }

    fn record_event(&self, slot: &CardSlot, event: Value) -> Result<(), RuntimeError> {
        let _order = slot
            .event_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let stored = self
            .store
            .append_event(&slot.project, &slot.card, &event)
            .map_err(map_store_error)?;
        self.live
            .send(Envelope {
                project: slot.project.clone(),
                card: slot.card.clone(),
                seq: stored.seq,
                at_ms: stored.at_ms,
                event,
            })
            .ok();
        slot.data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .status
            .last_seq = stored.seq;
        Ok(())
    }

    fn set_state(&self, slot: &CardSlot, state: CardState, detail: Option<String>) {
        let changed = {
            let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            data.status.state != state
                || (state == CardState::Failed && data.status.detail != detail)
        };
        if !changed {
            return;
        }
        let detail_json = detail.clone();
        if self
            .record_event(
                slot,
                json!({"type":"state","state":state,"detail":detail_json}),
            )
            .is_ok()
        {
            if self.options.debug.enabled() {
                let state_name = match state {
                    CardState::Stopped => "stopped",
                    CardState::Idle => "idle",
                    CardState::Running => "running",
                    CardState::Failed => "failed",
                };
                self.options.debug.log(
                    Entry::new(
                        if state == CardState::Failed {
                            Level::Error
                        } else {
                            Level::Info
                        },
                        "card.state",
                        format!(
                            "{} is now {}{}.",
                            slot.card,
                            state_name,
                            detail
                                .as_deref()
                                .map(|detail| format!(": {detail}"))
                                .unwrap_or_default()
                        ),
                    )
                    .card(&slot.project, &slot.card)
                    .data(json!({"state": state_name, "detail": detail.clone()})),
                );
            }
            let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            data.status.state = state;
            data.status.detail = if state == CardState::Failed {
                detail
            } else {
                None
            };
            if state != CardState::Running {
                data.token_samples.clear();
                data.delta_samples.clear();
                data.status.tokens_per_sec = 0.0;
            }
        }
    }

    async fn refresh_plan(&self, slot: &CardSlot) -> Result<(), RuntimeError> {
        let paths = slot
            .data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .paths
            .clone();
        let Some(paths) = paths else {
            return Ok(());
        };
        let text = paths
            .read_file(&paths.plan)
            .await
            .map_err(RuntimeError::Store)?;
        if text.is_empty() {
            let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            data.last_plan = Some(String::new());
            return Ok(());
        }
        let changed = slot
            .data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .last_plan
            .as_ref()
            != Some(&text);
        if changed {
            self.record_event(
                slot,
                json!({"type":"plan","text":text,"items":parse_plan(&text)}),
            )?;
            slot.data
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .last_plan = Some(text);
        }
        Ok(())
    }

    async fn handle_reply(self: Arc<Self>, slot: Arc<CardSlot>, text: String) {
        let Ok((project, lead)) = self.project_and_card(&slot.project, &slot.card) else {
            return;
        };
        if lead.parent.is_some() {
            return;
        }
        for block in aic_coord::parse_blocks(&text) {
            match block {
                Err(error) => {
                    self.debug_handoff_rejected(
                        &slot,
                        "",
                        &format!("{}: {}", error.block, error.message),
                    );
                    let _ = self
                        .send_internal(
                            &slot.project,
                            &slot.card,
                            &problem_message(&format!("{}: {}", error.block, error.message)),
                        )
                        .await;
                }
                Ok(Block::Assign {
                    to,
                    session,
                    device,
                    task,
                }) => {
                    let worker = project.cards.iter().find(|worker| {
                        worker.parent.as_deref() == Some(lead.id.as_str())
                            && (worker.id.eq_ignore_ascii_case(&to)
                                || worker.name.eq_ignore_ascii_case(&to))
                    });
                    let Some(mut worker) = worker.cloned() else {
                        self.debug_handoff_rejected(&slot, &to, &format!("unknown worker '{to}'"));
                        let _ = self
                            .send_internal(
                                &slot.project,
                                &slot.card,
                                &problem_message(&format!("unknown worker '{to}'")),
                            )
                            .await;
                        continue;
                    };
                    if let Some(target_device) = device {
                        let valid_device = target_device == "local"
                            || project.devices.iter().any(|item| item.id == target_device);
                        if !valid_device {
                            let message = format!("unknown device '{target_device}'");
                            self.debug_handoff_rejected(&slot, &to, &message);
                            let _ = self
                                .send_internal(
                                    &slot.project,
                                    &slot.card,
                                    &problem_message(&message),
                                )
                                .await;
                            continue;
                        }
                        if worker.device != target_device {
                            let _ = self.stop_card(&slot.project, &worker.id).await;
                            if let Ok(mut latest) = self.store.load_project(&slot.project) {
                                if let Some(saved) =
                                    latest.cards.iter_mut().find(|item| item.id == worker.id)
                                {
                                    saved.device = target_device.clone();
                                    let _ = self.store.save_project(&latest);
                                    worker.device = target_device;
                                }
                            }
                        }
                    }
                    let allowed = {
                        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        if data.chain_count >= self.options.max_chain {
                            false
                        } else {
                            data.chain_count += 1;
                            true
                        }
                    };
                    if !allowed {
                        self.debug_handoff_rejected(
                            &slot,
                            &to,
                            &format!(
                                "assignment to '{}' exceeds max_chain ({})",
                                to, self.options.max_chain
                            ),
                        );
                        let _ = self
                            .send_internal(
                                &slot.project,
                                &slot.card,
                                &problem_message(&format!(
                                    "assignment to '{}' exceeds max_chain ({})",
                                    to, self.options.max_chain
                                )),
                            )
                            .await;
                        continue;
                    }
                    // A fresh assignment starts the worker's chat over; its
                    // notes, plan and scripts stay on disk.
                    if session == "fresh" {
                        if let Err(error) = self.new_session(&slot.project, &worker.id).await {
                            {
                                let mut data =
                                    slot.data.lock().unwrap_or_else(|error| error.into_inner());
                                data.chain_count = data.chain_count.saturating_sub(1);
                            }
                            let message = format!(
                                "could not reset the session of '{}': {error}",
                                worker.name
                            );
                            self.debug_handoff_rejected(&slot, &to, &message);
                            let _ = self
                                .send_internal(
                                    &slot.project,
                                    &slot.card,
                                    &problem_message(&message),
                                )
                                .await;
                            continue;
                        }
                    }
                    let assignment = self.add_assignment(&slot, &worker, task.clone());
                    let worker_slot = match self.slot_for(&slot.project, &worker.id) {
                        Ok(worker_slot) => worker_slot,
                        Err(error) => {
                            self.finish_assignment(assignment, AssignmentStatus::Failed);
                            self.debug_handoff_rejected(
                                &slot,
                                &worker.id,
                                &format!("could not assign to '{}': {error}", worker.name),
                            );
                            let _ = self
                                .send_internal(
                                    &slot.project,
                                    &slot.card,
                                    &problem_message(&format!(
                                        "could not assign to '{}': {error}",
                                        worker.name
                                    )),
                                )
                                .await;
                            continue;
                        }
                    };
                    {
                        let mut data = worker_slot
                            .data
                            .lock()
                            .unwrap_or_else(|error| error.into_inner());
                        if data.open_assignments.is_empty() {
                            data.assignment_replies.clear();
                        }
                        data.open_assignments.push(assignment);
                    }
                    let inner = self.clone();
                    let project_id = slot.project.clone();
                    let lead_card = slot.card.clone();
                    let worker_id = worker.id.clone();
                    let worker_name = worker.name.clone();
                    tokio::spawn(async move {
                        if let Err(error) = inner.send(&project_id, &worker_id, &task, false).await
                        {
                            inner.finish_assignment(assignment, AssignmentStatus::Failed);
                            if let Ok(lead_slot) = inner.slot_for(&project_id, &lead_card) {
                                inner.debug_handoff_rejected(
                                    &lead_slot,
                                    &worker_id,
                                    &format!("could not start worker '{}': {error}", worker_name),
                                );
                            }
                            let _ = inner
                                .send_internal(
                                    &project_id,
                                    &lead_card,
                                    &problem_message(&format!(
                                        "could not start worker '{}': {error}",
                                        worker_name
                                    )),
                                )
                                .await;
                        }
                    });
                }
                Ok(Block::NewCard {
                    name,
                    model,
                    tools,
                    device,
                    prompt,
                }) => {
                    if !project.lead_can_add_cards {
                        self.debug_handoff_rejected(&slot, &name, "adding cards is not enabled");
                        let _ = self
                            .send_internal(
                                &slot.project,
                                &slot.card,
                                &problem_message("adding cards is not enabled"),
                            )
                            .await;
                        continue;
                    }
                    if let Some(ref target_device) = device {
                        let valid_device = target_device == "local"
                            || project.devices.iter().any(|item| item.id == *target_device);
                        if !valid_device {
                            let message = format!("unknown device '{target_device}'");
                            self.debug_handoff_rejected(&slot, &name, &message);
                            let _ = self
                                .send_internal(
                                    &slot.project,
                                    &slot.card,
                                    &problem_message(&message),
                                )
                                .await;
                            continue;
                        }
                    }
                    let created = self.store.add_card(
                        &slot.project,
                        NewCard {
                            name: name.clone(),
                            model,
                            tools,
                            thinking: None,
                            parent: Some(lead.id.clone()),
                            created_by: "lead".to_string(),
                        },
                    );
                    match created {
                        Ok(new_card) => {
                            if let Some(target_device) = device {
                                if target_device != "local" {
                                    if let Ok(mut latest) = self.store.load_project(&slot.project) {
                                        if let Some(saved) = latest
                                            .cards
                                            .iter_mut()
                                            .find(|item| item.id == new_card.id)
                                        {
                                            saved.device = target_device;
                                            let _ = self.store.save_project(&latest);
                                        }
                                    }
                                }
                            }
                            if let Err(error) = self.store.write_card_file(
                                &slot.project,
                                &new_card.id,
                                CardFile::Prompt,
                                &prompt,
                            ) {
                                self.debug_handoff_rejected(
                                    &slot,
                                    &name,
                                    &format!(
                                        "created '{}' but could not write its prompt: {error}",
                                        name
                                    ),
                                );
                                let _ = self
                                    .send_internal(
                                        &slot.project,
                                        &slot.card,
                                        &problem_message(&format!(
                                            "created '{}' but could not write its prompt: {error}",
                                            name
                                        )),
                                    )
                                    .await;
                            } else if self.options.debug.enabled() {
                                self.options.debug.log(
                                    Entry::new(
                                        Level::Info,
                                        "handoff.new_card",
                                        format!("{} added card {}.", slot.card, new_card.name),
                                    )
                                    .card(&slot.project, &slot.card)
                                    .data(json!({"name": new_card.name})),
                                );
                            }
                        }
                        Err(error) => {
                            self.debug_handoff_rejected(
                                &slot,
                                &name,
                                &format!("could not add card '{}': {error}", name),
                            );
                            let _ = self
                                .send_internal(
                                    &slot.project,
                                    &slot.card,
                                    &problem_message(&format!(
                                        "could not add card '{}': {error}",
                                        name
                                    )),
                                )
                                .await;
                        }
                    }
                }
            }
        }
    }

    fn add_assignment(&self, lead: &CardSlot, worker: &Card, task: String) -> u64 {
        let id = self.next_assignment.fetch_add(1, Ordering::Relaxed);
        let assignment = Assignment {
            id,
            project: lead.project.clone(),
            lead: lead.card.clone(),
            worker: worker.id.clone(),
            task,
            status: AssignmentStatus::Sent,
            created_ms: now_ms(),
            finished_ms: None,
        };
        self.assignments
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(assignment.clone());
        let _ = self.record_event(
            lead,
            json!({
                "type":"assignment",
                "id":assignment.id,
                "lead":assignment.lead,
                "worker":assignment.worker,
                "task":assignment.task,
                "status":"sent"
            }),
        );
        if self.options.debug.enabled() {
            self.options.debug.log(
                Entry::new(
                    Level::Info,
                    "handoff.assign",
                    format!(
                        "{} gave {} the task: {}.",
                        lead.card, assignment.worker, assignment.task
                    ),
                )
                .card(&lead.project, &lead.card)
                .data(json!({
                    "id": assignment.id,
                    "to": assignment.worker,
                    "task": assignment.task
                })),
            );
        }
        id
    }

    fn finish_assignment(&self, id: u64, status: AssignmentStatus) -> Option<Assignment> {
        let finished = {
            let mut assignments = self
                .assignments
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let assignment = assignments
                .iter_mut()
                .find(|assignment| assignment.id == id)?;
            if assignment.status != AssignmentStatus::Sent {
                return Some(assignment.clone());
            }
            assignment.status = status;
            assignment.finished_ms = Some(now_ms());
            assignment.clone()
        };
        if let Ok(lead) = self.slot_for(&finished.project, &finished.lead) {
            let status_text = match status {
                AssignmentStatus::Sent => "sent",
                AssignmentStatus::Reported => "reported",
                AssignmentStatus::Failed => "failed",
            };
            let _ = self.record_event(
                &lead,
                json!({
                    "type":"assignment",
                    "id":finished.id,
                    "lead":finished.lead,
                    "worker":finished.worker,
                    "task":finished.task,
                    "status":status_text
                }),
            );
            if status != AssignmentStatus::Sent && self.options.debug.enabled() {
                let status_text = match status {
                    AssignmentStatus::Reported => "reported",
                    AssignmentStatus::Failed => "failed",
                    AssignmentStatus::Sent => "sent",
                };
                self.options.debug.log(
                    Entry::new(
                        Level::Info,
                        "handoff.report",
                        format!(
                            "{} received a {} result from {}.",
                            finished.lead, status_text, finished.worker
                        ),
                    )
                    .card(&finished.project, &finished.lead)
                    .data(json!({
                        "id": finished.id,
                        "from": finished.worker,
                        "status": status_text
                    })),
                );
            }
        }
        Some(finished)
    }

    async fn handle_settled(self: &Arc<Self>, worker_slot: &Arc<CardSlot>) {
        let (open, report) = {
            let mut data = worker_slot
                .data
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let open = std::mem::take(&mut data.open_assignments);
            let report = data.assignment_replies.join("\n\n");
            data.assignment_replies.clear();
            (open, report)
        };
        if open.is_empty() {
            return;
        }
        let mut finished = Vec::new();
        for id in open {
            if let Some(assignment) = self.finish_assignment(id, AssignmentStatus::Reported) {
                finished.push(assignment);
            }
        }
        let Some(first) = finished.first() else {
            return;
        };
        let Ok(project) = self.store.load_project(&first.project) else {
            return;
        };
        let worker_name = project
            .cards
            .iter()
            .find(|card| card.id == first.worker)
            .map(|card| card.name.clone())
            .unwrap_or_else(|| first.worker.clone());
        let still_running = project
            .cards
            .iter()
            .filter(|card| card.parent.as_deref() == Some(first.lead.as_str()))
            .filter(|card| {
                self.slots
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .get(&(project.id.clone(), card.id.clone()))
                    .map(|slot| {
                        slot.data
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .status
                            .state
                            == CardState::Running
                    })
                    .unwrap_or(false)
            })
            .count();
        let message = report_message(&worker_name, &report, still_running);
        let _ = self
            .send_internal(&first.project, &first.lead, &message)
            .await;
    }

    async fn fail_worker_assignments(self: &Arc<Self>, worker: &Arc<CardSlot>, detail: &str) {
        let open = {
            let mut data = worker
                .data
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            data.assignment_replies.clear();
            std::mem::take(&mut data.open_assignments)
        };
        for id in open {
            if let Some(assignment) = self.finish_assignment(id, AssignmentStatus::Failed) {
                let worker_name = self
                    .project_and_card(&assignment.project, &assignment.worker)
                    .map(|(_, card)| card.name)
                    .unwrap_or_else(|_| assignment.worker.clone());
                let _ = self
                    .send_internal(
                        &assignment.project,
                        &assignment.lead,
                        &problem_message(&format!("worker '{worker_name}' failed: {detail}")),
                    )
                    .await;
            }
        }
    }

    async fn send_internal(self: &Arc<Self>, project: &str, card: &str, text: &str) {
        while self
            .slot_for(project, card)
            .ok()
            .map(|slot| {
                slot.data
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .status
                    .state
                    == CardState::Running
            })
            .unwrap_or(false)
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        if let Err(error) = self.send(project, card, text, false).await {
            eprintln!("could not deliver internal message to {project}/{card}: {error}");
        }
    }

    fn debug_agent_error(&self, project: &str, card: &str, action: &str, error: &AgentError) {
        if self.options.debug.enabled() {
            self.options.debug.log(
                Entry::new(
                    Level::Error,
                    "engine.error",
                    format!("{card} failed {action}: {error}."),
                )
                .card(project, card)
                .data(json!({"action": action, "error": error.to_string()})),
            );
        }
    }

    fn debug_handoff_rejected(&self, lead: &CardSlot, to: &str, reason: &str) {
        if self.options.debug.enabled() {
            self.options.debug.log(
                Entry::new(
                    Level::Warn,
                    "handoff.rejected",
                    format!("{} could not hand off to {}: {}.", lead.card, to, reason),
                )
                .card(&lead.project, &lead.card)
                .data(json!({"to": to, "reason": reason})),
            );
        }
    }
}

impl ResolvedPaths {
    fn card_file(&self, file: CardFile) -> &Path {
        match file {
            CardFile::Prompt => &self.prompt,
            CardFile::Notes => &self.notes,
            CardFile::NotesDetail => &self.notes_detail,
            CardFile::Plan => &self.plan,
        }
    }

    async fn read_file(&self, path: &Path) -> Result<String, String> {
        self.read_optional_file(path)
            .await
            .map(|text| text.unwrap_or_default())
    }

    async fn read_optional_file(&self, path: &Path) -> Result<Option<String>, String> {
        let outcome = if let Some(host) = &self.host {
            host.read_file(&path.to_string_lossy())
                .await
                .map_err(|error| error.to_string())
        } else {
            match tokio::fs::read_to_string(path).await {
                Ok(text) => Ok(Some(text)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error.to_string()),
            }
        };
        if self.debug.enabled() {
            let (found, error) = match &outcome {
                Ok(text) => (text.is_some(), None),
                Err(error) => (false, Some(error.clone())),
            };
            self.debug.log(
                Entry::new(
                    if error.is_some() {
                        Level::Warn
                    } else {
                        Level::Debug
                    },
                    "device.read",
                    format!(
                        "{} read {} (found {}, error {}).",
                        self.card,
                        path.display(),
                        found,
                        error.as_deref().unwrap_or("none")
                    ),
                )
                .card(&self.project, &self.card)
                .data(json!({"path": path, "found": found, "error": error})),
            );
        }
        outcome
    }

    async fn write_file(&self, path: &Path, text: &str) -> Result<(), String> {
        let result = if let Some(host) = &self.host {
            host.write_file(&path.to_string_lossy(), text)
                .await
                .map_err(|error| error.to_string())
        } else {
            async {
                if let Some(parent) = path.parent() {
                    tokio::fs::create_dir_all(parent)
                        .await
                        .map_err(|error| error.to_string())?;
                }
                tokio::fs::write(path, text)
                    .await
                    .map_err(|error| error.to_string())
            }
            .await
        };
        if self.debug.enabled() {
            let error = result.as_ref().err().cloned();
            self.debug.log(
                Entry::new(
                    if error.is_some() {
                        Level::Warn
                    } else {
                        Level::Debug
                    },
                    "device.write",
                    format!(
                        "{} wrote {} (error {}).",
                        self.card,
                        path.display(),
                        error.as_deref().unwrap_or("none")
                    ),
                )
                .card(&self.project, &self.card)
                .data(json!({"path": path, "error": error})),
            );
        }
        result
    }
}

fn record_delta(data: &mut CardData, text: &str) {
    if data.status.state != CardState::Running {
        return;
    }
    let chars = text.chars().count();
    if chars == 0 {
        return;
    }
    let now = Instant::now();
    data.delta_samples.push((now, chars as f64));
    update_tokens_per_sec(data, now);
}

fn update_tokens_per_sec(data: &mut CardData, now: Instant) -> f64 {
    if data.status.state != CardState::Running {
        data.token_samples.clear();
        data.delta_samples.clear();
        data.status.tokens_per_sec = 0.0;
        return 0.0;
    }
    data.token_samples
        .retain(|(at, _)| now.saturating_duration_since(*at) < TOKEN_RATE_WINDOW);
    data.delta_samples
        .retain(|(at, _)| now.saturating_duration_since(*at) < TOKEN_RATE_WINDOW);
    let usage_tokens: f64 = data.token_samples.iter().map(|(_, tokens)| *tokens).sum();
    let delta_chars: f64 = data.delta_samples.iter().map(|(_, chars)| *chars).sum();
    let tokens = usage_tokens + delta_chars / 4.0;
    let rate = tokens / TOKEN_RATE_WINDOW.as_secs_f64();
    let rate = if rate.is_finite() && rate >= 0.0 {
        rate
    } else {
        0.0
    };
    data.status.tokens_per_sec = rate;
    rate
}

fn map_store_error(error: aic_store::StoreError) -> RuntimeError {
    match error {
        aic_store::StoreError::NotFound(value) => RuntimeError::NotFound(value),
        aic_store::StoreError::NameTaken(_) | aic_store::StoreError::LimitReached(_) => {
            RuntimeError::Limit(error.to_string())
        }
        aic_store::StoreError::Invalid(value) => RuntimeError::Invalid(value),
        other => RuntimeError::Store(other.to_string()),
    }
}

fn map_agent_error(action: &str, error: AgentError) -> RuntimeError {
    RuntimeError::Agent(format!("{action}: {error}"))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn tool_action(name: &str, args: &Value) -> String {
    let detail = args
        .get("command")
        .or_else(|| args.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut value = if detail.is_empty() {
        name.to_string()
    } else {
        format!("{name}: {detail}")
    };
    if value.chars().count() > 100 {
        value = value.chars().take(97).collect();
        value.push_str("...");
    }
    value
}

/// Maximum consecutive identical tool calls allowed before LoopGuard aborts a run.
const LOOP_GUARD_LIMIT: usize = 8;

fn classify_tool_risk(name: &str) -> ApprovalRisk {
    match name.to_ascii_lowercase().as_str() {
        "read" | "grep" | "find" | "ls" | "list" | "search" | "glob" => ApprovalRisk::Low,
        _ => ApprovalRisk::High,
    }
}

/// Detects runaway agents repeating the exact same tool call consecutively.
#[derive(Debug, Clone, Default)]
pub struct LoopGuard {
    last_signature: Option<String>,
    streak: usize,
}

impl LoopGuard {
    /// Returns `true` when the exact same `(name, args)` has been called `limit` times in a row.
    pub fn record(&mut self, name: &str, args: &Value, limit: usize) -> bool {
        let sig = format!("{name}:{args}");
        if self.last_signature.as_deref() == Some(sig.as_str()) {
            self.streak = self.streak.saturating_add(1);
        } else {
            self.last_signature = Some(sig);
            self.streak = 1;
        }
        limit > 0 && self.streak >= limit
    }

    pub fn reset(&mut self) {
        self.last_signature = None;
        self.streak = 0;
    }
}

#[cfg(test)]
mod loop_guard_tests {
    use super::LoopGuard;
    use serde_json::json;

    #[test]
    fn triggers_only_on_consecutive_identical_calls() {
        let mut guard = LoopGuard::default();
        assert!(!guard.record("bash", &json!({"command": "ls"}), 3));
        assert!(!guard.record("bash", &json!({"command": "ls"}), 3));
        assert!(guard.record("bash", &json!({"command": "ls"}), 3));

        // Different call resets the streak.
        assert!(!guard.record("bash", &json!({"command": "pwd"}), 3));
        guard.reset();
        assert!(!guard.record("bash", &json!({"command": "pwd"}), 3));
    }
}
