use std::collections::{HashMap, HashSet};
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[path = "questions.rs"]
pub(crate) mod questions;

use crate::approvals::ApprovalGate;
use aic_agent::{
    Agent, AgentError, AgentEvent, AgentProcessLifecycle, AgentProcessOwner, AgentSpec, AgentTap,
    ApprovalDecision, ApprovalMode, ApprovalRequest, ApprovalRisk, CommandWrapper, Engine,
    EngineAdministration, EngineLaunchResolver, EngineStatus, GatewaySpec, ModelInfo,
    ProviderAdministration, ProviderStatus, TapKind,
};
use aic_coord::{
    assemble_card_prompt, assemble_user_chat_prompt, problem_message, report_message, Block,
    CardPromptInput, PromptError, PromptSection, PromptSectionKey, QuestionBlock,
    UserChatPromptInput, WorkerInfo,
};
use aic_debug::{DebugLog, Direction, Entry, Level};
use aic_host::{
    Host, HostCommand, LocalHost, Os, ProcessError, ProcessKind, ProcessRegistry, ProcessSnapshot,
    SshHost, SshTarget,
};
use aic_pi::{PiEngine, PiPortableEngine};
use aic_store::{
    is_thinking_level, parse_plan, Card, CardFile, CardKind, Device, NewCard, Project,
    PromptOverrides, Store,
};
use aic_tasks::{
    CreateGroup, CreateTask, TaskKind, TaskMutation, TaskPage, TaskQuery, TaskSource, TaskState,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{
    broadcast,
    mpsc::{self, UnboundedReceiver, UnboundedSender},
    oneshot, Mutex as AsyncMutex,
};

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

fn shell_id(project: &str, card: &str, call_id: &str) -> String {
    format!("ai:{project}:{card}:{call_id}")
}

fn format_system_time(time: SystemTime) -> String {
    let Ok(seconds) = time
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
    else {
        return "unknown time".into();
    };
    seconds.to_string()
}

impl std::fmt::Display for CardState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Stopped => "stopped",
            Self::Idle => "idle",
            Self::Running => "running",
            Self::Failed => "failed",
        })
    }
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
    pub task_id: Option<String>,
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
    #[error("timeout: {0}")]
    Timeout(String),
    #[error("store: {0}")]
    Store(String),
    #[error("{remaining} matching processes could not be ended")]
    ProcessStillRunning { remaining: usize },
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
    pub engine_administration: Option<Arc<dyn EngineAdministration>>,
    pub engine_launch_resolver: Option<Arc<dyn EngineLaunchResolver>>,
    pub provider_administration: Option<Arc<dyn ProviderAdministration>>,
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
    pub process_lifecycle: Option<Arc<dyn AgentProcessLifecycle>>,
    pub process_registry: Option<Arc<dyn ProcessRegistry>>,
    pub ask_once_timeout: Duration,
    pub device_check_timeout: Duration,
}

impl RuntimeOptions {
    /// The usual setup: the Pi engine started with `engine_command`, `DefaultHosts`,
    /// a chain cap of 20 and a stop grace of 5 seconds.
    pub fn with_pi(engine_command: Vec<String>) -> RuntimeOptions {
        RuntimeOptions {
            engines: HashMap::from([("pi".to_string(), Arc::new(PiEngine) as Arc<dyn Engine>)]),
            engine_commands: HashMap::from([("pi".to_string(), engine_command)]),
            engine_administration: None,
            engine_launch_resolver: None,
            provider_administration: None,
            hosts: Arc::new(DefaultHosts),
            max_chain: 20,
            stop_grace: Duration::from_secs(5),
            restart_delays: vec![
                Duration::from_secs(2),
                Duration::from_secs(5),
                Duration::from_secs(10),
            ],
            debug: aic_debug::DebugLog::off(),
            process_lifecycle: None,
            process_registry: None,
            ask_once_timeout: Duration::from_secs(180),
            device_check_timeout: Duration::from_secs(20),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunningSource {
    Ai,
    Runner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunningResult {
    Success,
    Error,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningShell {
    pub id: String,
    pub source: RunningSource,
    pub project_id: String,
    pub project_name: String,
    pub card_id: String,
    pub card_name: String,
    pub device_id: String,
    pub command: String,
    pub started_ms: u64,
    pub output_tail: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningBackground {
    pub id: String,
    pub name: String,
    pub pid: u32,
    pub child_count: usize,
    pub cpu_percent: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub started_ms: u64,
    pub project_id: String,
    pub project_name: String,
    pub card_id: String,
    pub card_name: String,
    #[serde(skip)]
    pub(crate) process_members: Vec<aic_agent::AgentProcessIdentity>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningEngine {
    pub id: String,
    pub state: String,
    pub pid: u32,
    pub tracking: bool,
    pub cpu_percent: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub started_ms: u64,
    pub project_id: String,
    pub project_name: String,
    pub card_id: String,
    pub card_name: String,
    #[serde(skip)]
    pub(crate) process_members: Vec<aic_agent::AgentProcessIdentity>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningRecent {
    pub id: String,
    pub source: RunningSource,
    pub result: RunningResult,
    pub project_id: String,
    pub project_name: String,
    pub card_id: String,
    pub card_name: String,
    pub device_id: String,
    pub command: String,
    pub started_ms: u64,
    pub finished_ms: u64,
    pub duration_ms: u64,
    pub output_tail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningSnapshot {
    pub generated_ms: u64,
    pub shells: Vec<RunningShell>,
    pub background: Vec<RunningBackground>,
    pub engines: Vec<RunningEngine>,
    pub recent: Vec<RunningRecent>,
}

#[derive(Debug, Clone)]
struct ShellCommand {
    source: RunningSource,
    project_id: String,
    card_id: String,
    command: String,
    started_ms: u64,
    output: String,
}

#[derive(Default)]
struct RunningState {
    shells: HashMap<(String, String, String), ShellCommand>,
    recent: Vec<RunningRecent>,
}

enum TrackingWork {
    Started {
        owner: AgentProcessOwner,
        id: String,
        at_ms: u64,
    },
    Finished {
        owner: AgentProcessOwner,
        id: String,
        at_ms: u64,
    },
    Snapshot(oneshot::Sender<Result<Vec<ProcessSnapshot>, String>>),
    Stop {
        id: String,
        reply: oneshot::Sender<Result<(), ProcessError>>,
    },
}

/// What checking a device found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceCheck {
    pub ok: bool,
    /// The first line the engine printed for `--version`.
    pub engine: Option<String>,
    pub error: Option<String>,
}

fn neutralize_engine_product(text: &str) -> String {
    fn delimiter(character: char) -> bool {
        character.is_whitespace()
            || matches!(
                character,
                '"' | '\'' | '\u{2018}' | '\u{2019}' | '\u{201c}' | '\u{201d}'
            )
    }

    let characters: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    while index < characters.len() {
        if index + 1 < characters.len()
            && characters[index].eq_ignore_ascii_case(&'p')
            && characters[index + 1].eq_ignore_ascii_case(&'i')
            && (index == 0 || delimiter(characters[index - 1]))
            && (index + 2 == characters.len() || delimiter(characters[index + 2]))
        {
            output.push_str("engine");
            index += 2;
        } else {
            output.push(characters[index]);
            index += 1;
        }
    }
    output
}

fn utf8_prefix(text: &str, limit: usize) -> String {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

fn utf8_suffix(text: &str, limit: usize) -> String {
    let mut start = text.len().saturating_sub(limit);
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_string()
}

fn limited_tail(text: &str) -> String {
    let bytes = utf8_suffix(text, 8 * 1024);
    let lines = bytes.lines().rev().take(20).collect::<Vec<_>>();
    lines.into_iter().rev().collect::<Vec<_>>().join("\n")
}

impl Runtime {
    pub(crate) fn attach_task_runtime(&self, tasks: &Arc<crate::task_runtime::TaskRuntime>) {
        *self
            .inner
            .task_runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(Arc::downgrade(tasks));
    }

    pub(crate) fn task_runtime(&self) -> Option<Arc<crate::task_runtime::TaskRuntime>> {
        self.inner
            .task_runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
            .and_then(Weak::upgrade)
    }

    fn resolve_engine_launch(
        &self,
        engine_name: &str,
        is_local: bool,
        configured_command: Option<&[String]>,
    ) -> Result<aic_agent::EngineLaunch, RuntimeError> {
        let resolver = self
            .inner
            .options
            .engine_launch_resolver
            .as_ref()
            .ok_or_else(|| {
                RuntimeError::NotFound("the agent engine resolver was not registered".to_string())
            })?;
        resolver
            .resolve_launch(
                self.inner.store.root(),
                is_local,
                configured_command.filter(|command| !command.is_empty()),
            )
            .map_err(|error| {
                let engine = engine_name;
                map_agent_error(&format!("resolve {engine} engine"), error)
            })
    }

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
        let configured = device_data
            .and_then(|device| device.engine_command.as_deref())
            .or_else(|| {
                self.inner
                    .options
                    .engine_commands
                    .get("pi")
                    .map(Vec::as_slice)
            });
        let launch = self.resolve_engine_launch("pi", device == "local", configured)?;
        let Some(program) = launch.command.first() else {
            return Err(RuntimeError::Invalid(
                "empty command for the agent engine".to_string(),
            ));
        };
        let temporary = Card {
            id: "device-check".to_string(),
            name: "Device check".to_string(),
            kind: CardKind::Ai,
            engine: "pi".to_string(),
            device: device.to_string(),
            working_dir: None,
            model: None,
            tools: None,
            thinking: None,
            parent: None,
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
                args: launch
                    .command
                    .iter()
                    .skip(1)
                    .cloned()
                    .chain(std::iter::once("--version".to_string()))
                    .collect(),
                cwd: None,
                env: launch.env,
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
        let local = device == "local";
        let owner = AgentProcessOwner {
            project_id: project.to_string(),
            card_id: "device-check".into(),
        };
        let lifecycle = local
            .then(|| self.inner.options.process_lifecycle.clone())
            .flatten();
        let prepared = lifecycle
            .as_ref()
            .map(|lifecycle| lifecycle.prepare(&mut command));
        let check = match command.spawn() {
            Err(error) => DeviceCheck {
                ok: false,
                engine: None,
                error: Some(error.to_string()),
            },
            Ok(child) => {
                let engine = match (lifecycle.as_ref(), prepared) {
                    (Some(lifecycle), Some(prepared)) => {
                        Some((lifecycle, lifecycle.attach(&child, prepared, owner).engine))
                    }
                    _ => None,
                };
                let outcome = match tokio::time::timeout(
                    self.inner.options.device_check_timeout,
                    child.wait_with_output(),
                )
                .await
                {
                    Err(_) => {
                        if let Some((lifecycle, engine)) = &engine {
                            let _ = lifecycle.force_stop_tree(engine).await;
                        }
                        DeviceCheck {
                            ok: false,
                            engine: None,
                            error: Some("device check took too long".to_string()),
                        }
                    }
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
                };
                if let Some((lifecycle, engine)) = &engine {
                    lifecycle.engine_ended(engine);
                }
                outcome
            }
        };
        let check = DeviceCheck {
            ok: check.ok,
            engine: check.engine.map(|text| neutralize_engine_product(&text)),
            error: check.error.map(|text| neutralize_engine_product(&text)),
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
    task_runtime: Mutex<Option<Weak<crate::task_runtime::TaskRuntime>>>,
    slots: Mutex<HashMap<(String, String), Arc<CardSlot>>>,
    live: broadcast::Sender<Envelope>,
    assignments: Mutex<Vec<Assignment>>,
    next_assignment: AtomicU64,
    next_task_event: AtomicU64,
    approvals: Arc<ApprovalGate>,
    next_chat_run: AtomicU64,
    active_chats: Mutex<HashMap<(String, String), ActiveProjectChat>>,
    chat_turns: Arc<Mutex<HashMap<String, u64>>>,
    engine_operation: Arc<Mutex<Option<&'static str>>>,
    prompt_mutations: AsyncMutex<()>,
    running: Mutex<RunningState>,
    tracking: Option<UnboundedSender<TrackingWork>>,
}

struct ActiveProjectChat {
    run_id: u64,
    abort: tokio::sync::oneshot::Sender<()>,
}

/// Ends one in-flight User Chat turn when dropped. Handed out by
/// `Runtime::begin_chat_turn`; it can be moved into another task, so the turn is
/// counted from before the engine starts until the handler has saved its result.
pub struct ChatTurnGuard {
    turns: Arc<Mutex<HashMap<String, u64>>>,
    project: String,
}

impl Drop for ChatTurnGuard {
    fn drop(&mut self) {
        let mut turns = self
            .turns
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(count) = turns.get_mut(&self.project) {
            *count -= 1;
            if *count == 0 {
                turns.remove(&self.project);
            }
        }
    }
}

struct ActivePromptSnapshot {
    slot: Arc<CardSlot>,
    project: Project,
    card: Card,
    paths: ResolvedPaths,
    project_prompts: PromptOverrides,
    prompt: String,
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
    human_send_intent: bool,
    task_session_override: Option<(String, PathBuf)>,
    active_task_attempt: Option<(String, u64)>,
    task_reply: Option<String>,
    stopping: bool,
    pending_restart: bool,
    restart_tries: usize,
    restart_generation: u64,
    pending_drop_restart: bool,
    chain_count: u32,
    task_queue_problem_sent: bool,
    malformed_question_attempt: Option<(String, u64, u8)>,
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
    pub fn new(store: Arc<Store>, mut options: RuntimeOptions) -> Arc<Runtime> {
        if options.engine_administration.is_none() {
            options.engine_administration =
                Some(Arc::new(PiPortableEngine::new(store.root().to_path_buf())));
        }
        if options.engine_launch_resolver.is_none() {
            options.engine_launch_resolver = Some(Arc::new(PiEngine));
        }
        let (live, _) = broadcast::channel(4096);
        let tracking = options.process_registry.clone().map(|registry| {
            let (tx, mut rx) = mpsc::unbounded_channel::<TrackingWork>();
            tokio::spawn(async move {
                while let Some(work) = rx.recv().await {
                    match work {
                        TrackingWork::Started { owner, id, at_ms } => {
                            let registry = registry.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                registry.command_started(&owner, &id, at_ms)
                            })
                            .await;
                        }
                        TrackingWork::Finished { owner, id, at_ms } => {
                            let registry = registry.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                registry.command_finished(&owner, &id, at_ms)
                            })
                            .await;
                        }
                        TrackingWork::Snapshot(reply) => {
                            let registry = registry.clone();
                            let result = match tokio::task::spawn_blocking(move || {
                                registry.snapshot()
                            })
                            .await
                            {
                                Ok(value) => value.map_err(|error| error.to_string()),
                                Err(error) => Err(error.to_string()),
                            };
                            let _ = reply.send(result);
                        }
                        TrackingWork::Stop { id, reply } => {
                            let registry = registry.clone();
                            tokio::spawn(async move {
                                let result = registry.stop_background(&id).await;
                                let _ = reply.send(result);
                            });
                        }
                    }
                }
            });
            tx
        });
        Arc::new(Runtime {
            inner: Arc::new(RuntimeInner {
                store,
                options,
                task_runtime: Mutex::new(None),
                slots: Mutex::new(HashMap::new()),
                live,
                assignments: Mutex::new(Vec::new()),
                next_assignment: AtomicU64::new(1),
                next_task_event: AtomicU64::new(1),
                approvals: Arc::new(ApprovalGate::new(ApprovalMode::Auto)),
                next_chat_run: AtomicU64::new(1),
                active_chats: Mutex::new(HashMap::new()),
                chat_turns: Arc::new(Mutex::new(HashMap::new())),
                engine_operation: Arc::new(Mutex::new(None)),
                prompt_mutations: AsyncMutex::new(()),
                running: Mutex::new(RunningState::default()),
                tracking,
            }),
        })
    }

    pub async fn engine_status(&self) -> Result<EngineStatus, RuntimeError> {
        let administration = self
            .inner
            .options
            .engine_administration
            .clone()
            .ok_or_else(|| {
                RuntimeError::NotFound("engine administration is not available".into())
            })?;
        let mut status = administration
            .status()
            .await
            .map_err(|error| RuntimeError::Agent(error.to_string()))?;
        if *self
            .inner
            .engine_operation
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            == Some("installing")
        {
            status.state = "installing".to_string();
            status.error = None;
        }
        Ok(status)
    }

    pub async fn providers(&self) -> Result<Vec<ProviderStatus>, RuntimeError> {
        self.provider_administration()?
            .list()
            .await
            .map_err(map_provider_error)
    }

    pub async fn save_provider_token(
        &self,
        id: &str,
        token: &str,
    ) -> Result<ProviderStatus, RuntimeError> {
        self.provider_administration()?
            .save_token(id, token)
            .await
            .map_err(map_provider_error)
    }

    pub async fn remove_provider_token(&self, id: &str) -> Result<(), RuntimeError> {
        self.provider_administration()?
            .remove_token(id)
            .await
            .map_err(map_provider_error)
    }

    pub async fn create_gateway(
        &self,
        spec: GatewaySpec,
    ) -> Result<ProviderStatus, RuntimeError> {
        self.provider_administration()?
            .create_gateway(spec)
            .await
            .map_err(map_provider_error)
    }

    pub async fn update_gateway(
        &self,
        id: &str,
        spec: GatewaySpec,
    ) -> Result<ProviderStatus, RuntimeError> {
        self.provider_administration()?
            .update_gateway(id, spec)
            .await
            .map_err(map_provider_error)
    }

    pub async fn refresh_gateway(&self, id: &str) -> Result<ProviderStatus, RuntimeError> {
        self.provider_administration()?
            .refresh_gateway(id)
            .await
            .map_err(map_provider_error)
    }

    pub async fn remove_gateway(&self, id: &str) -> Result<(), RuntimeError> {
        self.provider_administration()?
            .remove_gateway(id)
            .await
            .map_err(map_provider_error)
    }

    fn provider_administration(&self) -> Result<Arc<dyn ProviderAdministration>, RuntimeError> {
        self.inner
            .options
            .provider_administration
            .clone()
            .ok_or_else(|| {
                RuntimeError::Limit("provider administration is not available".into())
            })
    }

    pub async fn install_engine(&self) -> Result<EngineStatus, RuntimeError> {
        let administration = self
            .inner
            .options
            .engine_administration
            .clone()
            .ok_or_else(|| {
                RuntimeError::NotFound("engine administration is not available".into())
            })?;
        let mut status = administration
            .status()
            .await
            .map_err(|error| RuntimeError::Agent(error.to_string()))?;
        {
            let mut operation = self
                .inner
                .engine_operation
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if operation.is_some() {
                return Err(RuntimeError::Limit(
                    "an engine operation is already running".to_string(),
                ));
            }
            *operation = Some("installing");
        }
        let operation = self.inner.engine_operation.clone();
        let running = administration.clone();
        let debug = self.inner.options.debug.clone();
        tokio::spawn(async move {
            let result = running.install().await;
            if let Err(error) = &result {
                debug.log(
                    Entry::new(
                        Level::Warn,
                        "engine.install",
                        "engine installation failed".to_string(),
                    )
                    .data(json!({"error": error.to_string()})),
                );
            }
            *operation
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()) = None;
        });
        status.state = "installing".to_string();
        status.error = None;
        Ok(status)
    }

    pub async fn remove_engine(&self) -> Result<(), RuntimeError> {
        {
            let mut operation = self
                .inner
                .engine_operation
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if operation.is_some() {
                return Err(RuntimeError::Limit(
                    "an engine operation is already running".to_string(),
                ));
            }
            *operation = Some("removing");
        }
        let local_agent_running = self
            .inner
            .slots
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .any(|((project, card), slot)| {
                let data = slot
                    .data
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                if !data.active && !data.starting {
                    return false;
                }
                self.inner
                    .store
                    .load_project(project)
                    .ok()
                    .and_then(|data| data.cards.iter().find(|item| item.id == *card).cloned())
                    .is_some_and(|item| item.device == "local")
            });
        if local_agent_running {
            *self
                .inner
                .engine_operation
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()) = None;
            return Err(RuntimeError::Limit(
                "the engine cannot be removed while a local card is running".to_string(),
            ));
        }
        let administration = self
            .inner
            .options
            .engine_administration
            .clone()
            .ok_or_else(|| {
                RuntimeError::NotFound("engine administration is not available".into())
            })?;
        let result = administration.remove().await.map_err(|error| match error {
            AgentError::Rejected(message) => RuntimeError::Limit(message),
            other => RuntimeError::Agent(other.to_string()),
        });
        *self
            .inner
            .engine_operation
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = None;
        result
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
            let _ = tx.abort.send(());
            true
        } else {
            false
        }
    }

    /// Counts the User Chat turn handlers of a project that are still running,
    /// from before the turn's engine starts until the handler has saved its
    /// result. Project delete waits for this to reach zero, so it never deletes
    /// underneath a turn.
    pub fn chat_turns_in_flight(&self, project: &str) -> u64 {
        self.inner
            .chat_turns
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(project)
            .copied()
            .unwrap_or(0)
    }

    /// Marks that one User Chat turn handler of this project has started. The
    /// returned guard ends the turn when dropped.
    pub fn begin_chat_turn(&self, project: &str) -> ChatTurnGuard {
        *self
            .inner
            .chat_turns
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .entry(project.to_string())
            .or_default() += 1;
        ChatTurnGuard {
            turns: self.inner.chat_turns.clone(),
            project: project.to_string(),
        }
    }

    /// Signals every active project chat turn of one project to abort its engine
    /// run immediately, and returns how many turns were active. Used before a
    /// project is removed, so no engine keeps writing into the deleted folder.
    pub fn abort_project_chats(&self, project: &str) -> usize {
        let mut chats = self
            .inner
            .active_chats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let keys: Vec<(String, String)> = chats
            .keys()
            .filter(|(key, _)| key == project)
            .cloned()
            .collect();
        let mut aborted = 0;
        for key in keys {
            if let Some(chat) = chats.remove(&key) {
                let _ = chat.abort.send(());
                aborted += 1;
            }
        }
        aborted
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
            .iter()
            .find(|card| card.kind == CardKind::Ai && !card.engine.is_empty())
            .map(|c| c.engine.as_str())
            .unwrap_or("pi");
        let engine = self
            .inner
            .options
            .engines
            .get(engine_name)
            .cloned()
            .ok_or_else(|| {
                RuntimeError::NotFound("the agent engine was not registered".to_string())
            })?;
        let configured = self
            .inner
            .options
            .engine_commands
            .get(engine_name)
            .map(Vec::as_slice);
        let launch = self.resolve_engine_launch(engine_name, true, configured)?;

        let chats_dir = self.inner.store.project_dir(project).join("chats");
        std::fs::create_dir_all(&chats_dir).map_err(|err| RuntimeError::Agent(err.to_string()))?;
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
            engine_command: launch.command,
            working_dir,
            session_id: format!("assistant-{chat_id}-{}", now_ms()),
            session_dir: chats_dir,
            model,
            tools: Some(Vec::new()),
            thinking,
            system_prompt_file: Some(prompt_file),
            skill_dirs: Vec::new(),
            env: launch.env,
            wrapper: None,
            tap: None,
            process_owner: Some(AgentProcessOwner {
                project_id: project.to_string(),
                card_id: format!("chat:{chat_id}"),
            }),
            process_lifecycle: self.inner.options.process_lifecycle.clone(),
        };

        let (agent, mut events) = engine
            .start(spec)
            .await
            .map_err(|err| map_agent_error("start", err))?;

        let chat_key = (project.to_string(), chat_id.to_string());
        let run_id = self.inner.next_chat_run.fetch_add(1, Ordering::Relaxed);
        let (abort_tx, mut abort_rx) = tokio::sync::oneshot::channel::<()>();
        {
            let mut active = self
                .inner
                .active_chats
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(prev) = active.insert(
                chat_key.clone(),
                ActiveProjectChat {
                    run_id,
                    abort: abort_tx,
                },
            ) {
                let _ = prev.abort.send(());
            }
        }

        if let Err(err) = agent.send(message).await {
            self.inner.remove_active_chat_if_current(&chat_key, run_id);
            let _ = agent.stop(self.inner.options.stop_grace).await;
            return Err(map_agent_error("send", err));
        }

        let mut reply = String::new();
        let mut thinking_text = String::new();
        let mut model_error: Option<String> = None;
        let mut aborted = false;
        let mut abort_signaled = false;
        let mut settled = false;
        let mut engine_failure: Option<String> = None;

        let result = tokio::time::timeout(self.inner.options.ask_once_timeout, async {
            loop {
                tokio::select! {
                    _ = &mut abort_rx, if !abort_signaled => {
                        abort_signaled = true;
                        aborted = true;
                        if let Err(error) = agent.abort().await {
                            model_error = Some(map_agent_error("abort", error).to_string());
                        }
                    }
                    maybe_event = events.recv() => {
                        let Some(event) = maybe_event else {
                            engine_failure = Some("the engine event stream closed before settlement".to_string());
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
                                settled = true;
                                break;
                            }
                            AgentEvent::Exited { code, detail } => {
                                engine_failure = Some(match code {
                                    Some(code) => format!("the engine exited with code {code}: {detail}"),
                                    None => format!("the engine exited: {detail}"),
                                });
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
        })
        .await;

        self.inner.remove_active_chat_if_current(&chat_key, run_id);
        tokio::time::sleep(Duration::from_millis(10)).await;
        let _ = agent.stop(self.inner.options.stop_grace).await;

        if result.is_err() {
            return Err(RuntimeError::Timeout(
                "assistant reply timed out".to_string(),
            ));
        }
        if let Some(err) = model_error {
            return Err(RuntimeError::Agent(err));
        }
        if let Some(err) = engine_failure {
            return Err(RuntimeError::Agent(err));
        }
        if !settled {
            return Err(RuntimeError::Agent(
                "the engine did not report a settled run".to_string(),
            ));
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

    /// Publishes a task or question event without writing it as a card event.
    pub fn publish_task_event(&self, project: &str, card: &str, event: Value) {
        let seq = self.inner.next_task_event.fetch_add(1, Ordering::Relaxed);
        let at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .min(u128::from(u64::MAX)) as u64;
        let _ = self.inner.live.send(Envelope {
            project: project.to_string(),
            card: card.to_string(),
            seq,
            at_ms,
            event,
        });
    }

    pub async fn start_card(&self, project: &str, card: &str) -> Result<(), RuntimeError> {
        self.inner.start_card(project, card).await
    }

    pub async fn send(&self, project: &str, card: &str, text: &str) -> Result<(), RuntimeError> {
        self.inner.send(project, card, text, true).await
    }

    pub(crate) async fn start_task_locked(
        &self,
        project: &str,
        card: &str,
        task: &aic_tasks::Task,
    ) -> Result<(), RuntimeError> {
        self.inner.start_task_locked(project, card, task).await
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
                    self.inner.finish_assignment(id, AssignmentStatus::Failed);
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
        if let Some(lines) = self.shutdown_background_lines() {
            for line in lines {
                eprintln!("background: {line}");
            }
        }
    }

    pub fn shutdown_background_lines(&self) -> Option<Vec<String>> {
        let registry = self.inner.options.process_registry.as_ref()?;
        let rows = registry.snapshot().ok()?;
        let projects = rows
            .iter()
            .filter_map(|row| self.inner.store.load_project(&row.owner.project_id).ok())
            .map(|project| (project.id.clone(), project))
            .collect::<HashMap<_, _>>();
        Some(
            rows.into_iter()
                .filter(|row| row.kind == ProcessKind::Background)
                .filter_map(|row| {
                    let root = row.members.first()?;
                    let project = projects.get(&row.owner.project_id);
                    let project_name = project
                        .map(|project| project.name.as_str())
                        .unwrap_or(&row.owner.project_id);
                    let card_name = project
                        .and_then(|project| {
                            project
                                .cards
                                .iter()
                                .find(|card| card.id == row.owner.card_id)
                        })
                        .map(|card| card.name.as_str())
                        .unwrap_or(&row.owner.card_id);
                    let started = std::time::UNIX_EPOCH + Duration::from_millis(root.started_ms);
                    Some(format!(
                        "{} pid={} children={} project={} ({}) card={} ({}) started={}",
                        if row.name.is_empty() {
                            "unknown process"
                        } else {
                            row.name.as_str()
                        },
                        root.pid,
                        row.members.len().saturating_sub(1),
                        project_name,
                        row.owner.project_id,
                        card_name,
                        row.owner.card_id,
                        format_system_time(started)
                    ))
                })
                .collect(),
        )
    }

    /// Builds the structural Running snapshot. Metrics are populated by the HTTP layer;
    /// this method intentionally leaves them `None`.
    pub async fn running_snapshot(&self, _metrics: bool) -> Result<RunningSnapshot, RuntimeError> {
        let shells_and_recent = {
            let state = self
                .inner
                .running
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            (state.shells.clone(), state.recent.clone())
        };
        let mut shells = Vec::new();
        let project_ids = shells_and_recent
            .0
            .values()
            .map(|shell| shell.project_id.clone())
            .chain(
                shells_and_recent
                    .1
                    .iter()
                    .map(|recent| recent.project_id.clone()),
            )
            .collect::<HashSet<String>>();
        let projects = project_ids
            .into_iter()
            .filter_map(|id| {
                self.inner
                    .store
                    .load_project(&id)
                    .ok()
                    .map(|project| (id, project))
            })
            .collect::<HashMap<_, _>>();
        for (key, shell) in &shells_and_recent.0 {
            let Some(project) = projects.get(&shell.project_id) else {
                continue;
            };
            let Some(card) = project.cards.iter().find(|card| card.id == shell.card_id) else {
                continue;
            };
            shells.push(RunningShell {
                id: shell_id(&shell.project_id, &shell.card_id, &key.2),
                source: shell.source,
                project_id: shell.project_id.clone(),
                project_name: project.name.clone(),
                card_id: shell.card_id.clone(),
                card_name: card.name.clone(),
                device_id: card.device.clone(),
                command: shell.command.clone(),
                started_ms: shell.started_ms,
                output_tail: limited_tail(&shell.output),
                state: "running".into(),
            });
        }
        shells.sort_by_key(|shell| (shell.started_ms, shell.id.clone()));
        let rows = self.inner.process_rows().await?;
        let mut project_cache = projects;
        for row in &rows {
            if !project_cache.contains_key(&row.owner.project_id) {
                if let Ok(project) = self.inner.store.load_project(&row.owner.project_id) {
                    project_cache.insert(row.owner.project_id.clone(), project);
                }
            }
        }
        let mut background = Vec::new();
        let mut engines = Vec::new();
        for row in rows {
            let Some(root) = row.members.first().copied() else {
                continue;
            };
            let project = project_cache.get(&row.owner.project_id);
            let project_name = project
                .as_ref()
                .map(|project| project.name.clone())
                .unwrap_or_else(|| row.owner.project_id.clone());
            let card_name = project
                .as_ref()
                .and_then(|project| {
                    project
                        .cards
                        .iter()
                        .find(|card| card.id == row.owner.card_id)
                        .map(|card| card.name.clone())
                })
                .unwrap_or_else(|| {
                    if row.owner.card_id.starts_with("chat:") {
                        "User Chat".into()
                    } else {
                        row.owner.card_id.clone()
                    }
                });
            match row.kind {
                ProcessKind::Background => background.push(RunningBackground {
                    id: row.id,
                    name: if row.name.is_empty() {
                        "unknown process".into()
                    } else {
                        row.name.clone()
                    },
                    pid: root.pid,
                    child_count: row.members.len().saturating_sub(1),
                    cpu_percent: None,
                    memory_bytes: None,
                    started_ms: root.started_ms,
                    project_id: row.owner.project_id,
                    project_name,
                    card_id: row.owner.card_id,
                    card_name,
                    process_members: row.members,
                }),
                ProcessKind::Engine => {
                    let state = if row.owner.card_id.starts_with("chat:") {
                        "running".to_string()
                    } else {
                        self.inner
                            .slot_for(&row.owner.project_id, &row.owner.card_id)
                            .ok()
                            .map(|slot| {
                                slot.data
                                    .lock()
                                    .unwrap_or_else(|error| error.into_inner())
                                    .status
                                    .state
                                    .to_string()
                            })
                            .unwrap_or_else(|| "idle".into())
                    };
                    engines.push(RunningEngine {
                        id: row.id,
                        state,
                        pid: root.pid,
                        tracking: row.tracking,
                        cpu_percent: None,
                        memory_bytes: None,
                        started_ms: root.started_ms,
                        project_id: row.owner.project_id,
                        project_name,
                        card_id: row.owner.card_id,
                        card_name,
                        process_members: row.members,
                    });
                }
            }
        }
        background.sort_by(|a, b| a.id.cmp(&b.id));
        engines.sort_by(|a, b| a.id.cmp(&b.id));
        let recent = shells_and_recent
            .1
            .clone()
            .into_iter()
            .filter(|recent| {
                project_cache
                    .get(&recent.project_id)
                    .is_some_and(|project| {
                        project.cards.iter().any(|card| card.id == recent.card_id)
                    })
            })
            .collect();
        {
            let mut running = self
                .inner
                .running
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            running.shells.retain(|key, _| {
                let existed = shells_and_recent.0.contains_key(key);
                !existed
                    || project_cache.get(&key.0).is_some_and(|project| {
                        project.cards.iter().any(|candidate| candidate.id == key.1)
                    })
            });
            running.recent.retain(|row| {
                let existed = shells_and_recent.1.iter().any(|old| old.id == row.id);
                !existed
                    || project_cache.get(&row.project_id).is_some_and(|project| {
                        project.cards.iter().any(|card| card.id == row.card_id)
                    })
            });
        }
        Ok(RunningSnapshot {
            generated_ms: now_ms(),
            shells,
            background,
            engines,
            recent,
        })
    }

    pub async fn stop_background(&self, id: &str) -> Result<(), RuntimeError> {
        let Some(tracking) = &self.inner.tracking else {
            return Err(RuntimeError::NotFound(id.to_string()));
        };
        let (reply, result) = oneshot::channel();
        if tracking
            .send(TrackingWork::Stop {
                id: id.to_string(),
                reply,
            })
            .is_err()
        {
            return Err(RuntimeError::Agent(
                "process registry is unavailable".into(),
            ));
        }
        result
            .await
            .map_err(|_| RuntimeError::Agent("process registry is unavailable".into()))?
            .map_err(|error| match error {
                ProcessError::Untracked => RuntimeError::NotFound("process is not tracked".into()),
                ProcessError::StillRunning { remaining } => {
                    RuntimeError::ProcessStillRunning { remaining }
                }
                other => RuntimeError::Agent(other.to_string()),
            })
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

    pub async fn prompt_sections(
        &self,
        project: Option<&str>,
    ) -> Result<Vec<PromptSection>, RuntimeError> {
        self.inner.prompt_sections(project)
    }

    pub async fn set_prompt_section(
        &self,
        project: Option<&str>,
        key: PromptSectionKey,
        text: &str,
    ) -> Result<PromptSection, RuntimeError> {
        self.inner
            .change_prompt_section(project, key, Some(text))
            .await
    }

    pub async fn reset_prompt_section(
        &self,
        project: Option<&str>,
        key: PromptSectionKey,
    ) -> Result<PromptSection, RuntimeError> {
        self.inner.change_prompt_section(project, key, None).await
    }

    pub async fn user_chat_prompt(&self, project: &str) -> Result<String, RuntimeError> {
        self.inner.user_chat_prompt(project)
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
    fn task_runtime(&self) -> Option<Arc<crate::task_runtime::TaskRuntime>> {
        self.task_runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
            .and_then(Weak::upgrade)
    }
    fn begin_shell(&self, slot: &CardSlot, call_id: &str, args: &Value) -> Option<String> {
        let command = args
            .get("command")
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .or_else(|| {
                args.get("cmd")
                    .and_then(Value::as_str)
                    .filter(|text| !text.trim().is_empty())
            })?;
        let command = utf8_prefix(command, 4_096);
        let started_ms = now_ms();
        {
            let mut running = self
                .running
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            running.shells.insert(
                (slot.project.clone(), slot.card.clone(), call_id.to_string()),
                ShellCommand {
                    source: RunningSource::Ai,
                    project_id: slot.project.clone(),
                    card_id: slot.card.clone(),
                    command,
                    started_ms,
                    output: String::new(),
                },
            );
        }
        if let Some(tracking) = &self.tracking {
            let _ = tracking.send(TrackingWork::Started {
                owner: AgentProcessOwner {
                    project_id: slot.project.clone(),
                    card_id: slot.card.clone(),
                },
                id: call_id.to_string(),
                at_ms: started_ms,
            });
        }
        Some(call_id.to_string())
    }

    fn append_shell_output(&self, project: &str, card: &str, call_id: &str, text: &str) {
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(shell) =
            running
                .shells
                .get_mut(&(project.to_string(), card.to_string(), call_id.to_string()))
        {
            shell.output = utf8_suffix(text, 64 * 1024);
        }
    }

    fn finish_shell(
        &self,
        slot: &CardSlot,
        call_id: &str,
        result: RunningResult,
        final_text: Option<&str>,
    ) {
        let (shell, key) = {
            let key = (slot.project.clone(), slot.card.clone(), call_id.to_string());
            let mut running = self
                .running
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let shell = running.shells.remove(&key);
            (shell, key)
        };
        let Some(mut shell) = shell else {
            return;
        };
        if let Some(text) = final_text.filter(|text| !text.is_empty()) {
            shell.output = utf8_suffix(text, 64 * 1024);
        }
        let finished_ms = now_ms();
        let (project_name, card_name, device_id) = self
            .project_and_card(&shell.project_id, &shell.card_id)
            .map(|(project, card)| (project.name, card.name, card.device))
            .unwrap_or_else(|_| {
                (
                    shell.project_id.clone(),
                    shell.card_id.clone(),
                    "local".to_string(),
                )
            });
        {
            let recent = RunningRecent {
                id: shell_id(&shell.project_id, &shell.card_id, &key.2),
                source: shell.source,
                result,
                project_id: shell.project_id,
                project_name,
                card_id: shell.card_id,
                card_name,
                device_id,
                command: shell.command,
                started_ms: shell.started_ms,
                finished_ms,
                duration_ms: finished_ms.saturating_sub(shell.started_ms),
                output_tail: limited_tail(&shell.output),
            };
            let mut running = self
                .running
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            running.recent.insert(0, recent);
            running.recent.truncate(100);
        }
        if let Some(tracking) = &self.tracking {
            let _ = tracking.send(TrackingWork::Finished {
                owner: AgentProcessOwner {
                    project_id: slot.project.clone(),
                    card_id: slot.card.clone(),
                },
                id: call_id.to_string(),
                at_ms: finished_ms,
            });
        }
    }

    fn finish_all_shells(&self, slot: &CardSlot, result: RunningResult) {
        let ids = self
            .running
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .shells
            .keys()
            .filter(|(project, card, _)| project == &slot.project && card == &slot.card)
            .map(|(_, _, id)| id.clone())
            .collect::<Vec<_>>();
        for id in ids {
            self.finish_shell(slot, &id, result, None);
        }
    }

    async fn process_rows(&self) -> Result<Vec<ProcessSnapshot>, RuntimeError> {
        let Some(tracking) = &self.tracking else {
            return Ok(Vec::new());
        };
        let (reply, result) = oneshot::channel();
        if tracking.send(TrackingWork::Snapshot(reply)).is_err() {
            return Err(RuntimeError::Agent(
                "process registry is unavailable".into(),
            ));
        }
        result
            .await
            .map_err(|_| RuntimeError::Agent("process registry is unavailable".into()))?
            .map_err(|error| RuntimeError::Agent(error.to_string()))
    }

    fn remove_active_chat_if_current(&self, chat_key: &(String, String), run_id: u64) {
        let mut active = self
            .active_chats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if active
            .get(chat_key)
            .is_some_and(|current| current.run_id == run_id)
        {
            active.remove(chat_key);
        }
    }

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

    fn require_ai_card(card: &Card) -> Result<(), RuntimeError> {
        if card.kind == CardKind::Runner || card.engine.is_empty() {
            return Err(RuntimeError::Invalid(
                "a runner card has no engine".to_string(),
            ));
        }
        Ok(())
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
                human_send_intent: false,
                task_session_override: None,
                active_task_attempt: None,
                task_reply: None,
                stopping: false,
                pending_restart: false,
                restart_tries: 0,
                restart_generation: 0,
                pending_drop_restart: false,
                chain_count: 0,
                task_queue_problem_sent: false,
                malformed_question_attempt: None,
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

    async fn start_task_locked(
        self: &Arc<Self>,
        project: &str,
        card: &str,
        task: &aic_tasks::Task,
    ) -> Result<(), RuntimeError> {
        let slot = self.slot_for(project, card)?;
        let lifecycle = slot.lifecycle.lock().await;
        {
            let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            if data.human_send_intent {
                drop(data);
                let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                data.active_task_attempt = None;
                data.task_reply = None;
                return Err(RuntimeError::Invalid(
                    "a human message won the task claim race".to_string(),
                ));
            }
            if data.stopping {
                drop(lifecycle);
                return Err(RuntimeError::Invalid("card stopped".to_string()));
            }
        }

        let session_dir = self.store.chat_dir(project, card).join(&task.session_id);
        let (needs_switch, active) = {
            let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            let needs_switch = data.active;
            data.task_session_override = Some((task.session_id.clone(), session_dir));
            data.active_task_attempt = Some((task.id.clone(), task.attempt_no));
            data.task_reply = None;
            data.human_send_intent = false;
            let active = data.active;
            (needs_switch, active)
        };
        if needs_switch && active {
            self.stop_locked(&slot, project, card).await?;
        }

        self.start_locked(project, card, slot.clone()).await?;
        if let Some(tasks) = self.task_runtime() {
            if let Ok(store) = tasks.task_store(project).await {
                if let Ok(aic_tasks::TaskPage::Task(saved)) =
                    store.query(aic_tasks::TaskQuery::Task {
                        id: task.id.clone(),
                    })
                {
                    if saved.state != aic_tasks::TaskState::Running
                        || saved.attempt_no != task.attempt_no
                    {
                        return Err(RuntimeError::Invalid(
                            "task attempt is no longer running".to_string(),
                        ));
                    }
                }
            }
        }
        {
            let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            if data.human_send_intent {
                drop(data);
                let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                data.active_task_attempt = None;
                data.task_reply = None;
                return Err(RuntimeError::Invalid(
                    "a human message won the task claim race".to_string(),
                ));
            }
        }
        drop(lifecycle);

        let agent_guard = slot.agent.lock().await;
        if agent_guard.as_ref().is_none() {
            return Err(RuntimeError::Agent("the agent is not running".to_string()));
        }
        let text = if task.details.trim().is_empty() {
            task.title.clone()
        } else {
            format!("{}\n\n{}", task.title, task.details)
        };
        let inner = self.clone();
        let card_project = project.to_string();
        let card_id = card.to_string();
        let send_slot = slot.clone();
        let send_text = text;
        drop(agent_guard);
        tokio::spawn(async move {
            let agent = send_slot.agent.lock().await;
            if let Some(agent) = agent.as_ref() {
                let _ = agent.send(&send_text).await.map_err(|error| {
                    inner.debug_agent_error(&card_project, &card_id, "send", &error);
                    map_agent_error("send", error)
                });
            }
        });
        Ok(())
    }

    async fn start_card(self: &Arc<Self>, project: &str, card: &str) -> Result<(), RuntimeError> {
        let (_, card_data) = self.project_and_card(project, card)?;
        Self::require_ai_card(&card_data)?;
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
        Self::require_ai_card(&card_data)?;
        let engine = self
            .options
            .engines
            .get(&card_data.engine)
            .cloned()
            .ok_or_else(|| {
                RuntimeError::NotFound("the agent engine was not registered".to_string())
            })?;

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
            let override_data = {
                let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                data.task_session_override.clone()
            };
            if let Some((session_id, session_dir)) = override_data {
                let _ = session_id;
                if paths.host.is_none() {
                    std::fs::create_dir_all(&session_dir).map_err(|error| {
                        RuntimeError::Store(format!(
                            "could not create task session directory: {error}"
                        ))
                    })?;
                } else if let Some(host) = paths.host.as_ref() {
                    host.ensure_dir(&session_dir.to_string_lossy())
                        .await
                        .map_err(|error| RuntimeError::Agent(error.to_string()))?;
                }
            }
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
            let configured = device
                .as_ref()
                .and_then(|device: &Device| device.engine_command.as_deref())
                .or_else(|| {
                    self.options
                        .engine_commands
                        .get(&card_data.engine)
                        .map(Vec::as_slice)
                });
            let launch = Runtime {
                inner: self.clone(),
            }
            .resolve_engine_launch(&card_data.engine, device.is_none(), configured)?;
            if launch.command.is_empty() {
                return Err(RuntimeError::Invalid(
                    "empty command for the agent engine".to_string(),
                ));
            }
            let skill_dirs = self.script_dirs_for(&paths).await?;
            let wrapper = paths
                .host
                .clone()
                .map(|host| Arc::new(HostWrapper(host)) as Arc<dyn CommandWrapper>);
            let (session_id, session_dir) = {
                let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                if let Some((session_id, session_dir)) = data.task_session_override.clone() {
                    (session_id, session_dir)
                } else if data.session_generation == 0 {
                    (card_data.id.clone(), paths.chat_dir.clone())
                } else {
                    (
                        format!("{}-{}", card_data.id, data.session_generation),
                        paths.chat_dir.clone(),
                    )
                }
            };
            let spec = AgentSpec {
                engine_command: launch.command,
                working_dir: paths.working_dir.clone(),
                session_id,
                session_dir,
                model: card_data.model.clone(),
                tools: card_data.tools.clone(),
                thinking: card_data.thinking.clone(),
                system_prompt_file: Some(paths.system_prompt.clone()),
                skill_dirs,
                env: launch.env,
                wrapper,
                tap: self.options.debug.enabled().then(|| {
                    Arc::new(CardDebugTap {
                        debug: self.options.debug.clone(),
                        project: project.to_string(),
                        card: card.to_string(),
                        slot: slot.clone(),
                    }) as Arc<dyn AgentTap>
                }),
                process_owner: (device.is_none()).then(|| AgentProcessOwner {
                    project_id: project.to_string(),
                    card_id: card.to_string(),
                }),
                process_lifecycle: device
                    .is_none()
                    .then(|| self.options.process_lifecycle.clone())
                    .flatten(),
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
        let (_, card_data) = self.project_and_card(project, card)?;
        Self::require_ai_card(&card_data)?;
        let slot = self.slot_for(project, card)?;
        if human {
            let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            data.chain_count = 0;
            data.task_queue_problem_sent = false;
            data.human_send_intent = true;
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
        let (_, card_data) = self.project_and_card(project, card)?;
        Self::require_ai_card(&card_data)?;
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
        let task_attempt = slot
            .data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .active_task_attempt
            .take();
        if let Some((task_id, attempt_no)) = task_attempt {
            if let Some(tasks) = self.task_runtime() {
                let _ = tasks
                    .fail(project, &task_id, Some(attempt_no), "stopped by you")
                    .await;
            }
        }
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
        if let Ok(mut agent) = slot.agent.try_lock() {
            if let Some(agent) = agent.take() {
                let _ = agent.stop(self.options.stop_grace).await;
            }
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
        let (_, card_data) = self.project_and_card(project, card)?;
        Self::require_ai_card(&card_data)?;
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
        let (_, card_data) = self.project_and_card(project, card)?;
        Self::require_ai_card(&card_data)?;
        self.stop_card(project, card).await?;
        self.start_card(project, card).await
    }

    async fn models(
        self: &Arc<Self>,
        project: &str,
        card: &str,
    ) -> Result<Vec<ModelInfo>, RuntimeError> {
        let (_, card_data) = self.project_and_card(project, card)?;
        Self::require_ai_card(&card_data)?;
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
        let (_, card_data) = self.project_and_card(project, card)?;
        Self::require_ai_card(&card_data)?;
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
        let (_, mut saved) = self.project_and_card(project, card)?;
        Self::require_ai_card(&saved)?;
        let slot = self.slot_for(project, card)?;
        let lifecycle = slot.lifecycle.lock().await;
        let (active, state) = {
            let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
            (data.active, data.status.state)
        };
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

    fn prompt_sections(&self, project: Option<&str>) -> Result<Vec<PromptSection>, RuntimeError> {
        let global = self.store.load_global_prompts().map_err(map_store_error)?;
        let project_prompts = match project {
            Some(project) => Some(
                self.store
                    .load_project_prompts(project)
                    .map_err(map_store_error)?,
            ),
            None => None,
        };
        aic_coord::prompt_sections(&global, project_prompts.as_ref()).map_err(map_prompt_error)
    }

    fn user_chat_prompt(&self, project: &str) -> Result<String, RuntimeError> {
        let project_data = self.store.load_project(project).map_err(map_store_error)?;
        let sections = self.prompt_sections(Some(project))?;
        Ok(assemble_user_chat_prompt(
            &sections,
            &UserChatPromptInput {
                project_name: &project_data.name,
                project_id: &project_data.id,
            },
        ))
    }

    async fn change_prompt_section(
        self: &Arc<Self>,
        project: Option<&str>,
        key: PromptSectionKey,
        text: Option<&str>,
    ) -> Result<PromptSection, RuntimeError> {
        if let Some(text) = text {
            aic_coord::validate_prompt_text(key, text).map_err(map_prompt_error)?;
        } else {
            aic_coord::validate_prompt_text(key, "").map_err(map_prompt_error)?;
        }

        let _guard = self.prompt_mutations.lock().await;
        let mut global = self.store.load_global_prompts().map_err(map_store_error)?;
        let mut project_prompts = match project {
            Some(project) => Some(
                self.store
                    .load_project_prompts(project)
                    .map_err(map_store_error)?,
            ),
            None => None,
        };
        let old_global_sections =
            aic_coord::prompt_sections(&global, None).map_err(map_prompt_error)?;
        let lower_text = old_global_sections
            .iter()
            .find(|section| section.key == key)
            .map(|section| section.text.as_str())
            .unwrap_or_default();
        let snapshots = self.prompt_snapshots_before_change(project, &global).await;

        let updated = match project_prompts.as_mut() {
            Some(overrides) => {
                if let Some(text) = text {
                    let project_lower = lower_text;
                    if text == project_lower {
                        overrides.remove(key.as_str());
                    } else {
                        overrides.insert(key.as_str().to_string(), text.to_string());
                    }
                } else {
                    overrides.remove(key.as_str());
                }
                self.store
                    .save_project_prompts(project.expect("checked project map"), overrides)
                    .map_err(map_store_error)?;
                aic_coord::prompt_sections(&global, Some(overrides)).map_err(map_prompt_error)?
            }
            None => {
                if let Some(text) = text {
                    let default = aic_coord::prompt_sections(&PromptOverrides::new(), None)
                        .map_err(map_prompt_error)?
                        .into_iter()
                        .find(|section| section.key == key)
                        .map(|section| section.text)
                        .unwrap_or_default();
                    if text == default {
                        global.remove(key.as_str());
                    } else {
                        global.insert(key.as_str().to_string(), text.to_string());
                    }
                } else {
                    global.remove(key.as_str());
                }
                self.store
                    .save_global_prompts(&global)
                    .map_err(map_store_error)?;
                aic_coord::prompt_sections(&global, None).map_err(map_prompt_error)?
            }
        };
        let changed = updated
            .iter()
            .find(|section| section.key == key)
            .cloned()
            .ok_or_else(|| {
                RuntimeError::Invalid(format!("unknown prompt section {}", key.as_str()))
            })?;

        let mut restart = Vec::new();
        for snapshot in snapshots {
            let new_project_prompts = if project == Some(snapshot.project.id.as_str()) {
                project_prompts
                    .as_ref()
                    .unwrap_or(&snapshot.project_prompts)
            } else {
                &snapshot.project_prompts
            };
            let Ok(sections) = aic_coord::prompt_sections(&global, Some(new_project_prompts))
            else {
                continue;
            };
            let Ok(prompt) = self
                .system_prompt_for_sections(
                    &snapshot.project,
                    &snapshot.card,
                    &snapshot.paths,
                    &sections,
                )
                .await
            else {
                continue;
            };
            if prompt != snapshot.prompt {
                restart.push(snapshot.slot);
            }
        }
        drop(_guard);

        for slot in restart {
            let (active, state) = {
                let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                (data.active, data.status.state)
            };
            if !active {
                continue;
            }
            if state == CardState::Running {
                slot.data
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .pending_restart = true;
            } else {
                let _ = self.restart_card(&slot.project, &slot.card).await;
            }
        }
        Ok(changed)
    }

    async fn prompt_snapshots_before_change(
        &self,
        project: Option<&str>,
        global: &PromptOverrides,
    ) -> Vec<ActivePromptSnapshot> {
        let slots = {
            self.slots
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .values()
                .filter(|slot| project.map_or(true, |project| slot.project == project))
                .cloned()
                .collect::<Vec<_>>()
        };
        let mut snapshots = Vec::new();
        for slot in slots {
            let (active, paths) = {
                let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                (data.active, data.paths.clone())
            };
            let Some(paths) = paths else {
                continue;
            };
            if !active {
                continue;
            }
            let Ok((project_data, card)) = self.project_and_card(&slot.project, &slot.card) else {
                continue;
            };
            let Ok(project_prompts) = self.store.load_project_prompts(&project_data.id) else {
                continue;
            };
            let Ok(sections) = aic_coord::prompt_sections(global, Some(&project_prompts)) else {
                continue;
            };
            let Ok(prompt) = self
                .system_prompt_for_sections(&project_data, &card, &paths, &sections)
                .await
            else {
                continue;
            };
            snapshots.push(ActivePromptSnapshot {
                slot,
                project: project_data,
                card,
                paths,
                project_prompts,
                prompt,
            });
        }
        snapshots
    }

    async fn system_prompt(&self, project: &str, card: &str) -> Result<String, RuntimeError> {
        let (project_data, card_data) = self.project_and_card(project, card)?;
        if card_data.kind == CardKind::Runner {
            return Ok(String::new());
        }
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
        let sections = self.prompt_sections(Some(&project.id))?;
        self.system_prompt_for_sections(project, card, paths, &sections)
            .await
    }

    async fn system_prompt_for_sections(
        &self,
        project: &Project,
        card: &Card,
        paths: &ResolvedPaths,
        sections: &[PromptSection],
    ) -> Result<String, RuntimeError> {
        if card.kind == CardKind::Runner {
            return Ok(String::new());
        }
        let prompt = paths
            .read_file(&paths.prompt)
            .await
            .map_err(RuntimeError::Store)?;
        let workers = project
            .cards
            .iter()
            .filter(|worker| worker.parent.as_deref() == Some(card.id.as_str()))
            .map(|worker| WorkerInfo {
                id: worker.id.clone(),
                name: worker.name.clone(),
                about: String::new(),
            })
            .collect::<Vec<_>>();
        let memory_path =
            (card.device == "local").then(|| self.store.project_dir(&project.id).join("memory.md"));
        let memory = memory_path.as_ref().map(|path| path.to_string_lossy());
        let device_ids: Vec<String> = project
            .devices
            .iter()
            .map(|device| device.id.clone())
            .collect();
        Ok(assemble_card_prompt(
            sections,
            &CardPromptInput {
                own_prompt: &prompt,
                memory: memory.as_deref(),
                notes: &paths.notes.to_string_lossy(),
                notes_detail: &paths.notes_detail.to_string_lossy(),
                plan: &paths.plan.to_string_lossy(),
                shared_scripts: &paths.shared_scripts.to_string_lossy(),
                scripts: &paths.scripts.to_string_lossy(),
                tools: card.tools.as_deref(),
                is_worker: card.parent.is_some(),
                is_runner: card.kind == CardKind::Runner,
                workers: &workers,
                can_add_cards: project.lead_can_add_cards && card.parent.is_none(),
                devices: &device_ids,
                max_chain: self.options.max_chain,
            },
        ))
    }

    async fn set_prompt(
        self: &Arc<Self>,
        project: &str,
        card: &str,
        text: &str,
    ) -> Result<(), RuntimeError> {
        let (project_data, card_data) = self.project_and_card(project, card)?;
        Self::require_ai_card(&card_data)?;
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
        if card_data.kind == CardKind::Runner && file == CardFile::Prompt {
            return Ok(String::new());
        }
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
                        if data.active_task_attempt.is_some() {
                            data.task_reply = Some(text.clone());
                        }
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
                    self.begin_shell(&slot, &call_id, &args);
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
                            if let ApprovalDecision::Reject { reason } =
                                approvals.request(req).await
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
                AgentEvent::ToolOutput { call_id, text } => {
                    self.append_shell_output(&slot.project, &slot.card, &call_id, &text);
                }
                AgentEvent::ToolFinished {
                    call_id,
                    is_error,
                    text,
                    ..
                } => {
                    self.finish_shell(
                        &slot,
                        &call_id,
                        if is_error {
                            RunningResult::Error
                        } else {
                            RunningResult::Success
                        },
                        Some(&text),
                    );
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
                    if aborted {
                        self.finish_all_shells(&slot, RunningResult::Stopped);
                    }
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
                    let task_terminal = {
                        let mut data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        let suppress_malformed = data
                            .malformed_question_attempt
                            .as_ref()
                            .is_some_and(|(task_id, attempt_no, count)| {
                                data.active_task_attempt
                                    .as_ref()
                                    .map(|(active_id, active_attempt)| {
                                        active_id == task_id
                                            && active_attempt == attempt_no
                                            && *count == 1
                                    })
                                    .unwrap_or(false)
                            });
                        let active = if suppress_malformed {
                            None
                        } else {
                            data.active_task_attempt.take()
                        };
                        let reply = data.task_reply.take();
                        data.human_send_intent = false;
                        active.map(|(task_id, attempt_no)| (task_id, attempt_no, reply))
                    };
                    if let Some((task_id, attempt_no, reply)) = task_terminal {
                        if !aborted {
                            if model_error {
                                let project = slot.project.clone();
                                let detail = slot
                                    .data
                                    .lock()
                                    .unwrap_or_else(|error| error.into_inner())
                                    .status
                                    .last_error
                                    .clone()
                                    .unwrap_or_else(|| "model call failed".to_string());
                                let inner = self.clone();
                                tokio::spawn(async move {
                                    if let Some(tasks) = inner.task_runtime() {
                                        let _ = tasks
                                            .fail(&project, &task_id, Some(attempt_no), detail)
                                            .await;
                                        tasks.wake(
                                            &project,
                                            crate::task_runtime::ScheduleWake::CardIdle,
                                        );
                                    }
                                });
                            } else {
                                let inner = self.clone();
                                let project = slot.project.clone();
                                tokio::spawn(async move {
                                    if let Some(tasks) = inner.task_runtime() {
                                        let _ = tasks
                                            .settle(&project, &task_id, attempt_no, reply)
                                            .await;
                                        tasks.wake(
                                            &project,
                                            crate::task_runtime::ScheduleWake::CardIdle,
                                        );
                                    }
                                });
                            }
                        }
                    }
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
                AgentEvent::ProcessTrackingFailed { text } => {
                    let _ = self.record_event(
                        &slot,
                        json!({
                            "type": "notice",
                            "text": format!("Process tracking failed: {text}")
                        }),
                    );
                    if self.options.debug.enabled() {
                        self.options.debug.log(
                            Entry::new(
                                Level::Warn,
                                "process.track_failed",
                                "Process tracking failed for the card.",
                            )
                            .card(&slot.project, &slot.card)
                            .data(json!({"error": text})),
                        );
                    }
                }
                AgentEvent::Exited { code, detail } => {
                    self.finish_all_shells(
                        &slot,
                        if slot
                            .data
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .stopping
                        {
                            RunningResult::Stopped
                        } else {
                            RunningResult::Error
                        },
                    );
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
                    if !stopping {
                        let task_attempt = slot
                            .data
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .active_task_attempt
                            .take();
                        if let Some((task_id, attempt_no)) = task_attempt {
                            let inner = self.clone();
                            let project = slot.project.clone();
                            let detail = detail.clone();
                            tokio::spawn(async move {
                                if let Some(tasks) = inner.task_runtime() {
                                    let _ = tasks
                                        .fail(&project, &task_id, Some(attempt_no), detail)
                                        .await;
                                    tasks.wake(
                                        &project,
                                        crate::task_runtime::ScheduleWake::CardIdle,
                                    );
                                }
                            });
                        }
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
        self.finish_all_shells(&slot, RunningResult::Error);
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

    fn record_event(&self, slot: &CardSlot, mut event: Value) -> Result<(), RuntimeError> {
        if let Some(task_id) = slot
            .data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .active_task_attempt
            .as_ref()
            .map(|(task_id, _)| task_id.clone())
        {
            if let Value::Object(fields) = &mut event {
                fields.insert("task_id".to_string(), Value::String(task_id));
            }
        }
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
        let blocks = aic_coord::parse_blocks(&text);
        let mut question_blocks: Vec<QuestionBlock> = Vec::new();
        let mut malformed_question = false;
        for block in &blocks {
            match block {
                Ok(Block::Question(question)) => question_blocks.push(question.clone()),
                Err(error) if error.block.eq_ignore_ascii_case("aic-question") => {
                    malformed_question = true;
                }
                _ => {}
            }
        }

        if lead.parent.is_some() {
            if !question_blocks.is_empty() {
                let attempt = slot
                    .data
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .active_task_attempt
                    .as_ref()
                    .map(|(task_id, attempt_no)| (task_id.clone(), *attempt_no));
                if let Some(tasks) = self.task_runtime() {
                    let joined = QuestionBlock {
                        items: crate::runtime::questions::join_items(&question_blocks),
                    };
                    let attempt_no = attempt.as_ref().map(|(_, attempt_no)| *attempt_no);
                    let changed_files = !slot
                        .data
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .status
                        .running_tools
                        .is_empty();
                    slot.data
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .malformed_question_attempt = None;
                    let _ = tasks
                        .open_question(&slot.card, joined, attempt_no, changed_files)
                        .await;
                }
            } else if malformed_question {
                let active = slot
                    .data
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .active_task_attempt
                    .clone();
                if let Some((task_id, attempt_no)) = active {
                    let count = {
                        let data = slot.data.lock().unwrap_or_else(|error| error.into_inner());
                        match data.malformed_question_attempt {
                            Some((ref current, ref current_attempt, count))
                                if current == &task_id && *current_attempt == attempt_no =>
                            {
                                count
                            }
                            _ => 0,
                        }
                    };
                    if count == 0 {
                        slot.data
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .malformed_question_attempt = Some((task_id, attempt_no, 1));
                        let message =
                            "aic-question block error: add a valid question with a recommendation";
                        let _ = self.send_internal(&slot.project, &slot.card, message).await;
                    } else if let Some(tasks) = self.task_runtime() {
                        slot.data
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .malformed_question_attempt = Some((task_id.clone(), attempt_no, 2));
                        let changed_files = !slot
                            .data
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .status
                            .running_tools
                            .is_empty();
                        let raw = QuestionBlock {
                            items: vec![aic_coord::QuestionItem {
                                number: 1,
                                question: text.trim().to_string(),
                                options: Vec::new(),
                                recommended: text.trim().to_string(),
                            }],
                        };
                        let _ = tasks
                            .open_question(&slot.card, raw, Some(attempt_no), changed_files)
                            .await;
                    }
                } else {
                    let _ = self.record_event(
                        &slot,
                        json!({
                            "type": "notice",
                            "text": "This card is asking you a question. Answer in its chat."
                        }),
                    );
                }
            }
            return;
        }
        if !question_blocks.is_empty() {
            let attempt = slot
                .data
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .active_task_attempt
                .as_ref()
                .map(|(task_id, attempt_no)| (task_id.clone(), *attempt_no));
            if let Some(tasks) = self.task_runtime() {
                let joined = QuestionBlock {
                    items: crate::runtime::questions::join_items(&question_blocks),
                };
                let attempt_no = attempt.as_ref().map(|(_, attempt_no)| *attempt_no);
                let changed_files = !slot
                    .data
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .status
                    .running_tools
                    .is_empty();
                slot.data
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .malformed_question_attempt = None;
                let _ = tasks
                    .open_question(&slot.card, joined, attempt_no, changed_files)
                    .await;
            }
        }
        let mut handled_task = false;
        for block in blocks {
            let Ok(parsed) = &block else {
                match block {
                    Err(error) => {
                        if error.block.eq_ignore_ascii_case("aic-question") {
                            let active = slot
                                .data
                                .lock()
                                .unwrap_or_else(|error| error.into_inner())
                                .active_task_attempt
                                .clone();
                            if let Some((task_id, attempt_no)) = active {
                                let count = {
                                    let data =
                                        slot.data.lock().unwrap_or_else(|error| error.into_inner());
                                    match data.malformed_question_attempt {
                                        Some((ref current, ref current_attempt, count))
                                            if current == &task_id
                                                && *current_attempt == attempt_no =>
                                        {
                                            count
                                        }
                                        _ => 0,
                                    }
                                };
                                if count == 0 {
                                    slot.data
                                        .lock()
                                        .unwrap_or_else(|error| error.into_inner())
                                        .malformed_question_attempt =
                                        Some((task_id, attempt_no, 1));
                                    let message = "aic-question block error: add a valid question with a recommendation";
                                    let _ = self
                                        .send_internal(&slot.project, &slot.card, message)
                                        .await;
                                } else if let Some(tasks) = self.task_runtime() {
                                    slot.data
                                        .lock()
                                        .unwrap_or_else(|error| error.into_inner())
                                        .malformed_question_attempt =
                                        Some((task_id.clone(), attempt_no, 2));
                                    let raw = QuestionBlock {
                                        items: vec![aic_coord::QuestionItem {
                                            number: 1,
                                            question: text.trim().to_string(),
                                            options: Vec::new(),
                                            recommended: text.trim().to_string(),
                                        }],
                                    };
                                    let _ = tasks
                                        .open_question(&slot.card, raw, Some(attempt_no), false)
                                        .await;
                                }
                                continue;
                            }
                        }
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
                    Ok(_) => unreachable!(),
                }
                continue;
            };
            if matches!(parsed, Block::Task(_)) {
                if handled_task {
                    continue;
                }
                handled_task = true;
            }
            match block {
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
                    let task_id = if let Some(tasks) = self.task_runtime() {
                        if let Ok(store) = tasks.task_store(&slot.project).await {
                            let groups = match store.query(TaskQuery::Groups { archived: false }) {
                                Ok(TaskPage::Groups(groups)) => groups,
                                _ => Vec::new(),
                            };
                            let handoff_name = format!("Hand-offs from {}", lead.name);
                            let group_id = match groups
                                .into_iter()
                                .find(|group| group.name.eq_ignore_ascii_case(&handoff_name))
                            {
                                Some(group) => group.id,
                                None => match store.apply(TaskMutation::CreateGroup(CreateGroup {
                                    name: handoff_name,
                                    archive_after_hours: None,
                                })) {
                                    Ok(aic_tasks::TaskEvent::GroupChanged { group }) => group.id,
                                    _ => String::new(),
                                },
                            };
                            if !group_id.is_empty() {
                                let continue_session = if session == "continue" {
                                    match store.query(TaskQuery::Tasks {
                                        group_id: None,
                                        state: None,
                                        archived: true,
                                    }) {
                                        Ok(TaskPage::Tasks(tasks)) => tasks
                                            .into_iter()
                                            .filter(|saved| {
                                                saved.target.as_deref() == Some(worker.id.as_str())
                                                    || saved.card_id.as_deref()
                                                        == Some(worker.id.as_str())
                                            })
                                            .max_by_key(|saved| saved.updated_at_ms)
                                            .map(|saved| saved.session_id),
                                        _ => None,
                                    }
                                    .or_else(|| Some(worker.id.clone()))
                                } else {
                                    None
                                };
                                match store.apply(TaskMutation::CreateTask(CreateTask {
                                    group_id,
                                    title: format!("Task for {}", worker.name),
                                    details: task.clone(),
                                    kind: TaskKind::Ai,
                                    target: Some(worker.id.clone()),
                                    depends_on: Vec::new(),
                                    related: Vec::new(),
                                    order: None,
                                    command: None,
                                    sequence: false,
                                    source: TaskSource::Ai,
                                    source_lead_id: Some(lead.id.clone()),
                                    session_id: continue_session,
                                })) {
                                    Ok(aic_tasks::TaskEvent::TasksChanged { tasks }) => tasks
                                        .into_iter()
                                        .find(|saved| saved.details == task)
                                        .map(|saved| saved.id),
                                    _ => None,
                                }
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(tasks) = self.task_runtime() {
                        tasks.wake(&slot.project, crate::task_runtime::ScheduleWake::TaskAdded);
                    }
                    let assignment = self.add_assignment(&slot, &worker, task.clone(), task_id);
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
                    if self.task_runtime().is_none() {
                        let inner = self.clone();
                        let project_id = slot.project.clone();
                        let lead_card = slot.card.clone();
                        let worker_id = worker.id.clone();
                        let worker_name = worker.name.clone();
                        tokio::spawn(async move {
                            if let Err(error) =
                                inner.send(&project_id, &worker_id, &task, false).await
                            {
                                inner.finish_assignment(assignment, AssignmentStatus::Failed);
                                if let Ok(lead_slot) = inner.slot_for(&project_id, &lead_card) {
                                    inner.debug_handoff_rejected(
                                        &lead_slot,
                                        &worker_id,
                                        &format!(
                                            "could not start worker '{}': {error}",
                                            worker_name
                                        ),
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
                            kind: CardKind::Ai,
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
                Ok(Block::Task(task)) => {
                    if let Some(tasks) = self.task_runtime() {
                        if let Ok(store) = tasks.task_store(&slot.project).await {
                            let groups = match store.query(TaskQuery::Groups { archived: false }) {
                                Ok(TaskPage::Groups(groups)) => groups,
                                _ => Vec::new(),
                            };
                            let group = groups
                                .into_iter()
                                .find(|group| group.name.eq_ignore_ascii_case(&task.group));
                            let group_id = match group {
                                Some(group) => group.id,
                                None => match store.apply(TaskMutation::CreateGroup(CreateGroup {
                                    name: task.group.clone(),
                                    archive_after_hours: None,
                                })) {
                                    Ok(aic_tasks::TaskEvent::GroupChanged { group }) => group.id,
                                    _ => continue,
                                },
                            };
                            let kind = if task.kind.eq_ignore_ascii_case("command") {
                                TaskKind::Command
                            } else {
                                TaskKind::Ai
                            };
                            let target = task.target.clone();
                            let command =
                                task.command.as_ref().map(|line| aic_tasks::TaskCommand {
                                    line: Some(line.clone()),
                                    script: task.script.clone(),
                                    working_dir: task.cwd.clone(),
                                    timeout_seconds: task.timeout_seconds,
                                });
                            let _ = store.apply(TaskMutation::CreateTask(CreateTask {
                                group_id,
                                title: task.title.clone(),
                                details: task.details.clone(),
                                kind,
                                target,
                                depends_on: task.depends_on.clone(),
                                related: task.related.clone(),
                                order: task.order,
                                command,
                                sequence: task.sequence,
                                source: TaskSource::Ai,
                                source_lead_id: Some(slot.card.clone()),
                                session_id: None,
                            }));
                        }
                        tasks.wake(&slot.project, crate::task_runtime::ScheduleWake::TaskAdded);
                    }
                }
                Ok(Block::Question(_)) => {}
                Err(_) => unreachable!(),
            }
        }
    }

    fn add_assignment(
        &self,
        lead: &CardSlot,
        worker: &Card,
        task: String,
        task_id: Option<String>,
    ) -> u64 {
        let id = self.next_assignment.fetch_add(1, Ordering::Relaxed);
        let assignment = Assignment {
            id,
            project: lead.project.clone(),
            lead: lead.card.clone(),
            worker: worker.id.clone(),
            task,
            task_id,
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
        let mut retained = Vec::new();
        for id in open {
            let task_id = self
                .assignments
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .iter()
                .find(|assignment| assignment.id == id)
                .and_then(|assignment| assignment.task_id.clone());
            let waiting = if let (Some(tasks), Some(task_id)) = (self.task_runtime(), task_id) {
                if let Ok(store) = tasks.task_store(&worker_slot.project).await {
                    match store.query(TaskQuery::Task { id: task_id }) {
                        Ok(TaskPage::Task(task)) => task.state == TaskState::WaitingAnswer,
                        _ => false,
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if waiting {
                retained.push(id);
            } else if let Some(assignment) = self.finish_assignment(id, AssignmentStatus::Reported)
            {
                finished.push(assignment);
            }
        }
        if !retained.is_empty() {
            worker_slot
                .data
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .open_assignments
                .extend(retained);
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

fn map_prompt_error(error: PromptError) -> RuntimeError {
    match error {
        PromptError::UnknownKey(value) => RuntimeError::NotFound(value),
        other => RuntimeError::Invalid(other.to_string()),
    }
}

fn map_agent_error(action: &str, error: AgentError) -> RuntimeError {
    match error {
        AgentError::StartFailed(detail) => RuntimeError::Agent(format!(
            "{action}: the agent engine is not installed or is not on PATH: {detail}"
        )),
        other => RuntimeError::Agent(format!("{action}: {other}")),
    }
}

fn map_provider_error(error: AgentError) -> RuntimeError {
    match error {
        AgentError::ProviderInvalid(message) | AgentError::ProviderRefused(message) => {
            RuntimeError::Invalid(message)
        }
        AgentError::ProviderNotFound(message) => RuntimeError::NotFound(message),
        AgentError::ProviderUnavailable(message) => RuntimeError::Limit(message),
        AgentError::ProviderStorage(message) => RuntimeError::Store(message),
        other => RuntimeError::Store(other.to_string()),
    }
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
