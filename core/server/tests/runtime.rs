use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Once};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use aic_agent::{
    Agent, AgentError, AgentEvent, AgentProcessIdentity, AgentProcessLifecycle, AgentProcessOwner,
    AgentSpec, Engine, EngineLaunch, EngineLaunchResolver, EngineProcess, ModelInfo,
    PreparedProcess, ProcessAttachment,
};
use aic_coord::PromptSectionKey;
use aic_debug::DebugLog;
use aic_host::{
    Host, HostCommand, HostError, LocalHost, ProcessError, ProcessKind, ProcessRegistry,
    ProcessSnapshot,
};
use aic_server::{
    AssignmentStatus, CardState, DefaultHosts, HostProvider, Runtime, RuntimeError, RuntimeOptions,
};
use aic_store::{Card, CardFile, Device, Limits, NewCard, NewProject, Project, Store};
use serde_json::Value;
use tempfile::TempDir;

/*
Prompt runtime contract fixed by these tests:

pub async fn prompt_sections(
    &self,
    project: Option<&str>,
) -> Result<Vec<PromptSection>, RuntimeError>;
pub async fn set_prompt_section(
    &self,
    project: Option<&str>,
    key: PromptSectionKey,
    text: &str,
) -> Result<PromptSection, RuntimeError>;
pub async fn reset_prompt_section(
    &self,
    project: Option<&str>,
    key: PromptSectionKey,
) -> Result<PromptSection, RuntimeError>;

`AgentSpec` and `Card` have no `replace_system_prompt` field. Prompt changes
restart an affected active card at once when idle or after settlement when busy,
without changing `session_id`.

Running core contract:

AgentSpec carries `process_owner: Option<AgentProcessOwner>` and
`process_lifecycle: Option<Arc<dyn AgentProcessLifecycle>>`.
AgentEvent carries `ProcessTrackingFailed { text }`.
RuntimeOptions carries optional lifecycle and registry trait objects.
Runtime exposes `running_snapshot(metrics: bool)` and
`stop_background(id: &str)`.

Only AI cards have engine process rows. `Card.kind` is already part of the
store; runner rows and process-free runners are integrated later. Shell command
history uses source strings now, ready for `"runner"` later.
*/

const WAIT: Duration = Duration::from_secs(20);

/*
 * Portable-engine runtime contract for m6-04, fixed by the tests below.
 *
 * core/agent/src/lib.rs:
 *   EngineLaunch and EngineLaunchResolver have the signatures fixed in
 *   core/pi/tests/install.rs. EngineLaunch carries the complete `command` and `env`.
 *
 * core/server/src/runtime.rs:
 *   RuntimeOptions has a new
 *   `pub engine_launch_resolver: Option<Arc<dyn EngineLaunchResolver>>` field.
 *   A non-empty entry in `engine_commands` is the human/configured command. Runtime
 *   passes the store root, whether the card is local, and that command to the
 *   resolver, then puts the resolved command and variables in AgentSpec.
 *   For a local portable launch, the resolver's command and PI_CODING_AGENT_DIR
 *   variable reach the engine unchanged. Existing human-command behavior is unchanged.
 */

/// The fake Pi program built by the `aic-pi` package.
fn fake_pi() -> String {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let ok = Command::new(cargo)
            .args(["build", "-p", "aic-pi", "--bin", "fake-pi"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok, "could not build fake-pi");
    });
    let exe = std::env::current_exe().unwrap();
    let file = format!("fake-pi{}", std::env::consts::EXE_SUFFIX);
    exe.parent()
        .unwrap()
        .ancestors()
        .map(|dir| dir.join(&file))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("could not find {file} near {}", exe.display()))
        .to_string_lossy()
        .into_owned()
}

fn has_standalone_pi(text: &str) -> bool {
    text.split(|character: char| !character.is_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("pi"))
}

fn assert_neutral_engine_text(text: &str) {
    assert!(text.to_ascii_lowercase().contains("engine"), "{text:?}");
    assert!(!has_standalone_pi(text), "{text:?}");
}

struct Env {
    _dir: TempDir,
    store: Arc<Store>,
    rt: Arc<Runtime>,
}

fn env_with(change: impl FnOnce(&mut RuntimeOptions)) -> Env {
    let dir = TempDir::new().unwrap();
    let store = Arc::new(Store::new(dir.path()));
    let mut options = RuntimeOptions::with_pi(vec![fake_pi()]);
    change(&mut options);
    let rt = Runtime::new(store.clone(), options);
    Env {
        _dir: dir,
        store,
        rt,
    }
}

fn env() -> Env {
    env_with(|_| {})
}

impl Env {
    /// A project "p" whose first card plays `scenario`.
    fn project(&self, scenario: &str) -> Project {
        let project = self
            .store
            .create_project(NewProject {
                name: "p".into(),
                ..NewProject::default()
            })
            .unwrap();
        self.set_scenario("main", scenario);
        project
    }

    fn set_scenario(&self, card: &str, scenario: &str) {
        let mut c = self.card(card);
        c.model = Some(format!("scenario:{scenario}"));
        self.store.update_card("p", c).unwrap();
    }

    fn card(&self, id: &str) -> Card {
        let project = self.store.load_project("p").unwrap();
        project
            .cards
            .into_iter()
            .find(|c| c.id == id)
            .expect("card exists")
    }

    fn worker(&self, name: &str, scenario: &str) -> Card {
        self.store
            .add_card(
                "p",
                NewCard {
                    name: name.into(),
                    model: Some(format!("scenario:{scenario}")),
                    parent: Some("main".into()),
                    created_by: "human".into(),
                    ..NewCard::default()
                },
            )
            .unwrap()
    }

    fn log(&self, card: &str) -> Vec<Value> {
        self.store
            .read_events("p", card, 0)
            .unwrap()
            .into_iter()
            .map(|e| e.event)
            .collect()
    }

    fn of_type(&self, card: &str, kind: &str) -> Vec<Value> {
        self.log(card)
            .into_iter()
            .filter(|e| e["type"] == kind)
            .collect()
    }

    fn texts(&self, card: &str, kind: &str) -> Vec<String> {
        self.of_type(card, kind)
            .iter()
            .map(|e| e["text"].as_str().unwrap_or("").to_string())
            .collect()
    }

    fn state(&self, card: &str) -> CardState {
        self.rt.status("p", card).unwrap().state
    }

    async fn until(&self, what: &str, done: impl Fn(&Env) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done(self) {
            assert!(Instant::now() < deadline, "timed out waiting for: {what}");
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Waits until `card` has settled `n` runs and is idle again.
    async fn runs(&self, card: &str, n: usize) {
        self.until(&format!("{card} to settle {n} run(s)"), |e| {
            e.of_type(card, "run_settled").len() >= n && e.state(card) == CardState::Idle
        })
        .await;
    }
}

fn in_order(have: &[String], want: &[&str]) -> bool {
    let mut rest = have.iter();
    want.iter().all(|w| rest.any(|h| h == w))
}

fn types(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .map(|e| e["type"].as_str().unwrap_or("").to_string())
        .collect()
}

/*
Project-chat runtime contract for m6-03 (fixed by these tests):
- Every ask-once AgentSpec has Some(Vec::new()) for tools: no tools, not defaults.
- AskOnceResult.aborted is the runtime terminal signal that the HTTP layer saves as
  outcome "stopped".
- A stop aborts one run, observes one settlement, stops one engine session, and
  cannot settle the same turn again.
- The three-minute deadline remains fixed today, so these tests do not wait for it;
  timeout persistence is covered through the public route when a short test input exists.
*/
#[derive(Clone, Copy)]
enum RecordingFinish {
    CompleteOnSend,
    TaskOnSend,
    WaitForAbort,
    ShellComplete,
    ShellHold,
    TrackingFailure,
}

struct RecordingEngine {
    specs: std::sync::Mutex<Vec<AgentSpec>>,
    sent: Arc<std::sync::Mutex<Vec<String>>>,
    finish: RecordingFinish,
    aborts: Arc<AtomicUsize>,
    settlements: Arc<AtomicUsize>,
    stops: Arc<AtomicUsize>,
    next_call: Arc<AtomicUsize>,
}

struct RecordingAgent {
    events: tokio::sync::mpsc::UnboundedSender<AgentEvent>,
    sent: Arc<std::sync::Mutex<Vec<String>>>,
    finish: RecordingFinish,
    aborts: Arc<AtomicUsize>,
    settlements: Arc<AtomicUsize>,
    stops: Arc<AtomicUsize>,
    next_call: Arc<AtomicUsize>,
    process_owner: Option<AgentProcessOwner>,
    process_lifecycle: Option<Arc<dyn AgentProcessLifecycle>>,
}

#[async_trait::async_trait]
impl Engine for RecordingEngine {
    fn name(&self) -> &'static str {
        "recording"
    }

    async fn start(
        &self,
        spec: AgentSpec,
    ) -> Result<
        (
            Box<dyn Agent>,
            tokio::sync::mpsc::UnboundedReceiver<AgentEvent>,
        ),
        AgentError,
    > {
        let process_owner = spec.process_owner.clone();
        let process_lifecycle = spec.process_lifecycle.clone();
        self.specs.lock().unwrap().push(spec);
        let (events_tx, events_rx) = tokio::sync::mpsc::unbounded_channel();
        Ok((
            Box::new(RecordingAgent {
                events: events_tx,
                sent: self.sent.clone(),
                finish: self.finish,
                aborts: self.aborts.clone(),
                settlements: self.settlements.clone(),
                stops: self.stops.clone(),
                next_call: self.next_call.clone(),
                process_owner,
                process_lifecycle,
            }),
            events_rx,
        ))
    }
}

#[async_trait::async_trait]
impl Agent for RecordingAgent {
    async fn send(&self, text: &str) -> Result<(), AgentError> {
        self.sent.lock().unwrap().push(text.to_string());
        let _ = self.events.send(AgentEvent::UserMessage {
            text: text.to_string(),
        });
        let call_id = format!("call-{}", self.next_call.fetch_add(1, Ordering::SeqCst) + 1);
        if matches!(
            self.finish,
            RecordingFinish::WaitForAbort
                | RecordingFinish::ShellHold
                | RecordingFinish::ShellComplete
        ) {
            let _ = self.events.send(AgentEvent::RunStarted);
        }
        if matches!(
            self.finish,
            RecordingFinish::ShellHold | RecordingFinish::ShellComplete
        ) {
            let command = format!("echo {}", "x".repeat(5_000));
            let _ = self.events.send(AgentEvent::ToolStarted {
                call_id: call_id.clone(),
                name: "bash".into(),
                args: serde_json::json!({"command": command}),
            });
        }
        if matches!(self.finish, RecordingFinish::TrackingFailure) {
            let _ = self.events.send(AgentEvent::ProcessTrackingFailed {
                text: "could not attach process tracking".into(),
            });
        }
        if matches!(
            self.finish,
            RecordingFinish::CompleteOnSend | RecordingFinish::TaskOnSend
        ) {
            let _ = self.events.send(AgentEvent::AssistantMessage {
                text: if matches!(self.finish, RecordingFinish::TaskOnSend) {
                    "```aic-task\ngroup: g\ntitle: task\ndetails: do it\n```".into()
                } else {
                    "recorded reply".into()
                },
            });
            self.settlements.fetch_add(1, Ordering::SeqCst);
            let _ = self.events.send(AgentEvent::RunSettled { aborted: false });
        }
        if matches!(self.finish, RecordingFinish::ShellComplete) {
            let large = (0..900)
                .map(|index| format!("line-{index:04}"))
                .collect::<Vec<_>>()
                .join("\n");
            let discarded = format!("discarded:{large}");
            let _ = self.events.send(AgentEvent::ToolOutput {
                call_id: call_id.clone(),
                text: discarded,
            });
            let _ = self.events.send(AgentEvent::ToolOutput {
                call_id: call_id.clone(),
                text: large.clone(),
            });
            let _ = self.events.send(AgentEvent::ToolFinished {
                call_id,
                is_error: false,
                text: large,
                duration_ms: Some(25),
            });
            self.settlements.fetch_add(1, Ordering::SeqCst);
            let _ = self.events.send(AgentEvent::RunSettled { aborted: false });
        }
        if matches!(self.finish, RecordingFinish::TrackingFailure) {
            let _ = self.events.send(AgentEvent::RunSettled { aborted: false });
        }
        Ok(())
    }

    async fn abort(&self) -> Result<(), AgentError> {
        self.aborts.fetch_add(1, Ordering::SeqCst);
        self.settlements.fetch_add(1, Ordering::SeqCst);
        let _ = self.events.send(AgentEvent::RunSettled { aborted: true });
        Ok(())
    }

    async fn models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        Ok(Vec::new())
    }

    async fn set_model(&self, _provider: &str, _id: &str) -> Result<(), AgentError> {
        Ok(())
    }

    async fn set_thinking(&self, _level: &str) -> Result<(), AgentError> {
        Ok(())
    }

    async fn stop(self: Box<Self>, _grace: Duration) -> Option<i32> {
        self.stops.fetch_add(1, Ordering::SeqCst);
        if let (Some(owner), Some(lifecycle)) = (self.process_owner, self.process_lifecycle) {
            let engine = EngineProcess {
                identity: AgentProcessIdentity {
                    pid: 1,
                    started_ms: 1,
                },
                owner,
                tracking: true,
            };
            let _ = lifecycle.force_stop_tree(&engine).await;
            lifecycle.engine_ended(&engine);
        }
        Some(0)
    }
}

fn recording_engine(
    finish: RecordingFinish,
) -> (
    Arc<RecordingEngine>,
    Arc<AtomicUsize>,
    Arc<AtomicUsize>,
    Arc<AtomicUsize>,
) {
    let aborts = Arc::new(AtomicUsize::new(0));
    let settlements = Arc::new(AtomicUsize::new(0));
    let stops = Arc::new(AtomicUsize::new(0));
    (
        Arc::new(RecordingEngine {
            specs: std::sync::Mutex::new(Vec::new()),
            sent: Arc::new(std::sync::Mutex::new(Vec::new())),
            finish,
            aborts: aborts.clone(),
            settlements: settlements.clone(),
            stops: stops.clone(),
            next_call: Arc::new(AtomicUsize::new(0)),
        }),
        aborts,
        settlements,
        stops,
    )
}

#[derive(Debug)]
struct RecordingResolver {
    calls: std::sync::Mutex<Vec<(PathBuf, bool, Option<Vec<String>>)>>,
}

#[derive(Debug, Default)]
struct RecordingProcesses {
    rows: std::sync::Mutex<Vec<ProcessSnapshot>>,
    commands_started: std::sync::Mutex<Vec<(AgentProcessOwner, String, u64)>>,
    commands_finished: std::sync::Mutex<Vec<(AgentProcessOwner, String, u64)>>,
    stopped: std::sync::Mutex<Vec<String>>,
    tracking_error: Option<String>,
    force_stops: AtomicUsize,
}

#[derive(Debug)]
struct BlockingProcesses {
    block: AtomicBool,
    entered: Mutex<bool>,
    release: Condvar,
    rows: Mutex<Vec<ProcessSnapshot>>,
}

impl BlockingProcesses {
    fn new() -> Self {
        Self {
            block: AtomicBool::new(false),
            entered: Mutex::new(false),
            release: Condvar::new(),
            rows: Mutex::new(Vec::new()),
        }
    }

    fn release(&self) {
        self.block.store(false, Ordering::SeqCst);
        *self.entered.lock().unwrap() = true;
        self.release.notify_all();
    }
}

impl Default for BlockingProcesses {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl ProcessRegistry for BlockingProcesses {
    fn command_started(&self, _owner: &AgentProcessOwner, _command_id: &str, _at_ms: u64) {}
    fn command_finished(&self, _owner: &AgentProcessOwner, _command_id: &str, _at_ms: u64) {}
    fn snapshot(&self) -> Result<Vec<ProcessSnapshot>, ProcessError> {
        if !self.block.load(Ordering::SeqCst) {
            return Ok(self.rows.lock().unwrap().clone());
        }
        let mut entered = self.entered.lock().unwrap();
        while !*entered {
            entered = self.release.wait(entered).unwrap();
        }
        Ok(self.rows.lock().unwrap().clone())
    }
    async fn stop_background(&self, _id: &str) -> Result<(), ProcessError> {
        Err(ProcessError::Untracked)
    }
}

#[derive(Clone, Copy)]
enum ClosingMode {
    Exited,
    ClosedStream,
}

#[derive(Clone)]
struct ClosingEngine(ClosingMode);

#[async_trait::async_trait]
impl Engine for ClosingEngine {
    fn name(&self) -> &'static str {
        "closing"
    }
    async fn start(
        &self,
        _spec: AgentSpec,
    ) -> Result<
        (
            Box<dyn Agent>,
            tokio::sync::mpsc::UnboundedReceiver<AgentEvent>,
        ),
        AgentError,
    > {
        let (events_tx, events_rx) = tokio::sync::mpsc::unbounded_channel();
        Ok((
            Box::new(ClosingAgent {
                mode: self.0,
                events: Mutex::new(Some(events_tx)),
            }),
            events_rx,
        ))
    }
}

struct ClosingAgent {
    mode: ClosingMode,
    events: Mutex<Option<tokio::sync::mpsc::UnboundedSender<AgentEvent>>>,
}

#[async_trait::async_trait]
impl Agent for ClosingAgent {
    async fn send(&self, _text: &str) -> Result<(), AgentError> {
        let sender = self.events.lock().unwrap().take().expect("one closing run");
        let _ = sender.send(AgentEvent::RunStarted);
        let _ = sender.send(AgentEvent::ToolStarted {
            call_id: "closing-call".into(),
            name: "bash".into(),
            args: serde_json::json!({"command": "wait-for-network"}),
        });
        let _ = sender.send(AgentEvent::ToolOutput {
            call_id: "closing-call".into(),
            text: "still running".into(),
        });
        if matches!(self.mode, ClosingMode::Exited) {
            let _ = sender.send(AgentEvent::Exited {
                code: None,
                detail: "remote connection dropped".into(),
            });
        }
        Ok(())
    }
    async fn abort(&self) -> Result<(), AgentError> {
        Ok(())
    }
    async fn models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        Ok(Vec::new())
    }
    async fn set_model(&self, _provider: &str, _id: &str) -> Result<(), AgentError> {
        Ok(())
    }
    async fn set_thinking(&self, _level: &str) -> Result<(), AgentError> {
        Ok(())
    }
    async fn stop(self: Box<Self>, _grace: Duration) -> Option<i32> {
        Some(0)
    }
}

#[async_trait::async_trait]
impl AgentProcessLifecycle for RecordingProcesses {
    fn prepare(&self, _command: &mut tokio::process::Command) -> PreparedProcess {
        PreparedProcess(Box::new(()))
    }

    fn attach(
        &self,
        child: &tokio::process::Child,
        _prepared: PreparedProcess,
        owner: AgentProcessOwner,
    ) -> ProcessAttachment {
        let tracking = self.tracking_error.is_none();
        ProcessAttachment {
            engine: EngineProcess {
                identity: AgentProcessIdentity {
                    pid: child.id().unwrap_or(1),
                    started_ms: 1,
                },
                owner,
                tracking,
            },
            tracking_error: self.tracking_error.clone(),
        }
    }

    fn engine_ended(&self, engine: &EngineProcess) {
        self.rows
            .lock()
            .unwrap()
            .retain(|row| row.owner != engine.owner);
    }

    async fn force_stop_tree(&self, _engine: &EngineProcess) -> Result<(), String> {
        self.force_stops.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

#[async_trait::async_trait]
impl ProcessRegistry for RecordingProcesses {
    fn command_started(&self, owner: &AgentProcessOwner, command_id: &str, at_ms: u64) {
        self.commands_started
            .lock()
            .unwrap()
            .push((owner.clone(), command_id.to_string(), at_ms));
    }

    fn command_finished(&self, owner: &AgentProcessOwner, command_id: &str, at_ms: u64) {
        self.commands_finished
            .lock()
            .unwrap()
            .push((owner.clone(), command_id.to_string(), at_ms));
    }

    fn snapshot(&self) -> Result<Vec<ProcessSnapshot>, ProcessError> {
        Ok(self.rows.lock().unwrap().clone())
    }

    async fn stop_background(&self, id: &str) -> Result<(), ProcessError> {
        let mut rows = self.rows.lock().unwrap();
        let count = rows.len();
        rows.retain(|row| row.id != id);
        if rows.len() == count {
            return Err(ProcessError::Untracked);
        }
        self.stopped.lock().unwrap().push(id.to_string());
        Ok(())
    }
}

impl EngineLaunchResolver for RecordingResolver {
    fn resolve_launch(
        &self,
        root: &Path,
        is_local: bool,
        configured_command: Option<&[String]>,
    ) -> Result<EngineLaunch, AgentError> {
        self.calls.lock().unwrap().push((
            root.to_path_buf(),
            is_local,
            configured_command.map(<[String]>::to_vec),
        ));
        if let Some(command) = configured_command {
            return Ok(EngineLaunch {
                command: command.to_vec(),
                env: Vec::new(),
            });
        }
        if is_local && root.join("engine").join("runtime").is_dir() {
            return Ok(EngineLaunch {
                command: vec![
                    "node".to_string(),
                    root.join("engine")
                        .join("runtime")
                        .join("portable-entry.js")
                        .to_string_lossy()
                        .into_owned(),
                ],
                env: vec![(
                    "PI_CODING_AGENT_DIR".to_string(),
                    root.join("engine")
                        .join("agent")
                        .to_string_lossy()
                        .into_owned(),
                )],
            });
        }
        Ok(EngineLaunch {
            command: vec!["pi".to_string()],
            env: Vec::new(),
        })
    }
}

#[tokio::test]
async fn a_local_card_uses_the_ready_portable_launcher_without_a_human_command() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::CompleteOnSend);
    let engine: Arc<RecordingEngine> = engine;
    let resolver = Arc::new(RecordingResolver {
        calls: std::sync::Mutex::new(Vec::new()),
    });
    let seen_resolver = resolver.clone();
    let runtime_engine = engine.clone();
    let env = env_with(move |options| {
        options
            .engine_commands
            .remove("pi")
            .expect("the default test command is present");
        options.engines.insert("pi".to_string(), runtime_engine);
        options.engine_launch_resolver = Some(seen_resolver);
    });
    std::fs::create_dir_all(env.store.root().join("engine").join("runtime")).unwrap();
    env.project("echo");

    env.rt.start_card("p", "main").await.expect("card starts");
    let specs = engine.specs.lock().unwrap();
    assert_eq!(specs.len(), 1);
    assert_eq!(
        specs[0].engine_command,
        [
            "node".to_string(),
            env.store
                .root()
                .join("engine")
                .join("runtime")
                .join("portable-entry.js")
                .to_string_lossy()
                .into_owned(),
        ]
    );
    assert_eq!(
        specs[0].env,
        [(
            "PI_CODING_AGENT_DIR".to_string(),
            env.store
                .root()
                .join("engine")
                .join("agent")
                .to_string_lossy()
                .into_owned(),
        )]
    );
    assert_eq!(
        resolver.calls.lock().unwrap().as_slice(),
        [(env.store.root().to_path_buf(), true, None,)]
    );
    drop(specs);
    env.rt.stop_card("p", "main").await.unwrap();
}

#[tokio::test]
async fn a_human_engine_command_still_wins_over_a_ready_portable_copy() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::CompleteOnSend);
    let captured = engine.clone();
    let resolver = Arc::new(RecordingResolver {
        calls: std::sync::Mutex::new(Vec::new()),
    });
    let captured_resolver = resolver.clone();
    let env = env_with(move |options| {
        options.engines.insert("pi".to_string(), engine);
        options.engine_launch_resolver = Some(captured_resolver);
    });
    std::fs::create_dir_all(env.store.root().join("engine").join("runtime")).unwrap();
    env.project("echo");

    env.rt.start_card("p", "main").await.expect("card starts");
    let specs = captured.specs.lock().unwrap();
    assert_eq!(specs[0].engine_command, [fake_pi()]);
    assert!(specs[0].env.is_empty());
    assert_eq!(
        resolver.calls.lock().unwrap()[0],
        (env.store.root().to_path_buf(), true, Some(vec![fake_pi()]),)
    );
    drop(specs);
    env.rt.stop_card("p", "main").await.unwrap();
}

#[tokio::test]
async fn user_chat_starts_with_an_empty_tool_list_not_default_tools() {
    let (engine, _, settlements, stops) = recording_engine(RecordingFinish::CompleteOnSend);
    let selected = engine.clone();
    let env = env_with(move |options| {
        options
            .engines
            .insert("pi".into(), selected as Arc<dyn Engine>);
    });
    env.project("echo");

    let result = env
        .rt
        .ask_once(
            "p",
            "chat-one",
            None,
            Some("high".into()),
            "read only",
            "hello",
        )
        .await
        .unwrap();
    assert_eq!(result.reply, "recorded reply");
    assert!(!result.aborted);
    assert_eq!(engine.specs.lock().unwrap().len(), 1);
    assert_eq!(
        engine.specs.lock().unwrap()[0].tools,
        Some(Vec::<String>::new())
    );
    let prompt_file = engine.specs.lock().unwrap()[0]
        .system_prompt_file
        .clone()
        .expect("User Chat gets an appended prompt file");
    assert_eq!(std::fs::read_to_string(prompt_file).unwrap(), "read only");
    assert_eq!(settlements.load(Ordering::SeqCst), 1);
    assert_eq!(stops.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn stopping_user_chat_settles_once_and_reports_a_stopped_result() {
    let (engine, aborts, settlements, stops) = recording_engine(RecordingFinish::WaitForAbort);
    let selected = engine.clone();
    let env = env_with(move |options| {
        options
            .engines
            .insert("pi".into(), selected as Arc<dyn Engine>);
    });
    env.project("echo");
    let runtime = env.rt.clone();
    let turn = tokio::spawn(async move {
        runtime
            .ask_once("p", "chat-stop", None, None, "read only", "wait")
            .await
    });

    let deadline = Instant::now() + Duration::from_secs(2);
    while !env.rt.abort_project_chat("p", "chat-stop") {
        assert!(Instant::now() < deadline, "chat turn never became active");
        tokio::task::yield_now().await;
    }
    let result = turn.await.unwrap().unwrap();

    assert!(result.aborted, "the HTTP layer maps this to stopped");
    assert_eq!(aborts.load(Ordering::SeqCst), 1);
    assert_eq!(settlements.load(Ordering::SeqCst), 1);
    assert_eq!(stops.load(Ordering::SeqCst), 1);
    assert!(!env.rt.abort_project_chat("p", "chat-stop"));
}

/*
Project-delete contract fixed by this test:

pub fn abort_project_chats(&self, project: &str) -> usize;

Signals every active User Chat turn of one project to abort and returns how many
turns were active. Used by the project-delete route before the project folder is
removed. A second call with no active turns returns 0.
*/
#[tokio::test]
async fn aborting_every_chat_of_a_project_settles_their_turns() {
    let (engine, aborts, settlements, stops) = recording_engine(RecordingFinish::WaitForAbort);
    let selected = engine.clone();
    let env = env_with(move |options| {
        options
            .engines
            .insert("pi".into(), selected as Arc<dyn Engine>);
    });
    env.project("echo");
    let first = tokio::spawn({
        let runtime = env.rt.clone();
        async move {
            runtime
                .ask_once("p", "chat-a", None, None, "read only", "wait")
                .await
        }
    });
    let second = tokio::spawn({
        let runtime = env.rt.clone();
        async move {
            runtime
                .ask_once("p", "chat-b", None, None, "read only", "wait")
                .await
        }
    });

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut aborted = 0;
    while aborted < 2 {
        aborted = env.rt.abort_project_chats("p");
        assert!(Instant::now() < deadline, "chat turns never became active");
        tokio::task::yield_now().await;
    }
    assert!(first.await.unwrap().unwrap().aborted);
    assert!(second.await.unwrap().unwrap().aborted);
    assert_eq!(aborts.load(Ordering::SeqCst), 2);
    assert_eq!(settlements.load(Ordering::SeqCst), 2);
    assert_eq!(stops.load(Ordering::SeqCst), 2);
    assert_eq!(env.rt.abort_project_chats("p"), 0);
}

const TWO_TASKS: &str = "Splitting the work.\n\n```aic-assign\nto: worker-a\ntask: task one\n```\n\n```aic-assign\nto: Worker B\ntask: task two\n```\n";

fn three_task_blocks() -> String {
    (1..=3)
        .map(|index| {
            format!("```aic-task\ngroup: g\ntitle: task {index}\ndetails: do task {index}\n```")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn a_message_starts_a_stopped_card_and_the_run_is_logged() {
    let env = env();
    env.project("echo");
    assert_eq!(env.state("main"), CardState::Stopped);
    assert!(!env.rt.any_running("p"));
    let mut live = env.rt.subscribe();

    env.rt.send("p", "main", "hello there").await.unwrap();
    env.runs("main", 1).await;

    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(status.state, CardState::Idle);
    assert_eq!(status.action, None);
    assert_eq!(status.last_reply.as_deref(), Some("hello there"));
    assert_eq!((status.input_tokens, status.output_tokens), (100, 5));
    assert!(status.running_tools.is_empty());
    assert_eq!(status.detail, None);
    assert!(env.rt.any_running("p"));

    let stored = env.store.read_events("p", "main", 0).unwrap();
    let seqs: Vec<u64> = stored.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, (1..=stored.len() as u64).collect::<Vec<_>>());
    assert_eq!(status.last_seq, stored.len() as u64);

    let kinds = types(&env.log("main"));
    assert!(in_order(
        &kinds,
        &[
            "run_started",
            "user_message",
            "text_delta",
            "assistant_message",
            "usage",
            "run_settled"
        ]
    ));
    let states: Vec<String> = env
        .of_type("main", "state")
        .iter()
        .map(|e| e["state"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(states, ["idle", "running", "idle"]);

    let mut seen = Vec::new();
    while let Ok(envelope) = live.try_recv() {
        seen.push(envelope);
    }
    assert_eq!(
        seen.len(),
        stored.len(),
        "every logged event is also sent live"
    );
    for (envelope, event) in seen.iter().zip(&stored) {
        assert_eq!(
            (envelope.project.as_str(), envelope.card.as_str()),
            ("p", "main")
        );
        assert_eq!((envelope.seq, &envelope.event), (event.seq, &event.event));
    }
}

#[tokio::test]
async fn unknown_projects_and_cards_are_not_found() {
    let env = env();
    env.project("echo");
    assert!(matches!(
        env.rt.status("p", "nobody"),
        Err(RuntimeError::NotFound(_))
    ));
    assert!(matches!(
        env.rt.status("nope", "main"),
        Err(RuntimeError::NotFound(_))
    ));
    assert!(matches!(
        env.rt.send("p", "nobody", "x").await,
        Err(RuntimeError::NotFound(_))
    ));
    assert!(matches!(
        env.rt.start_card("nope", "main").await,
        Err(RuntimeError::NotFound(_))
    ));
    assert!(env.rt.assignments("nope").is_empty());
}

#[tokio::test]
async fn a_tool_call_is_logged_and_cleared() {
    let env = env();
    env.project("tool");
    env.rt.send("p", "main", "go").await.unwrap();
    env.runs("main", 1).await;

    let kinds = types(&env.log("main"));
    assert!(in_order(
        &kinds,
        &[
            "tool_started",
            "tool_output",
            "tool_finished",
            "assistant_message"
        ]
    ));
    let status = env.rt.status("p", "main").unwrap();
    assert!(status.running_tools.is_empty());
    assert_eq!(status.last_reply.as_deref(), Some("Done."));
}

#[tokio::test]
async fn abort_ends_the_run_and_keeps_the_agent() {
    let env = env();
    env.project("slow");
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the card to be replying", |e| {
        let s = e.rt.status("p", "main").unwrap();
        s.state == CardState::Running && s.action.as_deref() == Some("replying")
    })
    .await;

    env.rt.abort("p", "main").await.unwrap();
    env.runs("main", 1).await;
    assert_eq!(env.of_type("main", "run_settled")[0]["aborted"], true);
    assert!(env.rt.any_running("p"), "the agent process is still there");
}

#[tokio::test]
async fn stop_ends_the_agent_and_a_later_message_carries_on() {
    let env = env();
    env.project("echo");
    env.rt.send("p", "main", "one").await.unwrap();
    env.runs("main", 1).await;

    env.rt.stop_card("p", "main").await.unwrap();
    let stopped = env.rt.status("p", "main").unwrap();
    assert_eq!(
        (stopped.state, stopped.detail.clone()),
        (CardState::Stopped, None)
    );
    assert!(!env.rt.any_running("p"));
    let kinds = types(&env.log("main"));
    assert_eq!(&kinds[kinds.len() - 2..], ["exited", "state"]);
    env.rt.stop_card("p", "main").await.unwrap();

    env.rt.send("p", "main", "two").await.unwrap();
    env.runs("main", 2).await;
    let status = env.rt.status("p", "main").unwrap();
    assert!(status.last_seq > stopped.last_seq);
    assert_eq!(status.last_reply.as_deref(), Some("two"));
    assert_eq!(status.input_tokens, 200, "usage adds up across restarts");
}

#[tokio::test]
async fn a_crash_marks_the_card_failed_with_the_reason() {
    let env = env();
    env.project("crash");
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the card to fail", |e| e.state("main") == CardState::Failed)
        .await;
    let status = env.rt.status("p", "main").unwrap();
    assert!(status
        .detail
        .unwrap_or_default()
        .contains("simulated crash"));
    assert_eq!(status.action, None);
    assert!(!env.rt.any_running("p"));
}

#[tokio::test]
async fn the_running_limit_is_enforced() {
    let env = env();
    let mut project = env.project("echo");
    project = env.store.load_project(&project.id).unwrap();
    project.limits = Limits {
        max_cards: 8,
        max_running: 1,
    };
    env.store.save_project(&project).unwrap();
    env.store
        .add_card(
            "p",
            NewCard {
                name: "second".into(),
                created_by: "human".into(),
                ..NewCard::default()
            },
        )
        .unwrap();
    env.set_scenario("second", "echo");

    env.rt.start_card("p", "main").await.unwrap();
    env.rt.start_card("p", "main").await.unwrap();
    assert!(matches!(
        env.rt.start_card("p", "second").await,
        Err(RuntimeError::Limit(_))
    ));
    assert!(matches!(
        env.rt.send("p", "second", "x").await,
        Err(RuntimeError::Limit(_))
    ));

    env.rt.stop_card("p", "main").await.unwrap();
    env.rt.start_card("p", "second").await.unwrap();
    assert_eq!(env.state("second"), CardState::Idle);
}

fn use_recording_engine(
    options: &mut RuntimeOptions,
    engine: Arc<RecordingEngine>,
    processes: Arc<RecordingProcesses>,
) {
    options.engines.insert("recording".into(), engine);
    options.process_lifecycle = Some(processes.clone());
    options.process_registry = Some(processes);
}

fn set_main_engine(env: &Env, engine: &str) {
    let mut card = env.card("main");
    card.engine = engine.to_string();
    env.store.update_card("p", card).unwrap();
}

#[tokio::test]
async fn a_local_ai_card_receives_process_owner_and_lifecycle() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::CompleteOnSend);
    let processes = Arc::new(RecordingProcesses::default());
    let env = env_with(|options| {
        use_recording_engine(options, engine.clone(), processes);
    });
    env.project("echo");
    set_main_engine(&env, "recording");

    env.rt.send("p", "main", "hello").await.unwrap();
    let spec = &engine.specs.lock().unwrap()[0];
    let owner = spec.process_owner.clone().expect("local process owner");
    assert_eq!(owner.project_id, "p");
    assert_eq!(owner.card_id, "main");
    assert!(spec.process_lifecycle.is_some());
    env.runs("main", 1).await;
}

#[tokio::test]
async fn shell_windows_and_bounded_recent_commands_are_machine_wide() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::ShellHold);
    let processes = Arc::new(RecordingProcesses::default());
    let env = env_with(|options| {
        use_recording_engine(options, engine, processes.clone());
    });
    env.project("echo");
    set_main_engine(&env, "recording");

    env.rt.send("p", "main", "start shell").await.unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        if env.rt.running_snapshot(false).await.unwrap().shells.len() == 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for live shell"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let live = env.rt.running_snapshot(false).await.unwrap();
    assert_eq!(live.shells[0].source, aic_server::RunningSource::Ai);
    assert_eq!(live.shells[0].project_id, "p");
    assert_eq!(
        live.shells[0].command.as_bytes().len(),
        4_096,
        "command is byte-bounded"
    );
    assert_eq!(processes.commands_started.lock().unwrap().len(), 1);

    env.rt.abort("p", "main").await.unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        if env.rt.running_snapshot(false).await.unwrap().recent.len() == 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for recent shell"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let stopped = env.rt.running_snapshot(false).await.unwrap();
    assert_eq!(stopped.shells.len(), 0);
    assert_eq!(stopped.recent[0].result, aic_server::RunningResult::Stopped);
    assert_eq!(processes.commands_finished.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn recent_output_is_bounded_and_capped_at_one_hundred() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::ShellComplete);
    let processes = Arc::new(RecordingProcesses::default());
    let env = env_with(|options| {
        use_recording_engine(options, engine, processes.clone());
    });
    env.project("echo");
    set_main_engine(&env, "recording");

    for number in 1..=105 {
        env.rt
            .send("p", "main", &format!("run {number}"))
            .await
            .unwrap();
        env.runs("main", number).await;
    }
    let snapshot = env.rt.running_snapshot(false).await.unwrap();
    assert_eq!(snapshot.recent.len(), 100);
    let tail = snapshot.recent[0].output_tail.as_bytes();
    assert!(tail.len() <= 8 * 1024);
    assert!(snapshot.recent[0].output_tail.lines().count() <= 20);
    assert!(
        !snapshot.recent[0].output_tail.contains("discarded:"),
        "the second tool_output replaces the first"
    );
}

#[tokio::test]
async fn shell_and_recent_ids_include_source_project_card_and_call_id() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::ShellHold);
    let env = env_with(|options| {
        options.engines.insert("recording".into(), engine);
    });
    env.project("echo");
    let other = env
        .store
        .add_card(
            "p",
            NewCard {
                name: "Other".into(),
                model: Some("scenario:echo".into()),
                created_by: "human".into(),
                ..NewCard::default()
            },
        )
        .unwrap();
    set_main_engine(&env, "recording");
    let mut other = env
        .store
        .load_project("p")
        .unwrap()
        .cards
        .into_iter()
        .find(|card| card.id == other.id)
        .expect("other card");
    other.engine = "recording".into();
    env.store.update_card("p", other).unwrap();

    env.rt.send("p", "main", "one").await.unwrap();
    env.rt.send("p", "main", "two").await.unwrap();
    env.rt.send("p", "other", "three").await.unwrap();
    let deadline = Instant::now() + WAIT;
    let live = loop {
        let snapshot = env.rt.running_snapshot(false).await.unwrap();
        if snapshot.shells.len() == 3 {
            break snapshot;
        }
        assert!(Instant::now() < deadline, "three distinct shells");
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let ids = live
        .shells
        .iter()
        .map(|row| row.id.as_str())
        .collect::<Vec<_>>();
    assert!(ids.contains(&"ai:p:main:call-1"));
    assert!(ids.contains(&"ai:p:main:call-2"));
    assert!(ids.contains(&"ai:p:other:call-3"));

    env.rt.abort("p", "main").await.unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        let snapshot = env.rt.running_snapshot(false).await.unwrap();
        if snapshot
            .recent
            .iter()
            .any(|row| row.id == "ai:p:main:call-1")
            && snapshot
                .recent
                .iter()
                .any(|row| row.id == "ai:p:main:call-2")
        {
            break;
        }
        assert!(Instant::now() < deadline, "distinct recent IDs");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn output_tail_cuts_only_at_utf8_boundaries_and_stays_bounded() {
    struct UnicodeEngine;
    #[async_trait::async_trait]
    impl Engine for UnicodeEngine {
        fn name(&self) -> &'static str {
            "unicode"
        }
        async fn start(
            &self,
            _spec: AgentSpec,
        ) -> Result<
            (
                Box<dyn Agent>,
                tokio::sync::mpsc::UnboundedReceiver<AgentEvent>,
            ),
            AgentError,
        > {
            #[derive(Clone)]
            struct UnicodeAgent(tokio::sync::mpsc::UnboundedSender<AgentEvent>);
            #[async_trait::async_trait]
            impl Agent for UnicodeAgent {
                async fn send(&self, _text: &str) -> Result<(), AgentError> {
                    let _ = self.0.send(AgentEvent::RunStarted);
                    let _ = self.0.send(AgentEvent::ToolStarted {
                        call_id: "unicode".into(),
                        name: "bash".into(),
                        args: serde_json::json!({"command":"printf unicode"}),
                    });
                    let _ = self.0.send(AgentEvent::ToolFinished {
                        call_id: "unicode".into(),
                        is_error: false,
                        text: "x".repeat(8_191) + "😀TAIL",
                        duration_ms: Some(1),
                    });
                    let _ = self.0.send(AgentEvent::RunSettled { aborted: false });
                    Ok(())
                }
                async fn abort(&self) -> Result<(), AgentError> {
                    Ok(())
                }
                async fn models(&self) -> Result<Vec<ModelInfo>, AgentError> {
                    Ok(Vec::new())
                }
                async fn set_model(&self, _provider: &str, _id: &str) -> Result<(), AgentError> {
                    Ok(())
                }
                async fn set_thinking(&self, _level: &str) -> Result<(), AgentError> {
                    Ok(())
                }
                async fn stop(self: Box<Self>, _grace: Duration) -> Option<i32> {
                    Some(0)
                }
            }
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            Ok((Box::new(UnicodeAgent(tx)), rx))
        }
    }

    let env = env_with(|options| {
        options
            .engines
            .insert("unicode".into(), Arc::new(UnicodeEngine));
    });
    env.project("echo");
    set_main_engine(&env, "unicode");
    env.rt.send("p", "main", "unicode").await.unwrap();
    env.runs("main", 1).await;
    let snapshot = env.rt.running_snapshot(false).await.unwrap();
    let output = &snapshot.recent[0].output_tail;
    assert!(output.as_bytes().len() <= 8 * 1024);
    assert_eq!(output.matches('😀').count(), 1);
    assert!(output.ends_with("😀TAIL"));
}

#[tokio::test]
async fn tracking_failure_is_visible_but_does_not_stop_the_ai_card() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::TrackingFailure);
    let processes = Arc::new(RecordingProcesses {
        tracking_error: Some("stand-in attach failed".into()),
        ..RecordingProcesses::default()
    });
    let env = env_with(|options| {
        use_recording_engine(options, engine, processes.clone());
    });
    env.project("echo");
    set_main_engine(&env, "recording");
    processes.rows.lock().unwrap().push(ProcessSnapshot {
        kind: ProcessKind::Engine,
        id: "untracked-engine".into(),
        name: "test-engine".into(),
        owner: AgentProcessOwner {
            project_id: "p".into(),
            card_id: "main".into(),
        },
        members: vec![AgentProcessIdentity {
            pid: 1,
            started_ms: 1,
        }],
        tracking: false,
    });

    env.rt.send("p", "main", "go").await.unwrap();
    env.runs("main", 1).await;
    let notices = env.texts("main", "notice");
    assert!(notices.iter().any(|text| text.contains("process tracking")));
    let snapshot = env.rt.running_snapshot(false).await.unwrap();
    let row = snapshot
        .engines
        .iter()
        .find(|engine| engine.card_id == "main")
        .expect("untracked engine remains visible");
    assert!(!row.tracking);
    assert!(snapshot.background.is_empty());
    env.rt.stop_card("p", "main").await.unwrap();
    assert!(env
        .rt
        .running_snapshot(false)
        .await
        .unwrap()
        .engines
        .iter()
        .all(|engine| engine.card_id != "main"));
}

#[tokio::test]
async fn user_chat_has_a_synthetic_running_owner_and_force_stops_its_tree() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::WaitForAbort);
    let processes = Arc::new(RecordingProcesses {
        rows: Mutex::new(Vec::new()),
        force_stops: AtomicUsize::new(0),
        ..RecordingProcesses::default()
    });
    let env = env_with(|options| {
        use_recording_engine(options, engine.clone(), processes.clone());
        options.stop_grace = Duration::from_millis(5);
    });
    env.project("echo");
    set_main_engine(&env, "recording");

    let process_rows = processes.clone();
    let task = {
        let runtime = env.rt.clone();
        tokio::spawn(async move {
            runtime
                .ask_once("p", "chat-7", None, None, "read only", "hello")
                .await
        })
    };
    env.until("User Chat spec to start", |_| {
        !engine.specs.lock().unwrap().is_empty()
    })
    .await;
    assert!(env.rt.abort_project_chat("p", "chat-7"));
    let owner = engine.specs.lock().unwrap()[0]
        .process_owner
        .clone()
        .expect("User Chat process owner");
    assert_eq!(owner.card_id, "chat:chat-7");
    let snapshot = {
        process_rows.rows.lock().unwrap().push(ProcessSnapshot {
            kind: ProcessKind::Engine,
            id: "chat-engine".into(),
            name: "test-engine".into(),
            owner: owner.clone(),
            members: vec![AgentProcessIdentity {
                pid: 77,
                started_ms: 7,
            }],
            tracking: true,
        });
        env.rt.running_snapshot(false).await.unwrap()
    };
    let row = snapshot
        .engines
        .iter()
        .find(|row| row.card_id == "chat:chat-7")
        .expect("User Chat engine row");
    assert_eq!(row.card_name, "User Chat");
    assert_eq!(row.state, "running");

    let result = task.await.unwrap().unwrap();
    assert!(result.aborted);
    assert_eq!(processes.force_stops.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn timed_out_user_chat_force_stops_its_tree() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::WaitForAbort);
    let processes = Arc::new(RecordingProcesses::default());
    let env = env_with(|options| {
        use_recording_engine(options, engine, processes.clone());
        options.ask_once_timeout = Duration::from_millis(50);
        options.stop_grace = Duration::from_millis(5);
    });
    env.project("echo");
    set_main_engine(&env, "recording");

    let result = env
        .rt
        .ask_once("p", "chat-timeout", None, None, "read only", "never settle")
        .await;
    assert!(matches!(result, Err(RuntimeError::Timeout(_))));
    assert_eq!(processes.force_stops.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn remote_drop_and_plain_stream_close_each_finish_the_shell_once() {
    for mode in [ClosingMode::Exited, ClosingMode::ClosedStream] {
        let env = env_with(move |options| {
            options
                .engines
                .insert("closing".into(), Arc::new(ClosingEngine(mode)));
        });
        env.project("echo");
        set_main_engine(&env, "closing");
        env.rt.send("p", "main", "close").await.unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            let snapshot = env.rt.running_snapshot(false).await.unwrap();
            if snapshot.recent.len() == 1 {
                assert!(snapshot.shells.is_empty());
                assert_eq!(snapshot.recent[0].result, aic_server::RunningResult::Error);
                break;
            }
            assert!(
                Instant::now() < deadline,
                "shell never finished exactly once"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tokio::task::yield_now().await;
        assert_eq!(
            env.rt.running_snapshot(false).await.unwrap().recent.len(),
            1
        );
    }
}

#[tokio::test]
async fn blocked_process_snapshot_does_not_delay_card_events() {
    let (complete, _, _, _) = recording_engine(RecordingFinish::ShellComplete);
    let (hold, _, _, _) = recording_engine(RecordingFinish::ShellHold);
    let processes = Arc::new(BlockingProcesses::default());
    let env = env_with(|options| {
        options.engines.insert("complete".into(), complete);
        options.engines.insert("hold".into(), hold);
        options.process_registry = Some(processes.clone());
    });
    env.project("echo");
    set_main_engine(&env, "complete");
    for number in 1..=100 {
        env.rt
            .send("p", "main", &format!("prefill-{number}"))
            .await
            .unwrap();
        env.runs("main", number).await;
    }
    assert_eq!(
        env.rt.running_snapshot(false).await.unwrap().recent.len(),
        100
    );
    *processes.entered.lock().unwrap() = false;
    processes.block.store(true, Ordering::SeqCst);
    set_main_engine(&env, "hold");
    env.rt.stop_card("p", "main").await.unwrap();

    let snapshot_task = {
        let runtime = env.rt.clone();
        tokio::spawn(async move { runtime.running_snapshot(false).await })
    };
    tokio::task::yield_now().await;
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("card events while snapshot blocks", |env| {
        env.state("main") == CardState::Running
            && env.rt.status("p", "main").unwrap().running_tools.len() == 1
    })
    .await;
    processes.release();
    snapshot_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn runtime_works_without_any_process_tracker() {
    let env = env();
    env.project("tool");
    env.rt.send("p", "main", "go").await.unwrap();
    env.runs("main", 1).await;
    let snapshot = env.rt.running_snapshot(false).await.unwrap();
    assert_eq!(snapshot.recent.len(), 1);
    assert!(snapshot.engines.is_empty());
    assert!(snapshot.background.is_empty());
}

#[tokio::test]
async fn removing_a_card_removes_its_running_rows() {
    let (main_engine, _, _, _) = recording_engine(RecordingFinish::ShellHold);
    let (other_engine, _, _, _) = recording_engine(RecordingFinish::ShellHold);
    let processes = Arc::new(RecordingProcesses::default());
    let env = env_with(|options| {
        options.engines.insert("main-recording".into(), main_engine);
        options
            .engines
            .insert("other-recording".into(), other_engine);
        options.process_lifecycle = Some(processes.clone());
        options.process_registry = Some(processes.clone());
    });
    env.project("echo");
    let other = env
        .store
        .add_card(
            "p",
            NewCard {
                name: "Other".into(),
                model: Some("scenario:echo".into()),
                created_by: "human".into(),
                ..NewCard::default()
            },
        )
        .unwrap();
    set_main_engine(&env, "main-recording");
    let mut other = env
        .store
        .load_project("p")
        .unwrap()
        .cards
        .into_iter()
        .find(|card| card.id == other.id)
        .expect("other card");
    other.engine = "other-recording".into();
    env.store.update_card("p", other).unwrap();

    env.rt.send("p", "main", "go").await.unwrap();
    env.rt.send("p", "other", "go").await.unwrap();
    let deadline = Instant::now() + WAIT;
    let before = loop {
        let snapshot = env.rt.running_snapshot(false).await.unwrap();
        if snapshot.shells.iter().any(|shell| shell.card_id == "main")
            && snapshot.shells.iter().any(|shell| shell.card_id == "other")
        {
            break snapshot;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for both card rows"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert!(
        before.shells.iter().any(|shell| shell.card_id == "main"),
        "the removed card must have a running row before removal"
    );
    assert!(
        before.shells.iter().any(|shell| shell.card_id == "other"),
        "another card must retain its running row"
    );

    env.rt.abort("p", "main").await.unwrap();
    env.rt.stop_card("p", "main").await.unwrap();
    env.store.remove_card("p", "main").unwrap();
    let snapshot = env.rt.running_snapshot(false).await.unwrap();
    assert!(snapshot.shells.iter().all(|shell| shell.card_id != "main"));
    assert!(snapshot
        .recent
        .iter()
        .all(|recent| recent.card_id != "main"));
    assert!(snapshot.shells.iter().any(|shell| shell.card_id == "other"));
}

#[tokio::test]
async fn background_stop_uses_only_the_opaque_registry_id() {
    let processes = Arc::new(RecordingProcesses::default());
    processes.rows.lock().unwrap().push(ProcessSnapshot {
        kind: ProcessKind::Background,
        id: "background-opaque".into(),
        name: "node".into(),
        owner: AgentProcessOwner {
            project_id: "p".into(),
            card_id: "main".into(),
        },
        members: vec![
            AgentProcessIdentity {
                pid: 100,
                started_ms: 10,
            },
            AgentProcessIdentity {
                pid: 101,
                started_ms: 11,
            },
        ],
        tracking: true,
    });
    let env = env_with(|options| {
        options.process_lifecycle = Some(processes.clone());
        options.process_registry = Some(processes.clone());
    });
    env.project("echo");

    env.rt
        .stop_background("background-opaque")
        .await
        .expect("registered Background row stops");
    assert_eq!(
        processes.stopped.lock().unwrap().as_slice(),
        ["background-opaque"]
    );
    assert!(matches!(
        env.rt.stop_background("not-registered").await,
        Err(RuntimeError::NotFound(_))
    ));
}

#[tokio::test]
async fn shutdown_lines_list_leftovers_without_command_or_output() {
    let processes = Arc::new(RecordingProcesses::default());
    processes.rows.lock().unwrap().push(ProcessSnapshot {
        kind: ProcessKind::Background,
        id: "leftover".into(),
        name: "node".into(),
        owner: AgentProcessOwner {
            project_id: "p".into(),
            card_id: "main".into(),
        },
        members: vec![
            AgentProcessIdentity {
                pid: 100,
                started_ms: 10,
            },
            AgentProcessIdentity {
                pid: 101,
                started_ms: 11,
            },
        ],
        tracking: true,
    });
    let env = env_with(|options| {
        options.process_registry = Some(processes);
    });
    env.project("echo");

    let lines = env
        .rt
        .shutdown_background_lines()
        .expect("shutdown summary");
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("p"));
    assert!(lines[0].contains("Main"));
    assert!(lines[0].contains("node"));
    assert!(lines[0].contains("100"));
    assert!(lines[0].contains("1"));
    assert!(!lines[0].contains("echo hi"));
    assert!(!lines[0].contains("secret-output"));
}

#[tokio::test]
async fn the_plan_is_logged_when_it_changes_and_only_then() {
    let env = env();
    env.project("echo");
    env.store
        .write_card_file(
            "p",
            "main",
            CardFile::Plan,
            "- [x] read the code\n- [~] write tests\n- [ ] ship\n",
        )
        .unwrap();

    env.rt.send("p", "main", "one").await.unwrap();
    env.until("the first plan event", |e| {
        e.of_type("main", "plan").len() == 1
    })
    .await;
    let plan = &env.of_type("main", "plan")[0];
    assert_eq!(plan["items"].as_array().unwrap().len(), 3);
    assert_eq!(
        plan["items"][1],
        serde_json::json!({"text": "write tests", "state": "doing"})
    );
    assert!(plan["text"].as_str().unwrap().contains("ship"));

    env.runs("main", 1).await;
    env.rt.send("p", "main", "two").await.unwrap();
    env.runs("main", 2).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(
        env.of_type("main", "plan").len(),
        1,
        "an unchanged plan is not logged again"
    );

    env.store
        .write_card_file("p", "main", CardFile::Plan, "- [x] all done\n")
        .unwrap();
    env.rt.send("p", "main", "three").await.unwrap();
    env.until("the second plan event", |e| {
        e.of_type("main", "plan").len() == 2
    })
    .await;
}

#[tokio::test]
async fn the_system_prompt_has_the_cards_prompt_then_the_tools_rules() {
    let env = env_with(|options| options.max_chain = 7);
    env.project("echo");
    env.worker("Worker A", "echo");
    env.store
        .write_card_file("p", "main", CardFile::Prompt, "You are the planner.")
        .unwrap();
    let mut main = env.card("main");
    main.tools = Some(vec!["read".into(), "grep".into()]);
    env.store.update_card("p", main).unwrap();

    let lead = env.rt.system_prompt("p", "main").await.unwrap();
    assert!(lead.starts_with("You are the planner."));
    let notes_path = env.store.card_file_path("p", "main", CardFile::Notes);
    let notes_detail_path = env.store.card_file_path("p", "main", CardFile::NotesDetail);
    let plan_path = env.store.card_file_path("p", "main", CardFile::Plan);
    let shared_scripts = env.store.project_dir("p").join("scripts");
    let private_scripts = env.store.card_dir("p", "main").join("scripts");
    let memory_path = env.store.project_dir("p").join("memory.md");
    for path in [
        &notes_path,
        &notes_detail_path,
        &plan_path,
        &shared_scripts,
        &private_scripts,
        &memory_path,
    ] {
        assert!(
            lead.contains(&path.to_string_lossy().to_string()),
            "the assembled prompt names {}",
            path.display()
        );
    }
    assert!(
        lead.contains(&plan_path.to_string_lossy().to_string()),
        "the rules name the plan file"
    );
    assert!(lead.contains("read, grep"), "the saved tool list is exact");
    assert!(
        lead.contains("at most 7 assignments"),
        "the real runtime cap is used"
    );
    assert!(lead.contains("aic-assign") && lead.contains("Worker A"));
    assert!(
        lead.contains("worker-a"),
        "workers are listed by ID and name"
    );
    assert!(!lead.contains("aic-new-card"));
    let own = lead.find("You are the planner.").unwrap();
    let ask = lead.find("## Ask before assuming").unwrap();
    let common = lead
        .find(&notes_path.to_string_lossy().to_string())
        .unwrap();
    let lead_rules = lead.find("aic-assign").unwrap();
    assert!(own < ask && ask < common && common < lead_rules);

    let worker = env.rt.system_prompt("p", "worker-a").await.unwrap();
    assert!(!worker.contains("aic-assign"));
    assert!(!worker.contains("aic-new-card"));
    assert!(worker.contains("plan.md"));
    assert!(worker.contains("cannot hand work on"));
    assert!(worker.contains("human may message it directly"));

    env.rt.start_card("p", "main").await.unwrap();
    let written =
        std::fs::read_to_string(env.store.card_dir("p", "main").join("system-prompt.md")).unwrap();
    assert_eq!(written, lead);
    assert!(
        written.contains("when approvals are on") && written.contains("aic-assign"),
        "the appended prompt keeps the locked common and lead rules"
    );
}

#[tokio::test]
async fn an_old_project_choice_is_ignored_and_the_launch_appends_the_prompt() {
    let (_logs, env, run) = debug_env();
    env.project("echo");
    let project_path = env.store.project_dir("p").join("project.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&project_path).unwrap()).unwrap();
    value["cards"][0]["replace_system_prompt"] = serde_json::json!(true);
    std::fs::write(&project_path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();

    env.rt.start_card("p", "main").await.unwrap();
    let loaded = env.store.load_project("p").unwrap();
    assert!(serde_json::to_value(&loaded.cards[0])
        .unwrap()
        .get("replace_system_prompt")
        .is_none());

    let all = log_lines(&run.join("all.jsonl"));
    let launches = named(&all, "engine.launch");
    let launch = launches.last().unwrap();
    let args: Vec<&str> = launch["data"]["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|arg| arg.as_str().unwrap())
        .collect();
    assert!(args
        .windows(2)
        .any(|pair| pair[0] == "--append-system-prompt" && pair[1].ends_with("system-prompt.md")));
    assert!(!args.contains(&"--system-prompt"));
    env.rt.stop_card("p", "main").await.unwrap();
}

#[tokio::test]
async fn a_lead_hands_out_two_tasks_and_gets_both_reports() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    env.worker("Worker B", "echo");

    env.rt.send("p", "main", TWO_TASKS).await.unwrap();
    env.until("both assignments to be reported", |e| {
        let all = e.rt.assignments("p");
        all.len() == 2 && all.iter().all(|a| a.status == AssignmentStatus::Reported)
    })
    .await;
    env.until("the lead to have read both reports", |e| {
        e.of_type("main", "assistant_message").len() == 3 && e.state("main") == CardState::Idle
    })
    .await;

    assert_eq!(env.texts("worker-a", "user_message"), ["task one"]);
    assert_eq!(env.texts("worker-b", "user_message"), ["task two"]);

    let to_lead = env.texts("main", "user_message");
    assert_eq!(to_lead.len(), 3);
    assert!(to_lead[1..]
        .iter()
        .any(|t| t.contains("Worker A") && t.contains("task one")));
    assert!(to_lead[1..]
        .iter()
        .any(|t| t.contains("Worker B") && t.contains("task two")));

    let all = env.rt.assignments("p");
    let mut pairs: Vec<(&str, &str, &str)> = all
        .iter()
        .map(|a| (a.lead.as_str(), a.worker.as_str(), a.task.as_str()))
        .collect();
    pairs.sort();
    assert_eq!(
        pairs,
        [
            ("main", "worker-a", "task one"),
            ("main", "worker-b", "task two")
        ]
    );
    assert!(all
        .iter()
        .all(|a| a.finished_ms.is_some() && a.project == "p"));

    let mut statuses: Vec<String> = env
        .of_type("main", "assignment")
        .iter()
        .map(|e| e["status"].as_str().unwrap().to_string())
        .collect();
    statuses.sort();
    assert_eq!(statuses, ["reported", "reported", "sent", "sent"]);
    assert_eq!(env.state("worker-a"), CardState::Idle);
}

#[tokio::test]
async fn an_unknown_worker_is_reported_back_to_the_lead() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    env.rt
        .send("p", "main", "```aic-assign\nto: nobody-here\ntask: x\n```")
        .await
        .unwrap();
    env.until("the problem message", |e| {
        e.texts("main", "user_message").len() == 2
    })
    .await;
    assert!(env.texts("main", "user_message")[1].contains("nobody-here"));
    assert!(env.rt.assignments("p").is_empty());
    assert_eq!(env.state("worker-a"), CardState::Stopped);
}

#[tokio::test]
async fn task_blocks_no_interim_problem_and_assign_still_runs() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    let reply = format!(
        "{}\n```aic-assign\nto: worker-a\ntask: immediate work\n```",
        three_task_blocks()
    );

    env.rt.send("p", "main", &reply).await.unwrap();
    env.until("the assignment in the same reply", |e| {
        e.rt.assignments("p").len() == 1
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(env
        .texts("main", "user_message")
        .iter()
        .all(|message| !message.contains("task queue is not available")));
    assert_eq!(env.rt.assignments("p")[0].task, "immediate work");
}

#[tokio::test]
async fn task_blocks_leave_no_interim_problem_across_human_messages() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::TaskOnSend);
    let selected = engine.clone();
    let env = env_with(move |options| {
        options
            .engines
            .insert("pi".into(), selected as Arc<dyn Engine>);
    });
    env.project("echo");

    env.rt.send("p", "main", "first human turn").await.unwrap();
    env.until("the first human run", |e| e.texts("main", "user_message").len() == 1).await;

    env.rt.send("p", "main", "second human turn").await.unwrap();
    env.until("the second human run", |e| e.texts("main", "user_message").len() == 2).await;

    assert_eq!(
        env.texts("main", "user_message"),
        *engine.sent.lock().unwrap(),
        "every logged user message must be the engine echo, exactly once and in delivery order"
    );
}

#[tokio::test]
async fn a_root_question_opens_no_interim_notice() {
    let env = env();
    env.project("echo");
    let question = "```aic-question\nquestion: Which path?\noptions: A | B\nrecommended: A\n```";

    env.rt.send("p", "main", question).await.unwrap();
    env.runs("main", 1).await;
    tokio::time::sleep(Duration::from_millis(100)).await;

    assert_eq!(env.texts("main", "user_message"), [question]);
    assert!(env.texts("main", "notice").is_empty());
}

#[tokio::test]
async fn a_workers_task_block_stays_ignored_as_today() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    let task = "```aic-task\ngroup: g\ntitle: hidden\ndetails: do it\n```";

    env.rt.send("p", "worker-a", task).await.unwrap();
    env.runs("worker-a", 1).await;
    tokio::time::sleep(Duration::from_millis(100)).await;

    assert_eq!(env.texts("worker-a", "user_message"), [task]);
    assert!(env.texts("worker-a", "notice").is_empty());
}

#[tokio::test]
async fn blocks_in_a_workers_reply_do_nothing() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    env.worker("Worker B", "echo");
    env.rt
        .send(
            "p",
            "worker-a",
            "```aic-assign\nto: worker-b\ntask: sneaky\n```",
        )
        .await
        .unwrap();
    env.runs("worker-a", 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(env.rt.assignments("p").is_empty());
    assert_eq!(env.state("worker-b"), CardState::Stopped);
    assert_eq!(env.texts("worker-a", "user_message").len(), 1);
}

#[tokio::test]
async fn a_lead_adds_a_card_only_when_that_is_switched_on() {
    let env = env();
    env.project("echo");
    let block = "```aic-new-card\nname: Tester\nmodel: scenario:echo\ntools: read, bash\nprompt: You test things.\n```";

    env.rt.send("p", "main", block).await.unwrap();
    env.until("the refusal", |e| {
        e.texts("main", "user_message").len() == 2
    })
    .await;
    assert_eq!(env.store.load_project("p").unwrap().cards.len(), 1);

    let mut project = env.store.load_project("p").unwrap();
    project.lead_can_add_cards = true;
    env.store.save_project(&project).unwrap();
    env.runs("main", 1).await;
    env.rt.send("p", "main", block).await.unwrap();
    env.until("the new card", |e| {
        e.store.load_project("p").unwrap().cards.len() == 2
    })
    .await;

    let tester = env.card("tester");
    assert_eq!(tester.name, "Tester");
    assert_eq!(tester.parent.as_deref(), Some("main"));
    assert_eq!(tester.created_by, "lead");
    assert_eq!(tester.model.as_deref(), Some("scenario:echo"));
    assert_eq!(
        tester.tools,
        Some(vec!["read".to_string(), "bash".to_string()])
    );
    assert_eq!(
        env.store
            .read_card_file("p", "tester", CardFile::Prompt)
            .unwrap(),
        "You test things."
    );
}

#[tokio::test]
async fn a_lead_cannot_assign_without_end() {
    let env = env_with(|options| options.max_chain = 1);
    env.project("echo");
    env.worker("Worker A", "echo");
    env.worker("Worker B", "echo");

    env.rt.send("p", "main", TWO_TASKS).await.unwrap();
    env.until("one report and one refusal", |e| {
        e.texts("main", "user_message").len() == 3
    })
    .await;
    assert_eq!(env.rt.assignments("p").len(), 1);
    assert_eq!(env.state("worker-b"), CardState::Stopped);

    env.runs("worker-a", 1).await;
    env.until("the lead to be idle", |e| {
        e.state("main") == CardState::Idle
    })
    .await;
    env.rt
        .send(
            "p",
            "main",
            "```aic-assign\nto: worker-b\ntask: after a human message\n```",
        )
        .await
        .unwrap();
    env.until("a second assignment", |e| e.rt.assignments("p").len() == 2)
        .await;
}

#[tokio::test]
async fn models_are_listed_and_the_choice_is_saved() {
    let env = env();
    env.project("basic");
    let mut card = env.card("main");
    card.model = None;
    env.store.update_card("p", card).unwrap();

    let models = env.rt.models("p", "main").await.unwrap();
    assert_eq!(
        models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["fake-small", "fake-large"]
    );
    assert_eq!(
        env.state("main"),
        CardState::Idle,
        "listing models starts the card"
    );

    env.rt
        .set_model("p", "main", "fake", "fake-large")
        .await
        .unwrap();
    assert_eq!(env.card("main").model.as_deref(), Some("fake/fake-large"));

    assert!(matches!(
        env.rt.set_model("p", "main", "fake", "nope").await,
        Err(RuntimeError::Agent(_))
    ));
    assert_eq!(env.card("main").model.as_deref(), Some("fake/fake-large"));

    env.rt.stop_card("p", "main").await.unwrap();
    env.rt
        .set_model("p", "main", "fake", "fake-small")
        .await
        .unwrap();
    assert_eq!(env.card("main").model.as_deref(), Some("fake/fake-small"));
    assert_eq!(
        env.state("main"),
        CardState::Stopped,
        "a stopped card is not started to set a model"
    );
}

#[tokio::test]
async fn reasoning_effort_is_saved_sent_and_used_at_start() {
    let (_logs, env, run) = debug_env();
    env.project("echo");

    assert!(matches!(
        env.rt
            .set_thinking("p", "main", Some("extreme".into()))
            .await,
        Err(RuntimeError::Invalid(_))
    ));
    assert!(matches!(
        env.rt
            .set_thinking("p", "nobody", Some("high".into()))
            .await,
        Err(RuntimeError::NotFound(_))
    ));
    assert_eq!(env.card("main").thinking, None);

    env.rt
        .set_thinking("p", "main", Some("high".into()))
        .await
        .unwrap();
    assert_eq!(env.card("main").thinking.as_deref(), Some("high"));
    assert_eq!(
        env.state("main"),
        CardState::Stopped,
        "a stopped card is not started to set reasoning effort"
    );
    assert!(matches!(
        env.rt
            .set_thinking("p", "main", Some("maximal".into()))
            .await,
        Err(RuntimeError::Invalid(_))
    ));
    assert_eq!(env.card("main").thinking.as_deref(), Some("high"));

    env.rt.start_card("p", "main").await.unwrap();
    let all = log_lines(&run.join("all.jsonl"));
    let starts = named(&all, "card.start");
    let start = starts.last().unwrap();
    assert_eq!(start["data"]["thinking"], "high");
    let launches = named(&all, "engine.launch");
    let launch = launches.last().unwrap();
    let args: Vec<&str> = launch["data"]["args"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        args.windows(2).any(|pair| pair == ["--thinking", "high"]),
        "the launch carries the saved level: {args:?}"
    );

    env.rt
        .set_thinking("p", "main", Some("low".into()))
        .await
        .unwrap();
    assert_eq!(env.card("main").thinking.as_deref(), Some("low"));
    let engine = log_lines(&run.join("engine").join("p.main.jsonl"));
    assert!(
        engine.iter().any(|line| {
            line["dir"] == "to"
                && line["record"]["type"] == "set_thinking_level"
                && line["record"]["level"] == "low"
        }),
        "the live agent receives the new level: {engine:?}"
    );
    env.rt.stop_card("p", "main").await.unwrap();
}

#[tokio::test]
async fn clearing_reasoning_effort_restarts_an_idle_agent_and_waits_for_a_running_one() {
    let env = env();
    env.project("slow");
    env.rt
        .set_thinking("p", "main", Some("high".into()))
        .await
        .unwrap();
    env.rt.start_card("p", "main").await.unwrap();
    assert_eq!(env.state("main"), CardState::Idle);

    env.rt.set_thinking("p", "main", None).await.unwrap();
    assert_eq!(env.card("main").thinking, None);
    env.until("the idle agent to restart", |e| {
        e.of_type("main", "exited").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;

    env.rt
        .set_thinking("p", "main", Some("high".into()))
        .await
        .unwrap();
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the run to start", |e| {
        e.state("main") == CardState::Running
    })
    .await;
    env.rt.set_thinking("p", "main", None).await.unwrap();
    assert_eq!(env.card("main").thinking, None);
    assert_eq!(
        env.state("main"),
        CardState::Running,
        "the run is not interrupted"
    );
    assert_eq!(
        env.of_type("main", "exited").len(),
        1,
        "no restart while the run is in progress"
    );

    env.rt.abort("p", "main").await.unwrap();
    env.until("the restart after the run settles", |e| {
        e.of_type("main", "exited").len() == 2 && e.state("main") == CardState::Idle
    })
    .await;
    env.rt.stop_card("p", "main").await.unwrap();
}

#[tokio::test]
async fn changing_the_prompt_restarts_a_running_agent() {
    let env = env();
    env.project("echo");

    env.rt
        .set_prompt("p", "main", "First rules.")
        .await
        .unwrap();
    assert_eq!(
        env.state("main"),
        CardState::Stopped,
        "a stopped card stays stopped"
    );
    assert_eq!(
        env.rt
            .card_file("p", "main", CardFile::Prompt)
            .await
            .unwrap(),
        "First rules."
    );

    env.rt.start_card("p", "main").await.unwrap();
    env.rt
        .set_prompt("p", "main", "Second rules.")
        .await
        .unwrap();
    env.until("the restart", |e| {
        e.of_type("main", "exited").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;
    let written =
        std::fs::read_to_string(env.store.card_dir("p", "main").join("system-prompt.md")).unwrap();
    assert!(written.starts_with("Second rules."));
}

#[tokio::test]
async fn a_prompt_changed_during_a_run_takes_effect_after_it() {
    let env = env();
    env.project("slow");
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the run to start", |e| {
        e.state("main") == CardState::Running
    })
    .await;

    env.rt
        .set_prompt("p", "main", "Later rules.")
        .await
        .unwrap();
    assert_eq!(
        env.state("main"),
        CardState::Running,
        "the run is not interrupted"
    );
    assert!(env.of_type("main", "exited").is_empty());

    env.rt.abort("p", "main").await.unwrap();
    env.until("the restart after the run", |e| {
        e.of_type("main", "exited").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;
}

#[tokio::test]
async fn a_global_prompt_change_restarts_an_idle_card_immediately_on_the_same_session() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::CompleteOnSend);
    let selected = engine.clone();
    let env = env_with(move |options| {
        options
            .engines
            .insert("pi".into(), selected as Arc<dyn Engine>);
    });
    env.project("echo");
    env.rt.start_card("p", "main").await.unwrap();
    let first_session = engine.specs.lock().unwrap()[0].session_id.clone();

    env.rt
        .set_prompt_section(None, PromptSectionKey::AskFirst, "Ask first, globally.")
        .await
        .unwrap();

    env.until("the idle prompt restart", |e| {
        engine.specs.lock().unwrap().len() == 2 && e.state("main") == CardState::Idle
    })
    .await;
    let specs = engine.specs.lock().unwrap();
    assert_eq!(specs[1].session_id, first_session);
}

#[tokio::test]
async fn a_failed_prompt_save_does_not_restart_an_active_card() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::CompleteOnSend);
    let selected = engine.clone();
    let env = env_with(move |options| {
        options
            .engines
            .insert("pi".into(), selected as Arc<dyn Engine>);
    });
    env.project("echo");
    env.rt.start_card("p", "main").await.unwrap();
    std::fs::create_dir(env.store.root().join("prompts.json")).unwrap();

    let result = env
        .rt
        .set_prompt_section(None, PromptSectionKey::AskFirst, "Cannot be saved.")
        .await;

    assert!(result.is_err());
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        engine.specs.lock().unwrap().len(),
        1,
        "a failed save must not restart the active card"
    );
}

#[tokio::test]
async fn a_prompt_change_waits_for_a_busy_card_and_keeps_the_session() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::WaitForAbort);
    let selected = engine.clone();
    let env = env_with(move |options| {
        options
            .engines
            .insert("pi".into(), selected as Arc<dyn Engine>);
    });
    env.project("echo");
    env.rt.send("p", "main", "work").await.unwrap();
    env.until("the card to be busy", |e| {
        e.state("main") == CardState::Running
    })
    .await;
    let first_session = engine.specs.lock().unwrap()[0].session_id.clone();

    env.rt
        .set_prompt_section(Some("p"), PromptSectionKey::AskFirst, "Ask after this run.")
        .await
        .unwrap();
    assert_eq!(engine.specs.lock().unwrap().len(), 1);
    assert_eq!(env.state("main"), CardState::Running);

    env.rt.abort("p", "main").await.unwrap();
    env.until("the prompt restart after settlement", |_| {
        engine.specs.lock().unwrap().len() == 2
    })
    .await;
    let specs = engine.specs.lock().unwrap();
    assert_eq!(specs[1].session_id, first_session);
}

#[tokio::test]
async fn a_project_override_shields_an_active_card_from_a_global_change() {
    let (engine, _, _, _) = recording_engine(RecordingFinish::CompleteOnSend);
    let selected = engine.clone();
    let env = env_with(move |options| {
        options
            .engines
            .insert("pi".into(), selected as Arc<dyn Engine>);
    });
    env.project("echo");
    env.rt
        .set_prompt_section(
            Some("p"),
            PromptSectionKey::AskFirst,
            "Project-specific questions.",
        )
        .await
        .unwrap();
    env.rt.start_card("p", "main").await.unwrap();

    env.rt
        .set_prompt_section(None, PromptSectionKey::AskFirst, "Global questions.")
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;

    assert_eq!(
        engine.specs.lock().unwrap().len(),
        1,
        "the project source did not change"
    );
}

#[tokio::test]
async fn shutdown_stops_every_card() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    env.rt.start_card("p", "main").await.unwrap();
    env.rt.start_card("p", "worker-a").await.unwrap();
    env.rt.shutdown().await;
    assert_eq!(env.state("main"), CardState::Stopped);
    assert_eq!(env.state("worker-a"), CardState::Stopped);
}

#[tokio::test]
async fn reset_project_status_and_chats() {
    let env = env();
    let project = env.project("echo");
    env.rt
        .send(&project.id, "main", "hello world")
        .await
        .unwrap();
    env.runs("main", 1).await;
    assert!(env
        .rt
        .status(&project.id, "main")
        .unwrap()
        .last_reply
        .is_some());

    let cleared = env.rt.reset_project_status(&project.id).await.unwrap();
    assert_eq!(cleared, vec!["main".to_string()]);
    let status = env.rt.status(&project.id, "main").unwrap();
    assert_eq!(status.last_reply, None);
    assert_eq!(status.last_error, None);
    assert_eq!(status.detail, None);

    let reset = env.rt.reset_project_chats(&project.id).await.unwrap();
    assert_eq!(reset, vec!["main".to_string()]);
    assert!(!env.of_type("main", "session_reset").is_empty());
}

/// Stands in for another device: commands still run here, but its files live under `root`.
struct StandIn {
    root: PathBuf,
}

#[async_trait::async_trait]
impl Host for StandIn {
    fn label(&self) -> String {
        "box".to_string()
    }
    fn wrap(&self, cmd: HostCommand) -> Result<HostCommand, HostError> {
        Ok(HostCommand {
            cwd: None,
            env: Vec::new(),
            ..cmd
        })
    }
    fn join(&self, base: &str, parts: &[&str]) -> String {
        LocalHost.join(base, parts)
    }
    async fn home(&self) -> Result<String, HostError> {
        Ok(self.root.to_string_lossy().into_owned())
    }
    async fn read_file(&self, path: &str) -> Result<Option<String>, HostError> {
        LocalHost.read_file(path).await
    }
    async fn write_file(&self, path: &str, text: &str) -> Result<(), HostError> {
        LocalHost.write_file(path, text).await
    }
    async fn list_dirs(&self, path: &str) -> Result<Vec<String>, HostError> {
        LocalHost.list_dirs(path).await
    }
    async fn ensure_dir(&self, path: &str) -> Result<(), HostError> {
        LocalHost.ensure_dir(path).await
    }
}

struct Hosts {
    root: PathBuf,
}

impl HostProvider for Hosts {
    fn host_for(&self, project: &Project, card: &Card) -> Result<Arc<dyn Host>, String> {
        if card.device == "box" {
            Ok(Arc::new(StandIn {
                root: self.root.clone(),
            }))
        } else {
            DefaultHosts.host_for(project, card)
        }
    }
}

#[tokio::test]
async fn a_card_on_another_device_uses_that_devices_files_and_command() {
    let remote = TempDir::new().unwrap();
    let root = remote.path().to_path_buf();
    let env = env_with(|options| options.hosts = Arc::new(Hosts { root: root.clone() }));
    let mut project = env.project("echo");
    project = env.store.load_project(&project.id).unwrap();
    project.devices.push(Device {
        id: "box".into(),
        host: "box".into(),
        os: "linux".into(),
        engine_command: None,
    });
    project.cards[0].device = "box".into();
    env.store.save_project(&project).unwrap();

    let card_dir = root
        .join(".aic")
        .join("projects")
        .join("p")
        .join("cards")
        .join("main");
    std::fs::create_dir_all(&card_dir).unwrap();
    std::fs::write(card_dir.join("plan.md"), "- [ ] remote step\n").unwrap();

    env.rt.send("p", "main", "over there").await.unwrap();
    env.runs("main", 1).await;
    assert_eq!(
        env.rt.status("p", "main").unwrap().last_reply.as_deref(),
        Some("over there")
    );

    assert!(
        card_dir.join("system-prompt.md").is_file(),
        "the prompt is written on the card's device"
    );
    assert!(!env
        .store
        .card_dir("p", "main")
        .join("system-prompt.md")
        .exists());
    let prompt = std::fs::read_to_string(card_dir.join("system-prompt.md")).unwrap();
    assert!(prompt.contains(&card_dir.join("plan.md").to_string_lossy().to_string()));
    assert!(
        !prompt.contains("memory.md"),
        "a remote card receives no memory rule for a file not copied to its device"
    );

    env.until("the remote plan", |e| e.of_type("main", "plan").len() == 1)
        .await;
    assert_eq!(
        env.of_type("main", "plan")[0]["items"][0]["text"],
        "remote step"
    );
    assert_eq!(
        env.rt.card_file("p", "main", CardFile::Plan).await.unwrap(),
        "- [ ] remote step\n"
    );
    assert!(
        !env.log("main").is_empty(),
        "the event log stays on the core's device"
    );
}

#[tokio::test]
async fn a_device_that_is_not_in_the_project_is_not_found() {
    let env = env();
    let mut project = env.project("echo");
    project = env.store.load_project(&project.id).unwrap();
    project.cards[0].device = "ghost".into();
    env.store.save_project(&project).unwrap();
    assert!(matches!(
        env.rt.start_card("p", "main").await,
        Err(RuntimeError::NotFound(_))
    ));
}

/// An environment whose project "p" has its first card on the stand-in device "box".
fn remote_env(scenario: &str, change: impl FnOnce(&mut RuntimeOptions)) -> (TempDir, Env, PathBuf) {
    let remote = TempDir::new().unwrap();
    let root = remote.path().to_path_buf();
    let hosts_root = root.clone();
    let env = env_with(move |options| {
        options.hosts = Arc::new(Hosts { root: hosts_root });
        change(options);
    });
    let mut project = env.project(scenario);
    project = env.store.load_project(&project.id).unwrap();
    project.devices.push(Device {
        id: "box".into(),
        host: "box".into(),
        os: "linux".into(),
        engine_command: None,
    });
    project.cards[0].device = "box".into();
    env.store.save_project(&project).unwrap();
    let project_dir = root.join(".aic").join("projects").join("p");
    (remote, env, project_dir)
}

#[tokio::test]
async fn an_agent_on_another_device_is_restarted_after_it_drops() {
    let short = Duration::from_millis(50);
    let (_remote, env, _dir) = remote_env("crash", |options| {
        options.restart_delays = vec![short, short]
    });

    env.rt.send("p", "main", "one").await.unwrap();
    env.until("the first restart", |e| {
        e.of_type("main", "exited").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;
    let notices = env.texts("main", "notice");
    assert!(
        notices
            .iter()
            .any(|t| t.contains("box") && t.contains("1 of 2")),
        "a notice says which device dropped and which try this is: {notices:?}"
    );
    assert!(env.rt.any_running("p"));

    env.rt.send("p", "main", "two").await.unwrap();
    env.until("the second restart", |e| {
        e.of_type("main", "exited").len() == 2 && e.state("main") == CardState::Idle
    })
    .await;

    env.rt.send("p", "main", "three").await.unwrap();
    env.until("giving up", |e| e.state("main") == CardState::Failed)
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        env.of_type("main", "exited").len(),
        3,
        "no restart after the last try"
    );
    assert!(env
        .rt
        .status("p", "main")
        .unwrap()
        .detail
        .unwrap_or_default()
        .contains("simulated crash"));

    env.rt.start_card("p", "main").await.unwrap();
    assert_eq!(
        env.state("main"),
        CardState::Idle,
        "the human can still start it by hand"
    );
}

#[tokio::test]
async fn a_run_that_settles_resets_the_restart_count() {
    let short = Duration::from_millis(50);
    let (_remote, env, _dir) = remote_env("crash", |options| options.restart_delays = vec![short]);

    env.rt.send("p", "main", "one").await.unwrap();
    env.until("the restart", |e| {
        e.of_type("main", "exited").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;

    env.rt.stop_card("p", "main").await.unwrap();
    env.set_scenario("main", "echo");
    env.rt.send("p", "main", "fine now").await.unwrap();
    env.until("a settled run", |e| {
        e.of_type("main", "run_settled").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;
    let exits = env.of_type("main", "exited").len();

    env.rt.stop_card("p", "main").await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        env.state("main"),
        CardState::Stopped,
        "a stop the human asked for is never restarted"
    );
    assert_eq!(env.of_type("main", "exited").len(), exits + 1);

    env.set_scenario("main", "crash");
    env.rt.send("p", "main", "again").await.unwrap();
    env.until("a restart is allowed again", |e| {
        e.of_type("main", "exited").len() == exits + 2 && e.state("main") == CardState::Idle
    })
    .await;
}

#[tokio::test]
async fn an_agent_on_this_device_is_not_restarted() {
    let env = env_with(|options| options.restart_delays = vec![Duration::from_millis(50)]);
    env.project("crash");
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the card to fail", |e| e.state("main") == CardState::Failed)
        .await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(env.state("main"), CardState::Failed);
    assert_eq!(env.of_type("main", "exited").len(), 1);
}

#[tokio::test]
async fn files_of_a_card_on_another_device_can_be_brought_home() {
    let (_remote, env, project_dir) = remote_env("echo", |_| {});
    env.worker("Local Worker", "echo");
    let card_dir = project_dir.join("cards").join("main");
    std::fs::create_dir_all(&card_dir).unwrap();
    std::fs::write(card_dir.join("notes.md"), "remote notes").unwrap();
    std::fs::write(card_dir.join("plan.md"), "- [ ] remote step\n").unwrap();
    env.store
        .write_card_file("p", "main", CardFile::NotesDetail, "kept")
        .unwrap();
    env.store
        .write_card_file("p", "local-worker", CardFile::Notes, "local notes")
        .unwrap();

    assert_eq!(env.rt.sync_remote_files("p").await.unwrap(), ["main"]);
    assert_eq!(
        env.store
            .read_card_file("p", "main", CardFile::Notes)
            .unwrap(),
        "remote notes"
    );
    assert_eq!(
        env.store
            .read_card_file("p", "main", CardFile::Plan)
            .unwrap(),
        "- [ ] remote step\n"
    );
    assert_eq!(
        env.store
            .read_card_file("p", "main", CardFile::NotesDetail)
            .unwrap(),
        "kept",
        "a file the device does not have leaves the copy here alone"
    );
    assert_eq!(
        env.store
            .read_card_file("p", "local-worker", CardFile::Notes)
            .unwrap(),
        "local notes"
    );

    assert!(matches!(
        env.rt.sync_remote_files("nope").await,
        Err(RuntimeError::NotFound(_))
    ));
    let local = env_with(|_| {});
    local.project("echo");
    assert!(local.rt.sync_remote_files("p").await.unwrap().is_empty());
}

#[tokio::test]
async fn scripts_are_listed_from_the_cards_own_device() {
    let (_remote, env, project_dir) = remote_env("echo", |_| {});
    env.worker("Local Worker", "echo");

    let shared = project_dir.join("scripts").join("deploy");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(
        shared.join("SKILL.md"),
        "---\nname: deploy\ndescription: Ships it\n---\n",
    )
    .unwrap();
    let own = project_dir
        .join("cards")
        .join("main")
        .join("scripts")
        .join("lint");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("SKILL.md"),
        "---\nname: lint\ndescription: Runs the linter\n---\n",
    )
    .unwrap();
    std::fs::create_dir_all(project_dir.join("scripts").join("no-skill-file")).unwrap();

    let remote_scripts = env.rt.scripts("p", "main").await.unwrap();
    let seen: Vec<(&str, &str, bool)> = remote_scripts
        .iter()
        .map(|s| (s.name.as_str(), s.description.as_str(), s.shared))
        .collect();
    assert_eq!(
        seen,
        [
            ("deploy", "Ships it", true),
            ("lint", "Runs the linter", false)
        ]
    );
    assert_eq!(remote_scripts[0].path, shared);

    let here = env
        .store
        .project_dir("p")
        .join("scripts")
        .join("local-only");
    std::fs::create_dir_all(&here).unwrap();
    std::fs::write(
        here.join("SKILL.md"),
        "---\nname: local-only\ndescription: On this device\n---\n",
    )
    .unwrap();
    let local_scripts = env.rt.scripts("p", "local-worker").await.unwrap();
    assert_eq!(
        local_scripts
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["local-only"]
    );

    assert!(matches!(
        env.rt.scripts("p", "nobody").await,
        Err(RuntimeError::NotFound(_))
    ));
}

#[tokio::test]
async fn a_device_can_be_checked() {
    let (_remote, env, _dir) = remote_env("echo", |_| {});

    let here = env.rt.check_device("p", "local").await.unwrap();
    assert!(here.ok, "{here:?}");
    assert_neutral_engine_text(here.engine.as_deref().unwrap_or_default());
    assert_eq!(here.error, None);

    let there = env.rt.check_device("p", "box").await.unwrap();
    assert!(there.ok && there.engine.is_some(), "{there:?}");

    assert!(matches!(
        env.rt.check_device("p", "ghost").await,
        Err(RuntimeError::NotFound(_))
    ));
    assert!(matches!(
        env.rt.check_device("nope", "local").await,
        Err(RuntimeError::NotFound(_))
    ));
    assert_eq!(
        env.state("main"),
        CardState::Stopped,
        "checking starts no agent"
    );
}

#[tokio::test]
async fn a_device_without_the_engine_fails_its_check() {
    let env = env_with(|options| {
        options.engine_commands.insert(
            "pi".to_string(),
            vec!["no-such-program-aic-test".to_string()],
        );
    });
    env.project("echo");
    let check = env.rt.check_device("p", "local").await.unwrap();
    assert!(!check.ok);
    assert_eq!(check.engine, None);
    assert!(!check.error.unwrap_or_default().is_empty());
}

#[tokio::test]
async fn a_timed_out_local_device_check_force_stops_the_whole_tree() {
    let processes = Arc::new(RecordingProcesses::default());
    let env = env_with(|options| {
        options.process_lifecycle = Some(processes.clone());
        options.device_check_timeout = Duration::from_millis(50);
        #[cfg(windows)]
        options.engine_commands.insert(
            "pi".into(),
            vec![
                "powershell.exe".into(),
                "-NoProfile".into(),
                "-Command".into(),
                "Start-Sleep -Seconds 60".into(),
            ],
        );
        #[cfg(unix)]
        options.engine_commands.insert(
            "pi".into(),
            vec!["sh".into(), "-c".into(), "sleep 60".into()],
        );
    });
    env.project("echo");
    let check = env.rt.check_device("p", "local").await.unwrap();
    assert!(!check.ok);
    assert!(check.error.as_deref() == Some("device check took too long"));
    assert_eq!(processes.force_stops.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_devices_own_engine_command_is_the_one_checked() {
    let (_remote, env, _dir) = remote_env("echo", |_| {});
    let mut project = env.store.load_project("p").unwrap();
    project.devices[0].engine_command = Some(vec!["no-such-program-aic-test".to_string()]);
    env.store.save_project(&project).unwrap();
    assert!(!env.rt.check_device("p", "box").await.unwrap().ok);
    assert!(env.rt.check_device("p", "local").await.unwrap().ok);
}

/// An environment in debug mode, and the folder of its run.
fn debug_env() -> (TempDir, Env, PathBuf) {
    let logs = TempDir::new().unwrap();
    let debug = DebugLog::start(logs.path(), false).unwrap();
    let run = debug.run_dir().unwrap();
    let env = env_with(move |options| options.debug = debug);
    (logs, env, run)
}

fn log_lines(path: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON ({e}): {l}")))
        .collect()
}

fn named<'a>(lines: &'a [Value], event: &str) -> Vec<&'a Value> {
    lines.iter().filter(|l| l["event"] == event).collect()
}

#[tokio::test]
async fn debug_mode_logs_a_cards_life_and_what_the_engine_said() {
    let (_logs, env, run) = debug_env();
    env.project("echo");
    env.rt.send("p", "main", "hello debug").await.unwrap();
    env.runs("main", 1).await;
    env.rt.stop_card("p", "main").await.unwrap();
    env.until("the exit to be logged", |_| {
        !named(&log_lines(&run.join("all.jsonl")), "engine.exit").is_empty()
    })
    .await;

    let all = log_lines(&run.join("all.jsonl"));
    for event in [
        "card.start",
        "engine.launch",
        "card.state",
        "card.stop",
        "engine.exit",
    ] {
        let found = named(&all, event);
        assert!(!found.is_empty(), "{event} should be logged");
        assert!(
            found
                .iter()
                .all(|l| l["project"] == "p" && l["card"] == "main"),
            "{event} names its card"
        );
        assert!(
            found
                .iter()
                .all(|l| !l["msg"].as_str().unwrap_or_default().is_empty()),
            "{event} has a sentence"
        );
    }
    let launch = named(&all, "engine.launch")[0];
    assert!(launch["data"]["program"]
        .as_str()
        .unwrap()
        .contains("fake-pi"));
    assert!(launch["data"]["args"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a == "--mode"));
    assert_eq!(named(&all, "card.start")[0]["data"]["device"], "local");
    let states: Vec<&str> = named(&all, "card.state")
        .iter()
        .map(|l| l["data"]["state"].as_str().unwrap())
        .collect();
    for state in ["idle", "running", "stopped"] {
        assert!(states.contains(&state), "got {states:?}");
    }
    let exit = named(&all, "engine.exit")[0];
    assert_eq!(
        (exit["level"].as_str(), exit["data"]["code"].as_i64()),
        (Some("info"), Some(0)),
        "an asked-for stop is not an error"
    );
    assert!(named(&all, "card.start")[0]["seq"].as_u64() < launch["seq"].as_u64());

    let errors = std::fs::read_to_string(run.join("errors.jsonl")).unwrap();
    assert_eq!(
        errors, "",
        "a run with no fault writes nothing to the error file"
    );

    let engine = log_lines(&run.join("engine").join("p.main.jsonl"));
    assert_eq!(engine[0]["dir"], "launch");
    assert_eq!(engine.last().unwrap()["dir"], "exit");
    assert!(engine.iter().any(|l| l["dir"] == "to"
        && l["record"]["type"] == "prompt"
        && l["record"]["message"] == "hello debug"));
    assert!(engine
        .iter()
        .any(|l| l["dir"] == "from" && l["record"]["type"] == "agent_settled"));
    assert!(
        !all.iter().any(|l| l.to_string().contains("agent_settled")),
        "engine records stay out of the main file"
    );
}

#[tokio::test]
async fn in_debug_mode_a_crash_is_in_the_error_file_with_its_reason() {
    let (_logs, env, run) = debug_env();
    env.project("crash");
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the card to fail", |e| e.state("main") == CardState::Failed)
        .await;
    env.until("the failure to be logged", |_| {
        let errors = log_lines(&run.join("errors.jsonl"));
        !named(&errors, "engine.exit").is_empty() && !named(&errors, "card.state").is_empty()
    })
    .await;

    let errors = log_lines(&run.join("errors.jsonl"));
    let exit = named(&errors, "engine.exit")[0];
    assert_eq!(
        (exit["level"].as_str(), exit["card"].as_str()),
        (Some("error"), Some("main"))
    );
    assert!(exit["data"]["stderr"]
        .as_str()
        .unwrap()
        .contains("simulated crash"));
    let failed = named(&errors, "card.state")[0];
    assert_eq!(
        (failed["level"].as_str(), failed["data"]["state"].as_str()),
        (Some("error"), Some("failed"))
    );
    assert!(failed["data"]["detail"]
        .as_str()
        .unwrap()
        .contains("simulated crash"));

    let all = log_lines(&run.join("all.jsonl"));
    for line in &errors {
        assert!(
            all.contains(line),
            "every error is in the main file too, as the same line"
        );
    }
}

#[tokio::test]
async fn in_debug_mode_hand_offs_are_logged_with_who_and_why() {
    let (_logs, env, run) = debug_env();
    env.project("echo");
    env.worker("Worker A", "echo");

    env.rt
        .send("p", "main", "```aic-assign\nto: nobody-here\ntask: x\n```")
        .await
        .unwrap();
    env.until("the problem message", |e| {
        e.texts("main", "user_message").len() == 2
    })
    .await;
    env.runs("main", 2).await;
    env.rt
        .send(
            "p",
            "main",
            "```aic-assign\nto: worker-a\ntask: task one\n```",
        )
        .await
        .unwrap();
    env.until("the report", |e| {
        let all = e.rt.assignments("p");
        all.len() == 1 && all[0].status == AssignmentStatus::Reported
    })
    .await;
    env.until("the report to be logged", |_| {
        !named(&log_lines(&run.join("all.jsonl")), "handoff.report").is_empty()
    })
    .await;

    let all = log_lines(&run.join("all.jsonl"));
    let rejected = named(&all, "handoff.rejected")[0];
    assert_eq!(
        (rejected["level"].as_str(), rejected["card"].as_str()),
        (Some("warn"), Some("main"))
    );
    assert_eq!(rejected["data"]["to"], "nobody-here");
    assert!(!rejected["data"]["reason"].as_str().unwrap().is_empty());
    assert!(log_lines(&run.join("errors.jsonl")).contains(rejected));

    let assign = named(&all, "handoff.assign")[0];
    assert_eq!(
        (assign["project"].as_str(), assign["card"].as_str()),
        (Some("p"), Some("main")),
        "the entry is the lead's"
    );
    assert_eq!(
        (
            assign["data"]["to"].as_str(),
            assign["data"]["task"].as_str()
        ),
        (Some("worker-a"), Some("task one"))
    );
    let report = named(&all, "handoff.report")[0];
    assert_eq!(
        (report["card"].as_str(), report["data"]["from"].as_str()),
        (Some("main"), Some("worker-a"))
    );
    assert_eq!(report["data"]["id"], assign["data"]["id"]);
    assert_eq!(report["data"]["status"], "reported");
    assert!(
        run.join("engine").join("p.worker-a.jsonl").is_file(),
        "each card has its own engine file"
    );
}

#[tokio::test]
async fn a_failed_model_call_is_kept_on_the_card_until_its_next_run() {
    let env = env();
    env.project("error");
    env.rt.send("p", "main", "hi").await.unwrap();
    env.runs("main", 1).await;

    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(
        status.state,
        CardState::Idle,
        "the agent is fine; only the model call failed"
    );
    assert!(
        status
            .last_error
            .as_deref()
            .unwrap_or_default()
            .starts_with("404"),
        "{status:?}"
    );
    assert_eq!(
        (status.last_reply, status.detail, status.action),
        (None, None, None)
    );
    let logged = env.texts("main", "model_error");
    assert_eq!(logged.len(), 1);
    assert_eq!(Some(logged[0].as_str()), status.last_error.as_deref());
    assert!(env.rt.any_running("p"), "the agent is still alive");

    env.rt.stop_card("p", "main").await.unwrap();
    assert!(
        env.rt.status("p", "main").unwrap().last_error.is_some(),
        "stopping does not hide the failure"
    );
    env.set_scenario("main", "echo");
    env.rt.send("p", "main", "better").await.unwrap();
    env.runs("main", 2).await;
    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(
        (status.last_error, status.last_reply.as_deref()),
        (None, Some("better"))
    );
}

#[tokio::test]
async fn a_workers_failed_model_call_reaches_the_lead_as_a_failure() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "error");
    env.rt
        .send(
            "p",
            "main",
            "```aic-assign\nto: worker-a\ntask: task one\n```",
        )
        .await
        .unwrap();
    env.until("the assignment to fail", |e| {
        let all = e.rt.assignments("p");
        all.len() == 1 && all[0].status == AssignmentStatus::Failed
    })
    .await;
    env.until("the lead to be told", |e| {
        e.texts("main", "user_message").len() == 2
    })
    .await;

    let told = &env.texts("main", "user_message")[1];
    assert!(told.contains("Worker A"), "says who: {told}");
    assert!(
        told.contains("404"),
        "says why, in the provider's words: {told}"
    );
    assert!(
        !told.contains("```aic-"),
        "and cannot be mistaken for a block: {told}"
    );
    assert_eq!(
        env.state("worker-a"),
        CardState::Idle,
        "the worker's agent did not crash"
    );
    assert!(env.rt.assignments("p")[0].finished_ms.is_some());
}

#[tokio::test]
async fn in_debug_mode_a_failed_model_call_is_in_the_error_file() {
    let (_logs, env, run) = debug_env();
    env.project("error");
    env.rt.send("p", "main", "hi").await.unwrap();
    env.runs("main", 1).await;
    env.until("the failure to be logged", |_| {
        !named(&log_lines(&run.join("errors.jsonl")), "engine.model_error").is_empty()
    })
    .await;

    let errors = log_lines(&run.join("errors.jsonl"));
    let failed = named(&errors, "engine.model_error")[0];
    assert_eq!(
        (
            failed["level"].as_str(),
            failed["project"].as_str(),
            failed["card"].as_str()
        ),
        (Some("error"), Some("p"), Some("main"))
    );
    assert!(failed["data"]["error"].as_str().unwrap().starts_with("404"));
    assert_eq!(failed["data"]["model"], "scenario:error");
    assert!(
        failed["msg"].as_str().unwrap().contains("404"),
        "the sentence states the fact: {}",
        failed["msg"]
    );

    let all = log_lines(&run.join("all.jsonl"));
    let states = named(&all, "card.state");
    assert!(
        states.iter().all(|l| l["msg"]
            .as_str()
            .unwrap()
            .contains(l["data"]["state"].as_str().unwrap())),
        "each sentence names the state"
    );
    assert!(named(&all, "engine.launch")[0]["msg"]
        .as_str()
        .unwrap()
        .contains("fake-pi"));
}

/// The session IDs the engine of `card` was launched with, in order.
fn launched_sessions(run: &Path, card: &str) -> Vec<String> {
    named(&log_lines(&run.join("all.jsonl")), "engine.launch")
        .iter()
        .filter(|line| line["card"] == card)
        .map(|line| {
            let args = line["data"]["args"].as_array().unwrap();
            let flag = args
                .iter()
                .position(|arg| arg == "--session-id")
                .expect("the engine is given a session ID");
            args[flag + 1].as_str().unwrap().to_string()
        })
        .collect()
}

#[tokio::test]
async fn a_new_session_stops_the_card_clears_its_chat_and_keeps_its_files() {
    let (_logs, env, run) = debug_env();
    env.project("echo");
    env.store
        .write_card_file("p", "main", CardFile::Notes, "kept notes")
        .unwrap();
    env.store
        .write_card_file("p", "main", CardFile::NotesDetail, "kept detail")
        .unwrap();
    env.store
        .write_card_file("p", "main", CardFile::Plan, "- [x] kept step\n")
        .unwrap();
    let script = env.store.card_dir("p", "main").join("scripts").join("keep");
    std::fs::create_dir_all(&script).unwrap();
    std::fs::write(
        script.join("SKILL.md"),
        "---\nname: keep\ndescription: Kept on disk\n---\n",
    )
    .unwrap();

    // A run gives the card a chat, a last reply and a session of its own.
    env.rt.send("p", "main", "first").await.unwrap();
    env.runs("main", 1).await;
    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(status.last_reply.as_deref(), Some("first"));
    assert_eq!(launched_sessions(&run, "main"), ["main".to_string()]);

    // On an idle card, a new session starts a new session ID and clears the reply.
    env.rt.new_session("p", "main").await.unwrap();
    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(status.state, CardState::Idle);
    assert_eq!((status.last_reply, status.last_error), (None, None));
    assert_eq!(
        launched_sessions(&run, "main"),
        ["main".to_string(), "main-1".to_string()],
        "a fresh session is a new session ID"
    );
    let states: Vec<String> = env
        .of_type("main", "state")
        .iter()
        .map(|e| e["state"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        states,
        ["idle", "running", "idle", "stopped", "idle"],
        "the new session logs its state"
    );

    // The card's notes, detailed notes, plan and scripts stay on disk.
    assert_eq!(
        env.rt
            .card_file("p", "main", CardFile::Notes)
            .await
            .unwrap(),
        "kept notes"
    );
    assert_eq!(
        env.rt
            .card_file("p", "main", CardFile::NotesDetail)
            .await
            .unwrap(),
        "kept detail"
    );
    assert_eq!(
        env.rt.card_file("p", "main", CardFile::Plan).await.unwrap(),
        "- [x] kept step\n"
    );
    let scripts = env.rt.scripts("p", "main").await.unwrap();
    assert_eq!(
        (scripts[0].name.as_str(), scripts[0].shared),
        ("keep", false)
    );

    // On a running card, a new session stops it first, then starts fresh.
    env.set_scenario("main", "wait");
    env.rt.restart_card("p", "main").await.unwrap();
    env.rt.send("p", "main", "second").await.unwrap();
    env.until("the run to be going", |e| {
        e.state("main") == CardState::Running
    })
    .await;
    env.rt.new_session("p", "main").await.unwrap();
    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(status.state, CardState::Idle);
    assert_eq!(status.last_reply, None, "the stopped run left no reply");
    assert_eq!(
        launched_sessions(&run, "main"),
        [
            "main".to_string(),
            "main-1".to_string(),
            "main-1".to_string(),
            "main-2".to_string()
        ],
        "restart keeps the session, then new_session starts a new one"
    );
    let states: Vec<String> = env
        .of_type("main", "state")
        .iter()
        .map(|e| e["state"].as_str().unwrap().to_string())
        .collect();
    assert!(
        in_order(&states, &["running", "stopped", "idle"]),
        "a running card is stopped before the fresh session: {states:?}"
    );
}

#[tokio::test]
async fn an_assign_block_starts_a_fresh_worker_session_unless_it_says_continue() {
    let (_logs, env, run) = debug_env();
    env.project("echo");
    env.worker("Worker A", "echo");

    let reported = |count| {
        env.rt
            .assignments("p")
            .iter()
            .filter(|a| a.status == AssignmentStatus::Reported)
            .count()
            == count
    };

    // An assign block without a session key is fresh: the worker's chat starts
    // over, on a new session ID.
    env.rt
        .send("p", "main", "```aic-assign\nto: worker-a\ntask: one\n```")
        .await
        .unwrap();
    env.until("the first report", |_| reported(1)).await;
    assert_eq!(
        launched_sessions(&run, "worker-a"),
        ["worker-a-1".to_string()],
        "fresh is the default"
    );

    // session: continue keeps the session the worker just used.
    env.rt
        .send(
            "p",
            "main",
            "```aic-assign\nto: worker-a\nsession: continue\ntask: two\n```",
        )
        .await
        .unwrap();
    env.until("the second report", |_| reported(2)).await;
    assert_eq!(
        launched_sessions(&run, "worker-a"),
        ["worker-a-1".to_string()],
        "continue does not reset the session"
    );

    // session: fresh starts yet another one.
    env.rt
        .send(
            "p",
            "main",
            "```aic-assign\nto: worker-a\nsession: fresh\ntask: three\n```",
        )
        .await
        .unwrap();
    env.until("the third report", |_| reported(3)).await;
    assert_eq!(
        launched_sessions(&run, "worker-a"),
        ["worker-a-1".to_string(), "worker-a-2".to_string()],
        "fresh resets the session"
    );
}
