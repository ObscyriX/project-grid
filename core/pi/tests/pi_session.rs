use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use aic_agent::{
    AgentProcessIdentity, AgentProcessLifecycle, AgentProcessOwner, EngineProcess, PreparedProcess,
    ProcessAttachment,
};
use aic_pi::{
    build_command, EventKind, LaunchCommand, PiError, PiSession, SessionEvent, SessionSpec,
};
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

/*
Prompt session contract fixed by these tests:

#[derive(Debug, Clone)]
pub struct SessionSpec {
    pub pi_command: Vec<String>,
    pub working_dir: PathBuf,
    pub session_id: String,
    pub session_dir: PathBuf,
    pub model: Option<String>,
    pub tools: Option<Vec<String>>,
    pub thinking: Option<String>,
    pub system_prompt_file: Option<PathBuf>,
    pub skill_dirs: Vec<PathBuf>,
    pub env: Vec<(String, String)>,
}

`build_command` emits `--append-system-prompt` for `system_prompt_file`.
`PiSession` receives the resulting `LaunchCommand`; no session-level replacement
flag exists.

Running session contract:

pub async fn PiSession::start(
    cmd: LaunchCommand,
    process_owner: Option<AgentProcessOwner>,
    process_lifecycle: Option<Arc<dyn AgentProcessLifecycle>>,
) -> Result<(PiSession, UnboundedReceiver<SessionEvent>), PiError>;

pub enum EventKind {
    ...,
    ProcessTrackingFailed { text: String },
}

Normal exit calls `engine_ended` once. After grace, stop calls
`force_stop_tree`; the test lifecycle terminates only the child it attached.
*/

const WAIT: Duration = Duration::from_secs(10);

const BASIC_TYPES: [&str; 13] = [
    "agent_start",
    "turn_start",
    "message_start",
    "message_end",
    "message_start",
    "message_update",
    "message_update",
    "message_update",
    "message_update",
    "message_end",
    "turn_end",
    "agent_end",
    "agent_settled",
];

type Events = UnboundedReceiver<SessionEvent>;

#[derive(Debug, Default)]
struct RecordingLifecycle {
    prepared: AtomicUsize,
    attached: AtomicUsize,
    ended: AtomicUsize,
    forced: AtomicUsize,
    fail_attach: bool,
}

#[async_trait::async_trait]
impl AgentProcessLifecycle for RecordingLifecycle {
    fn prepare(&self, _command: &mut tokio::process::Command) -> PreparedProcess {
        self.prepared.fetch_add(1, Ordering::SeqCst);
        PreparedProcess(Box::new(()))
    }

    fn attach(
        &self,
        child: &tokio::process::Child,
        _prepared: PreparedProcess,
        owner: AgentProcessOwner,
    ) -> ProcessAttachment {
        self.attached.fetch_add(1, Ordering::SeqCst);
        let engine = EngineProcess {
            identity: AgentProcessIdentity {
                pid: child.id().expect("child has a pid"),
                started_ms: 1,
            },
            owner,
            tracking: !self.fail_attach,
        };
        ProcessAttachment {
            engine,
            tracking_error: self
                .fail_attach
                .then(|| "stand-in tracking attach failed".to_string()),
        }
    }

    fn engine_ended(&self, _engine: &EngineProcess) {
        self.ended.fetch_add(1, Ordering::SeqCst);
    }

    async fn force_stop_tree(&self, engine: &EngineProcess) -> Result<(), String> {
        self.forced.fetch_add(1, Ordering::SeqCst);
        kill_test_pid(engine.identity.pid)
    }
}

fn kill_test_pid(pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    let result = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .status();
    #[cfg(unix)]
    let result = Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status();
    result
        .map_err(|error| error.to_string())
        .and_then(|status| {
            status
                .success()
                .then_some(())
                .ok_or_else(|| format!("kill exited with {status}"))
        })
}

fn process_owner() -> AgentProcessOwner {
    AgentProcessOwner {
        project_id: "project-a".into(),
        card_id: "card-a".into(),
    }
}

fn has_standalone_pi(text: &str) -> bool {
    text.split(|character: char| !character.is_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("pi"))
}

fn fake(scenario: &str) -> LaunchCommand {
    let dir = std::env::temp_dir();
    let spec = SessionSpec {
        pi_command: vec![env!("CARGO_BIN_EXE_fake-pi").to_string()],
        working_dir: dir.clone(),
        session_id: "t1".to_string(),
        session_dir: dir,
        model: None,
        tools: None,
        thinking: None,
        system_prompt_file: None,
        skill_dirs: Vec::new(),
        env: vec![("FAKE_PI_SCENARIO".to_string(), scenario.to_string())],
    };
    build_command(&spec).expect("a valid spec")
}

async fn start(scenario: &str) -> (PiSession, Events) {
    PiSession::start(fake(scenario), None, None)
        .await
        .expect("fake-pi should start")
}

async fn next(events: &mut Events) -> SessionEvent {
    timeout(WAIT, events.recv())
        .await
        .expect("timed out waiting for an event")
        .expect("the event stream closed early")
}

async fn until(events: &mut Events, stop: impl Fn(&SessionEvent) -> bool) -> Vec<SessionEvent> {
    let mut out = Vec::new();
    loop {
        let event = next(events).await;
        let done = stop(&event);
        out.push(event);
        if done {
            return out;
        }
    }
}

async fn until_settled(events: &mut Events) -> Vec<SessionEvent> {
    until(events, |e| pi_type(e) == Some("agent_settled")).await
}

async fn is_closed(events: &mut Events) -> bool {
    matches!(timeout(WAIT, events.recv()).await, Ok(None))
}

fn pi(event: &SessionEvent) -> Option<&Value> {
    match &event.kind {
        EventKind::Pi(record) => Some(record),
        _ => None,
    }
}

fn pi_type(event: &SessionEvent) -> Option<&str> {
    pi(event).and_then(|record| record["type"].as_str())
}

fn is_exit(event: &SessionEvent) -> bool {
    matches!(event.kind, EventKind::Exited { .. })
}

fn in_order(have: &[&str], want: &[&str]) -> bool {
    let mut rest = have.iter();
    want.iter().all(|w| rest.any(|h| h == w))
}

fn assert_numbered_from_one(events: &[SessionEvent]) {
    let seqs: Vec<u64> = events.iter().map(|e| e.seq).collect();
    let want: Vec<u64> = (1..=events.len() as u64).collect();
    assert_eq!(seqs, want);
}

#[tokio::test]
async fn basic_run_gives_numbered_events_in_pi_order() {
    let (session, mut events) = start("basic").await;

    let data = session
        .prompt("Hi")
        .await
        .expect("prompt accepted")
        .expect("prompt response data");
    assert_eq!(data["disposition"], "started");

    let run = until_settled(&mut events).await;
    let types: Vec<&str> = run.iter().filter_map(pi_type).collect();
    assert_eq!(types, BASIC_TYPES);
    assert_eq!(types.len(), run.len(), "every event is a Pi record");
    assert_numbered_from_one(&run);
    assert!(run.iter().all(|e| e.at_ms > 1_600_000_000_000));

    assert_eq!(session.stop(WAIT).await, Ok(Some(0)));
    let last = next(&mut events).await;
    assert!(matches!(last.kind, EventKind::Exited { code: Some(0), .. }));
    assert_eq!(last.seq, run.len() as u64 + 1);
    assert!(is_closed(&mut events).await);
}

#[tokio::test]
async fn two_commands_waiting_at_once_each_get_their_own_response() {
    let (session, _events) = start("basic").await;

    let (state, models) = tokio::join!(
        session.send(json!({"type": "get_state"}), WAIT),
        session.send(json!({"type": "get_available_models"}), WAIT),
    );
    let state = state.expect("get_state accepted").expect("state data");
    let models = models.expect("models accepted").expect("models data");
    assert_eq!(state["isStreaming"], false);
    assert_eq!(models["models"].as_array().map(|m| m.len()), Some(2));

    session.stop(WAIT).await.unwrap();
}

#[tokio::test]
async fn responses_are_not_events() {
    let (session, mut events) = start("basic").await;
    session
        .send(json!({"type": "get_state"}), WAIT)
        .await
        .unwrap();
    session.prompt("Hi").await.unwrap();

    let run = until_settled(&mut events).await;
    assert!(run.iter().all(|e| pi_type(e) != Some("response")));
    assert_numbered_from_one(&run);

    session.stop(WAIT).await.unwrap();
}

#[tokio::test]
async fn rejected_command_gives_command_rejected() {
    let (session, _events) = start("basic").await;

    let err = session
        .send(json!({"type": "no_such_command"}), WAIT)
        .await
        .unwrap_err();
    assert!(matches!(err, PiError::CommandRejected(ref text) if !text.is_empty()));

    assert!(session
        .send(json!({"type": "get_state"}), WAIT)
        .await
        .is_ok());
    session.stop(WAIT).await.unwrap();
}

#[tokio::test]
async fn unanswered_command_times_out_and_stop_kills_a_stuck_process() {
    let (session, mut events) = start("silent").await;

    let err = session
        .send(json!({"type": "get_state"}), Duration::from_millis(300))
        .await
        .unwrap_err();
    assert_eq!(err, PiError::Timeout);

    assert_eq!(session.stop(Duration::from_millis(500)).await, Ok(None));
    until(&mut events, is_exit).await;
    assert!(is_closed(&mut events).await);
}

#[tokio::test]
async fn process_lifecycle_prepares_attaches_and_notices_an_orderly_end() {
    let lifecycle = Arc::new(RecordingLifecycle::default());
    let (session, mut events) = PiSession::start(
        fake("basic"),
        Some(process_owner()),
        Some(lifecycle.clone()),
    )
    .await
    .expect("fake-pi should start");

    session.prompt("Hi").await.expect("prompt accepted");
    until_settled(&mut events).await;
    assert_eq!(session.stop(WAIT).await, Ok(Some(0)));
    assert_eq!(lifecycle.prepared.load(Ordering::SeqCst), 1);
    assert_eq!(lifecycle.attached.load(Ordering::SeqCst), 1);
    assert_eq!(lifecycle.forced.load(Ordering::SeqCst), 0);
    assert_eq!(lifecycle.ended.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn attach_failure_reports_tracking_failed_but_the_session_stays_usable() {
    let lifecycle = Arc::new(RecordingLifecycle {
        fail_attach: true,
        ..RecordingLifecycle::default()
    });
    let (session, mut events) =
        PiSession::start(fake("basic"), Some(process_owner()), Some(lifecycle))
            .await
            .expect("attach failure does not fail start");

    let first = next(&mut events).await;
    assert!(
        matches!(first.kind, EventKind::ProcessTrackingFailed { ref text } if text.contains("tracking"))
    );
    session
        .prompt("still works")
        .await
        .expect("prompt accepted");
    let run = until_settled(&mut events).await;
    assert!(run
        .iter()
        .any(|event| pi_type(event) == Some("agent_settled")));
    session.stop(WAIT).await.unwrap();
}

#[tokio::test]
async fn stop_after_grace_uses_the_lifecycle_whole_tree_stop() {
    let lifecycle = Arc::new(RecordingLifecycle::default());
    let (session, mut events) = PiSession::start(
        fake("silent"),
        Some(process_owner()),
        Some(lifecycle.clone()),
    )
    .await
    .expect("fake-pi should start");

    assert_eq!(
        session.stop(Duration::from_millis(100)).await,
        Ok(None),
        "forced stop reports no exit code"
    );
    assert_eq!(lifecycle.forced.load(Ordering::SeqCst), 1);
    assert_eq!(lifecycle.ended.load(Ordering::SeqCst), 1);
    assert!(until(&mut events, is_exit)
        .await
        .last()
        .is_some_and(is_exit));
}

#[tokio::test]
async fn abort_ends_a_slow_run() {
    let (session, mut events) = start("slow").await;
    session.prompt("Hi").await.unwrap();
    until(&mut events, |e| pi_type(e) == Some("message_update")).await;

    session.abort().await.expect("abort accepted");

    let rest = until_settled(&mut events).await;
    assert_eq!(pi(rest.last().unwrap()).unwrap()["aborted"], true);
    let updates = rest
        .iter()
        .filter(|e| pi_type(e) == Some("message_update"))
        .count();
    assert!(updates < 50, "the run should have stopped part-way");

    session.stop(WAIT).await.unwrap();
}

#[tokio::test]
async fn garbage_gives_one_bad_record_and_loses_nothing() {
    let (session, mut events) = start("garbage").await;
    session.prompt("Hi").await.unwrap();

    let run = until_settled(&mut events).await;
    let bad = run
        .iter()
        .filter(|e| matches!(e.kind, EventKind::BadRecord(_)))
        .count();
    assert_eq!(bad, 1);

    let types: Vec<&str> = run.iter().filter_map(pi_type).collect();
    assert!(in_order(&types, &BASIC_TYPES));
    assert_eq!(
        types.len(),
        BASIC_TYPES.len() + 2,
        "the two odd but valid records arrive too"
    );
    assert!(run.iter().any(|e| pi(e)
        .map(|record| record.to_string().contains('\u{2028}'))
        .unwrap_or(false)));
    assert_numbered_from_one(&run);

    session.stop(WAIT).await.unwrap();
}

#[tokio::test]
async fn big_record_arrives_whole() {
    let (session, mut events) = start("big").await;
    session.prompt("Hi").await.unwrap();

    let run = until_settled(&mut events).await;
    let long = run.iter().any(|e| {
        pi(e)
            .and_then(|record| record["assistantMessageEvent"]["delta"].as_str())
            .map(|delta| delta.chars().count() == 200_000)
            .unwrap_or(false)
    });
    assert!(long, "a text delta of 200,000 characters");

    session.stop(WAIT).await.unwrap();
}

#[tokio::test]
async fn crash_ends_waiting_commands_and_reports_the_exit() {
    let (session, mut events) = start("crash").await;
    session.prompt("Hi").await.expect("prompt accepted");

    let err = session
        .send(json!({"type": "get_state"}), WAIT)
        .await
        .unwrap_err();
    assert_eq!(err, PiError::SessionEnded);

    let run = until(&mut events, is_exit).await;
    match &run.last().unwrap().kind {
        EventKind::Exited { code, stderr_tail } => {
            assert_eq!(*code, Some(3));
            assert!(stderr_tail.contains("simulated crash"));
            assert!(stderr_tail.to_ascii_lowercase().contains("engine"));
            assert!(!has_standalone_pi(stderr_tail));
        }
        other => panic!("expected Exited, got {other:?}"),
    }
    assert_numbered_from_one(&run);
    assert!(is_closed(&mut events).await);

    let err = session
        .send(json!({"type": "get_state"}), WAIT)
        .await
        .unwrap_err();
    assert_eq!(err, PiError::SessionEnded);
    assert_eq!(session.stop(WAIT).await, Ok(Some(3)));
}

#[tokio::test]
async fn stop_on_an_idle_session_returns_zero() {
    let (session, mut events) = start("basic").await;

    assert_eq!(session.stop(WAIT).await, Ok(Some(0)));
    let last = next(&mut events).await;
    assert!(matches!(last.kind, EventKind::Exited { code: Some(0), .. }));
    assert_eq!(last.seq, 1);
    assert!(is_closed(&mut events).await);
}

#[tokio::test]
async fn a_program_that_does_not_exist_gives_start_failed() {
    let cmd = LaunchCommand {
        program: "no-such-program-aic-test".to_string(),
        args: Vec::new(),
        cwd: std::env::temp_dir(),
        env: Vec::new(),
    };
    assert!(matches!(
        PiSession::start(cmd, None, None).await,
        Err(PiError::StartFailed(_))
    ));
}
