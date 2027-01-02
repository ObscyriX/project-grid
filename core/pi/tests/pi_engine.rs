use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aic_agent::{
    Agent, AgentError, AgentEvent, AgentProcessIdentity, AgentProcessLifecycle, AgentProcessOwner,
    AgentSpec, AgentTap, Engine, EngineProcess, PreparedProcess, ProcessAttachment, TapKind,
};
use aic_pi::PiEngine;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

/*
Engine prompt contract fixed by these tests:

#[derive(Debug, Clone, Default)]
pub struct AgentSpec {
    pub engine_command: Vec<String>,
    pub working_dir: PathBuf,
    pub session_id: String,
    pub session_dir: PathBuf,
    pub model: Option<String>,
    pub tools: Option<Vec<String>>,
    pub thinking: Option<String>,
    pub system_prompt_file: Option<PathBuf>,
    pub skill_dirs: Vec<PathBuf>,
    pub env: Vec<(String, String)>,
    pub wrapper: Option<Arc<dyn CommandWrapper>>,
    pub tap: Option<Arc<dyn AgentTap>>,
    pub process_owner: Option<AgentProcessOwner>,
    pub process_lifecycle: Option<Arc<dyn AgentProcessLifecycle>>,
}

There is no prompt-replacement member. `PiEngine::start(&AgentSpec)` copies the
spec into `SessionSpec`; `build_command` emits `--append-system-prompt`.
`ProcessTrackingFailed` is translated without stopping the engine. Local callers
supply the owner/lifecycle pair; a remote wrapped spec supplies neither.
*/

const WAIT: Duration = Duration::from_secs(15);

type Events = UnboundedReceiver<AgentEvent>;

#[derive(Debug, Default)]
struct RecordingLifecycle {
    prepared: AtomicUsize,
    attached: AtomicUsize,
    ended: AtomicUsize,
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
        ProcessAttachment {
            engine: EngineProcess {
                identity: AgentProcessIdentity {
                    pid: child.id().expect("child pid"),
                    started_ms: 1,
                },
                owner,
                tracking: !self.fail_attach,
            },
            tracking_error: self
                .fail_attach
                .then(|| "tracking attach failed in stand-in".to_string()),
        }
    }

    fn engine_ended(&self, _engine: &EngineProcess) {
        self.ended.fetch_add(1, Ordering::SeqCst);
    }

    async fn force_stop_tree(&self, _engine: &EngineProcess) -> Result<(), String> {
        Err("force stop is not expected in this test".into())
    }
}

fn owner() -> AgentProcessOwner {
    AgentProcessOwner {
        project_id: "project-a".into(),
        card_id: "card-a".into(),
    }
}

fn spec(scenario: &str) -> AgentSpec {
    AgentSpec {
        engine_command: vec![env!("CARGO_BIN_EXE_fake-pi").to_string()],
        working_dir: std::env::temp_dir(),
        session_id: "t1".to_string(),
        session_dir: std::env::temp_dir(),
        env: vec![("FAKE_PI_SCENARIO".to_string(), scenario.to_string())],
        ..AgentSpec::default()
    }
}

async fn start(scenario: &str) -> (Box<dyn Agent>, Events) {
    PiEngine
        .start(spec(scenario))
        .await
        .expect("fake-pi should start")
}

async fn next(events: &mut Events) -> AgentEvent {
    timeout(WAIT, events.recv())
        .await
        .expect("timed out waiting for an event")
        .expect("the event stream closed early")
}

async fn until(events: &mut Events, stop: impl Fn(&AgentEvent) -> bool) -> Vec<AgentEvent> {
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

fn settled(event: &AgentEvent) -> bool {
    matches!(event, AgentEvent::RunSettled { .. })
}

#[tokio::test]
async fn engine_is_called_pi() {
    assert_eq!(PiEngine.name(), "pi");
}

#[tokio::test]
async fn engine_start_appends_the_given_prompt_file() {
    let tap = Arc::new(Tap::default());
    let mut spec = spec("basic");
    spec.system_prompt_file = Some(std::path::PathBuf::from("grid-prompt.md"));
    spec.tap = Some(tap.clone());

    let (agent, _events) = PiEngine.start(spec).await.expect("fake-pi should start");
    let seen = tap.0.lock().unwrap().clone();
    let launch: serde_json::Value = seen
        .iter()
        .find(|(kind, _)| *kind == TapKind::Launch)
        .map(|(_, text)| serde_json::from_str(text).unwrap())
        .expect("launch record");
    let args: Vec<&str> = launch["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|arg| arg.as_str().unwrap())
        .collect();
    assert!(args
        .windows(2)
        .any(|pair| pair == ["--append-system-prompt", "grid-prompt.md"]));
    assert!(!args.contains(&"--system-prompt"));
    agent.stop(WAIT).await;
}

#[tokio::test]
async fn local_engine_passes_process_owner_and_lifecycle_to_the_session() {
    let lifecycle = Arc::new(RecordingLifecycle::default());
    let mut spec = spec("basic");
    spec.process_owner = Some(owner());
    spec.process_lifecycle = Some(lifecycle.clone());

    let (agent, _events) = PiEngine.start(spec).await.expect("engine starts");
    agent.stop(WAIT).await;
    assert_eq!(lifecycle.prepared.load(Ordering::SeqCst), 1);
    assert_eq!(lifecycle.attached.load(Ordering::SeqCst), 1);
    assert_eq!(lifecycle.ended.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn attach_failure_becomes_a_neutral_nonterminal_event() {
    let lifecycle = Arc::new(RecordingLifecycle {
        fail_attach: true,
        ..RecordingLifecycle::default()
    });
    let mut spec = spec("basic");
    spec.process_owner = Some(owner());
    spec.process_lifecycle = Some(lifecycle);
    let (agent, mut events) = PiEngine.start(spec).await.expect("engine still starts");

    let failure = next(&mut events).await;
    assert!(
        matches!(failure, AgentEvent::ProcessTrackingFailed { ref text } if text.contains("tracking"))
    );
    agent
        .send("still works")
        .await
        .expect("engine stays usable");
    assert!(until(&mut events, settled)
        .await
        .iter()
        .any(|event| settled(event)));
    agent.stop(WAIT).await;
}

#[tokio::test]
async fn basic_run_in_the_tools_own_events() {
    let (agent, mut events) = start("basic").await;
    agent.send("Hi").await.expect("message accepted");

    assert_eq!(
        until(&mut events, settled).await,
        [
            AgentEvent::RunStarted,
            AgentEvent::UserMessage { text: "Hi".into() },
            AgentEvent::TextDelta {
                text: "Hello ".into()
            },
            AgentEvent::TextDelta {
                text: "from fake engine".into()
            },
            AgentEvent::AssistantMessage {
                text: "Hello from fake engine".into()
            },
            AgentEvent::Usage {
                input_tokens: 100,
                output_tokens: 5,
                cost: 0.0
            },
            AgentEvent::RunSettled { aborted: false },
        ]
    );

    assert_eq!(agent.stop(WAIT).await, Some(0));
    assert!(matches!(
        next(&mut events).await,
        AgentEvent::Exited { code: Some(0), .. }
    ));
    assert!(matches!(timeout(WAIT, events.recv()).await, Ok(None)));
}

#[tokio::test]
async fn tool_run_reports_the_tool_then_the_reply() {
    let (agent, mut events) = start("tool").await;
    agent.send("Hi").await.unwrap();
    let run = until(&mut events, settled).await;

    let pos = |want: fn(&AgentEvent) -> bool| run.iter().position(want).expect("event present");
    let started = pos(
        |e| matches!(e, AgentEvent::ToolStarted { call_id, name, .. } if call_id == "call_1" && name == "bash"),
    );
    let output =
        pos(|e| matches!(e, AgentEvent::ToolOutput { call_id, .. } if call_id == "call_1"));
    let finished = pos(
        |e| matches!(e, AgentEvent::ToolFinished { call_id, is_error: false, text, .. } if call_id == "call_1" && text == "hi\n"),
    );
    let reply = pos(|e| matches!(e, AgentEvent::AssistantMessage { text } if text == "Done."));
    assert!(started < output && output < finished && finished < reply);

    let replies = run
        .iter()
        .filter(|e| matches!(e, AgentEvent::AssistantMessage { .. }))
        .count();
    assert_eq!(
        replies, 1,
        "a reply with no text is not reported as a message"
    );
    agent.stop(WAIT).await;
}

#[tokio::test]
async fn models_can_be_listed_and_set() {
    let (agent, _events) = start("basic").await;
    let models = agent.models().await.expect("model list");
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["fake-small", "fake-large"]);
    assert!(models
        .iter()
        .all(|m| m.provider == "fake" && !m.name.is_empty()));

    assert_eq!(agent.set_model("fake", "fake-large").await, Ok(()));
    assert!(matches!(
        agent.set_model("fake", "nope").await,
        Err(AgentError::Rejected(_))
    ));
    agent.stop(WAIT).await;
}

#[tokio::test]
async fn thinking_levels_can_be_set_and_unknown_ones_are_rejected() {
    let (agent, _events) = start("basic").await;
    assert_eq!(agent.set_thinking("high").await, Ok(()));
    assert!(matches!(
        agent.set_thinking("extreme").await,
        Err(AgentError::Rejected(_))
    ));
    agent.stop(WAIT).await;
}

#[tokio::test]
async fn abort_settles_the_run_as_aborted() {
    let (agent, mut events) = start("slow").await;
    agent.send("Hi").await.unwrap();
    until(&mut events, |e| matches!(e, AgentEvent::TextDelta { .. })).await;
    agent.abort().await.expect("abort accepted");
    let rest = until(&mut events, settled).await;
    assert_eq!(rest.last(), Some(&AgentEvent::RunSettled { aborted: true }));
    agent.stop(WAIT).await;
}

#[tokio::test]
async fn aborting_clears_a_queued_follow_up_before_aborting() {
    let tap = Arc::new(Tap::default());
    let mut s = spec("slow");
    s.tap = Some(tap.clone());
    let (agent, mut events) = PiEngine.start(s).await.expect("fake-pi should start");
    agent.send("first").await.unwrap();
    until(&mut events, |e| matches!(e, AgentEvent::TextDelta { .. })).await;
    agent.send("second").await.expect("queued, not refused");
    agent.abort().await.expect("abort accepted");
    let rest = until(&mut events, settled).await;
    assert_eq!(rest.last(), Some(&AgentEvent::RunSettled { aborted: true }));
    assert!(
        !rest
            .iter()
            .any(|e| matches!(e, AgentEvent::UserMessage { text } if text == "second")),
        "the queued follow-up should not run: {rest:?}"
    );

    let seen = tap.0.lock().unwrap().clone();
    let sent: Vec<serde_json::Value> = seen
        .iter()
        .filter(|(kind, _)| *kind == TapKind::ToEngine)
        .map(|(_, text)| serde_json::from_str(text).expect("a command is JSON"))
        .collect();
    let clear = sent
        .iter()
        .position(|r| r["type"] == "clear_queue")
        .expect("clear_queue is sent");
    let abort = sent
        .iter()
        .position(|r| r["type"] == "abort")
        .expect("abort is sent");
    assert!(clear < abort, "clear_queue comes before abort: {sent:?}");
    agent.stop(WAIT).await;
}

#[tokio::test]
async fn a_message_sent_during_a_run_is_handled_after_it() {
    let (agent, mut events) = start("echo").await;
    agent.send("first").await.unwrap();
    agent.send("second").await.expect("queued, not refused");

    let run = until(&mut events, settled).await;
    let replies: Vec<&str> = run
        .iter()
        .filter_map(|e| match e {
            AgentEvent::AssistantMessage { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(replies, ["first", "second"]);
    assert_eq!(run.iter().filter(|e| settled(e)).count(), 1);
    agent.stop(WAIT).await;
}

#[tokio::test]
async fn crash_ends_with_exited_and_later_calls_fail() {
    let (agent, mut events) = start("crash").await;
    agent.send("Hi").await.unwrap();
    let run = until(&mut events, |e| matches!(e, AgentEvent::Exited { .. })).await;
    match run.last().unwrap() {
        AgentEvent::Exited { code, detail } => {
            assert_eq!(*code, Some(3));
            assert!(detail.contains("simulated crash"));
        }
        _ => unreachable!(),
    }
    assert_eq!(agent.send("again").await, Err(AgentError::Ended));
    assert_eq!(agent.stop(WAIT).await, Some(3));
}

#[derive(Debug)]
struct PassThrough {
    seen: std::sync::Mutex<Option<(String, Vec<String>, String, Vec<(String, String)>)>>,
}

impl aic_agent::CommandWrapper for PassThrough {
    fn wrap(
        &self,
        program: &str,
        args: &[String],
        cwd: &str,
        env: &[(String, String)],
    ) -> Result<(String, Vec<String>), String> {
        *self.seen.lock().unwrap() = Some((
            program.to_string(),
            args.to_vec(),
            cwd.to_string(),
            env.to_vec(),
        ));
        Ok((program.to_string(), args.to_vec()))
    }
}

#[tokio::test]
async fn a_remote_wrapped_engine_does_not_attach_local_process_tracking() {
    let wrapper = Arc::new(PassThrough {
        seen: Mutex::new(None),
    });
    let lifecycle = Arc::new(RecordingLifecycle::default());
    let mut remote = spec("basic");
    remote.wrapper = Some(wrapper);
    remote.process_owner = Some(owner());
    remote.process_lifecycle = Some(lifecycle.clone());

    let (agent, _events) = PiEngine
        .start(remote)
        .await
        .expect("remote wrapped engine starts");
    agent.stop(WAIT).await;
    assert_eq!(lifecycle.prepared.load(Ordering::SeqCst), 0);
    assert_eq!(lifecycle.attached.load(Ordering::SeqCst), 0);
    assert_eq!(lifecycle.ended.load(Ordering::SeqCst), 0);
}

#[derive(Debug)]
struct Refuses;

impl aic_agent::CommandWrapper for Refuses {
    fn wrap(
        &self,
        _: &str,
        _: &[String],
        _: &str,
        _: &[(String, String)],
    ) -> Result<(String, Vec<String>), String> {
        Err("cannot reach the device".to_string())
    }
}

#[tokio::test]
async fn a_wrapper_decides_what_is_started() {
    let wrapper = std::sync::Arc::new(PassThrough {
        seen: std::sync::Mutex::new(None),
    });
    let mut wrapped = spec("basic");
    wrapped.env = vec![("REMOTE_ONLY".to_string(), "1".to_string())];
    wrapped.model = Some("scenario:echo".to_string());
    wrapped.working_dir = std::path::PathBuf::from("/remote/work");
    wrapped.wrapper = Some(wrapper.clone());

    let (agent, mut events) = PiEngine
        .start(wrapped)
        .await
        .expect("starts through the wrapper");
    agent.send("through the wrapper").await.unwrap();
    let run = until(&mut events, settled).await;
    assert!(run.contains(&AgentEvent::AssistantMessage {
        text: "through the wrapper".into()
    }));
    agent.stop(WAIT).await;

    let (program, args, cwd, env) = wrapper
        .seen
        .lock()
        .unwrap()
        .clone()
        .expect("wrapper was called");
    assert_eq!(program, env!("CARGO_BIN_EXE_fake-pi"));
    assert!(args.starts_with(&["--mode".to_string(), "rpc".to_string()]));
    assert_eq!(cwd, "/remote/work");
    assert_eq!(env, [("REMOTE_ONLY".to_string(), "1".to_string())]);

    let mut refused = spec("basic");
    refused.wrapper = Some(std::sync::Arc::new(Refuses));
    assert!(matches!(
        PiEngine.start(refused).await,
        Err(AgentError::Invalid(_))
    ));
}

#[tokio::test]
async fn bad_specs_and_missing_programs_are_reported() {
    let mut bad_id = spec("basic");
    bad_id.session_id = "has space".into();
    assert!(matches!(
        PiEngine.start(bad_id).await,
        Err(AgentError::Invalid(_))
    ));

    let mut missing = spec("basic");
    missing.engine_command = vec!["no-such-program-aic-test".into()];
    assert!(matches!(
        PiEngine.start(missing).await,
        Err(AgentError::StartFailed(_))
    ));
}

#[derive(Debug, Default)]
struct Tap(Mutex<Vec<(TapKind, String)>>);

impl AgentTap for Tap {
    fn record(&self, kind: TapKind, text: &str) {
        self.0.lock().unwrap().push((kind, text.to_string()));
    }
}

#[tokio::test]
async fn a_tap_sees_the_command_and_every_record_both_ways() {
    let tap = Arc::new(Tap::default());
    let mut spec = spec("echo");
    spec.env
        .push(("AIC_TEST_SECRET".to_string(), "s3cr3t-value".to_string()));
    spec.tap = Some(tap.clone());
    let (agent, mut events) = PiEngine.start(spec).await.expect("fake-pi should start");

    let launched = tap.0.lock().unwrap().clone();
    assert_eq!(
        launched.first().map(|l| l.0),
        Some(TapKind::Launch),
        "the command is shown before anything else"
    );
    let launch: serde_json::Value = serde_json::from_str(&launched[0].1).expect("launch is JSON");
    assert!(launch["program"].as_str().unwrap().contains("fake-pi"));
    let args: Vec<&str> = launch["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    assert!(
        args.windows(2).any(|w| w == ["--mode", "rpc"]),
        "got {args:?}"
    );
    assert!(launch["cwd"].is_string());
    assert_eq!(
        launch["env_names"],
        serde_json::json!(["FAKE_PI_SCENARIO", "AIC_TEST_SECRET"])
    );
    assert!(
        !launched[0].1.contains("s3cr3t-value"),
        "the values of variables are never shown"
    );

    agent.send("tap me").await.unwrap();
    until(&mut events, settled).await;
    let during = tap.0.lock().unwrap().clone();
    let parsed = |kind: TapKind| -> Vec<serde_json::Value> {
        during
            .iter()
            .filter(|(k, _)| *k == kind)
            .map(|(_, t)| serde_json::from_str(t).expect("a record is JSON"))
            .collect()
    };
    let to = parsed(TapKind::ToEngine);
    assert!(
        to.iter()
            .any(|r| r["type"] == "prompt" && r["message"] == "tap me"),
        "got {to:?}"
    );
    let from = parsed(TapKind::FromEngine);
    assert!(
        from.iter().any(|r| r["type"] == "agent_settled"),
        "the record is seen before its event is passed on"
    );
    assert!(from.iter().any(|r| r["type"] == "message_update"));

    agent.models().await.unwrap();
    agent.set_thinking("medium").await.unwrap();
    agent.stop(WAIT).await;
    until(&mut events, |e| matches!(e, AgentEvent::Exited { .. })).await;
    let seen = tap.0.lock().unwrap().clone();
    assert!(seen
        .iter()
        .any(|(k, t)| *k == TapKind::ToEngine && t.contains("get_available_models")));
    assert!(seen.iter().any(|(k, t)| *k == TapKind::ToEngine
        && t.contains("set_thinking_level")
        && t.contains("medium")));
    let (kind, text) = seen.last().unwrap();
    assert_eq!(*kind, TapKind::Exit, "the exit is the last thing shown");
    let exit: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(exit["code"], 0);
    assert!(exit["stderr"].is_string());
    assert_eq!(
        seen.iter()
            .filter(|(k, _)| matches!(k, TapKind::Launch | TapKind::Exit))
            .count(),
        2
    );
}

#[tokio::test]
async fn a_failed_model_call_is_an_event_and_the_agent_carries_on() {
    let (agent, mut events) = start("error").await;
    agent.send("Hi").await.expect("message accepted");
    let run = until(&mut events, settled).await;
    match run.as_slice() {
        [AgentEvent::RunStarted, AgentEvent::UserMessage { text: asked }, AgentEvent::ModelError { text }, AgentEvent::RunSettled { aborted: false }] =>
        {
            assert_eq!(asked, "Hi");
            assert!(text.starts_with("404"), "the provider's words: {text}");
        }
        other => panic!("unexpected events: {other:?}"),
    }
    agent
        .send("again")
        .await
        .expect("the agent still takes messages");
    assert!(until(&mut events, settled)
        .await
        .iter()
        .any(|e| matches!(e, AgentEvent::ModelError { .. })));
    assert_eq!(agent.stop(WAIT).await, Some(0));
}
