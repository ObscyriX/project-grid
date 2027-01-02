/*
 * Task runtime contract fixed by these tests.
 *
 * core/server/src/task_runtime.rs:
 *
 *   #[derive(Debug, Clone, PartialEq, Eq)]
 *   pub struct TaskQueueStatus {
 *       pub enabled: bool,
 *       pub error: Option<String>,
 *   }
 *
 *   pub struct TaskRuntime;
 *
 *   impl TaskRuntime {
 *       pub fn new(runtime: Arc<Runtime>, store: Arc<Store>) -> Arc<Self>;
 *       pub async fn open_project(&self, project: &str) -> TaskQueueStatus;
 *       pub async fn close_project(&self, project: &str);
 *       pub fn project_status(&self, project: &str) -> TaskQueueStatus;
 *       pub async fn task_store(
 *           &self,
 *           project: &str,
 *       ) -> Result<Arc<dyn TaskStore>, RuntimeError>;
 *       pub async fn schedule(&self, project: &str) -> Result<usize, RuntimeError>;
 *       pub fn wake(&self, project: &str, reason: ScheduleWake);
 *       pub async fn active_task(&self, project: &str, card: &str) -> Option<Task>;
 *       pub async fn settle(
 *           &self,
 *           project: &str,
 *           task_id: &str,
 *           attempt_no: u64,
 *           result: Option<String>,
 *       ) -> Result<Task, RuntimeError>;
 *       pub async fn fail(
 *           &self,
 *           project: &str,
 *           task_id: &str,
 *           attempt_no: Option<u64>,
 *           error: impl Into<String>,
 *       ) -> Result<Task, RuntimeError>;
 *       pub async fn stop_task(
 *           &self,
 *           project: &str,
 *           task_id: &str,
 *       ) -> Result<Task, RuntimeError>;
 *       pub async fn set_card_device(
 *           &self,
 *           project: &str,
 *           card: &str,
 *           device: &str,
 *       ) -> Result<Card, RuntimeError>;
 *       pub async fn remove_card(
 *           &self,
 *           project: &str,
 *           card: &str,
 *       ) -> Result<(), RuntimeError>;
 *       pub async fn recover_running(
 *           &self,
 *           project: &str,
 *           now_ms: u64,
 *       ) -> Result<usize, RuntimeError>;
 *       pub async fn archive_due(
 *           &self,
 *           now_ms: u64,
 *       ) -> Result<usize, RuntimeError>;
 *       pub async fn shutdown(&self);
 *   }
 *
 * core/server/src/runtime.rs keeps these public entry points:
 *
 *   pub async fn start_card(&self, project: &str, card: &str) -> Result<(), RuntimeError>;
 *   pub async fn send(&self, project: &str, card: &str, text: &str) -> Result<(), RuntimeError>;
 *   pub async fn stop_card(&self, project: &str, card: &str) -> Result<(), RuntimeError>;
 *   pub async fn shutdown(&self);
 *   pub fn status(&self, project: &str, card: &str) -> Result<CardStatus, RuntimeError>;
 *
 * Private hook points are `RuntimeInner::start_card`, `start_locked`,
 * `send`, `stop_locked`, `pump_impl`, `handle_settled`, `restart_after_drop`
 * and `new_session`. Task code does not add a second engine loop.
 *
 * `AgentSpec` keeps one `session_id` and one `session_dir`. A task start sets
 * both from Task.session_id and the task session directory. No engine session
 * file is opened, copied or parsed by the scheduler.
 */

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Once};
use std::time::Duration;

use aic_agent::{
    Agent, AgentError, AgentEvent, AgentSpec, Engine, EngineLaunch, EngineLaunchResolver, ModelInfo,
};
use aic_server::{CardState, Runtime, RuntimeError, RuntimeOptions, TaskQueueStatus, TaskRuntime};
use aic_store::{Card, CardKind, NewCard, NewProject, Store};
use aic_tasks::{
    CreateGroup, CreateTask, Task, TaskCommand, TaskEvent, TaskKind, TaskMutation, TaskPage,
    TaskQuery, TaskSource, TaskState, TaskStore,
};
use tempfile::TempDir;
use tokio::sync::{mpsc::UnboundedReceiver, Barrier, Mutex, Semaphore};
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(10);
const STOPPED: &str = "stopped by you";

fn fake_pi() -> String {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let ok = Command::new(cargo)
            .args(["build", "-p", "aic-pi", "--bin", "fake-pi"])
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
        assert!(ok, "could not build fake-pi");
    });
    let exe = std::env::current_exe().unwrap();
    let file = format!("fake-pi{}", std::env::consts::EXE_SUFFIX);
    exe.parent()
        .unwrap()
        .ancestors()
        .map(|directory| directory.join(&file))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("could not find {file} near {}", exe.display()))
        .to_string_lossy()
        .into_owned()
}

#[derive(Debug, Default)]
struct RecordingResolver;

impl EngineLaunchResolver for RecordingResolver {
    fn resolve_launch(
        &self,
        _root: &Path,
        _is_local: bool,
        configured: Option<&[String]>,
    ) -> Result<EngineLaunch, AgentError> {
        Ok(EngineLaunch {
            command: configured.unwrap_or(&["recording".to_string()]).to_vec(),
            env: Vec::new(),
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct ControlledSettings {
    block_start: bool,
    block_settle: bool,
    fail_start: bool,
    exit_after_start: bool,
}

struct ControlledEngine {
    settings: ControlledSettings,
    specs: std::sync::Mutex<Vec<AgentSpec>>,
    starts: Mutex<UnboundedReceiver<AgentSpec>>,
    start_tx: tokio::sync::mpsc::UnboundedSender<AgentSpec>,
    messages: Mutex<UnboundedReceiver<String>>,
    message_tx: tokio::sync::mpsc::UnboundedSender<String>,
    start_permits: Arc<Semaphore>,
    settle_permits: Arc<Semaphore>,
    aborts: Arc<AtomicUsize>,
    stops: Arc<AtomicUsize>,
}

struct ControlledAgent {
    events: tokio::sync::mpsc::UnboundedSender<AgentEvent>,
    message_tx: tokio::sync::mpsc::UnboundedSender<String>,
    settle_permits: Arc<Semaphore>,
    aborts: Arc<AtomicUsize>,
    stops: Arc<AtomicUsize>,
    settled: Arc<AtomicBool>,
    exit_after_start: bool,
}

#[async_trait::async_trait]
impl Engine for ControlledEngine {
    fn name(&self) -> &'static str {
        "controlled"
    }

    async fn start(
        &self,
        spec: AgentSpec,
    ) -> Result<(Box<dyn Agent>, UnboundedReceiver<AgentEvent>), AgentError> {
        self.specs.lock().unwrap().push(spec.clone());
        self.start_tx.send(spec).unwrap();
        if self.settings.fail_start {
            return Err(AgentError::StartFailed("controlled start failure".into()));
        }
        if self.settings.block_start {
            self.start_permits
                .acquire()
                .await
                .expect("start semaphore")
                .forget();
        }
        let (events, receiver) = tokio::sync::mpsc::unbounded_channel();
        Ok((
            Box::new(ControlledAgent {
                events,
                message_tx: self.message_tx.clone(),
                settle_permits: self.settle_permits.clone(),
                aborts: self.aborts.clone(),
                stops: self.stops.clone(),
                settled: Arc::new(AtomicBool::new(false)),
                exit_after_start: self.settings.exit_after_start,
            }),
            receiver,
        ))
    }
}

#[async_trait::async_trait]
impl Agent for ControlledAgent {
    async fn send(&self, text: &str) -> Result<(), AgentError> {
        self.message_tx.send(text.to_string()).unwrap();
        let _ = self.events.send(AgentEvent::UserMessage {
            text: text.to_string(),
        });
        self.events.send(AgentEvent::RunStarted).unwrap();
        if self.exit_after_start {
            let _ = self.events.send(AgentEvent::Exited {
                code: Some(9),
                detail: "controlled unexpected exit".into(),
            });
            return Ok(());
        }
        self.settle_permits
            .acquire()
            .await
            .expect("settle semaphore")
            .forget();
        self.finish("controlled reply".into(), false);
        Ok(())
    }

    async fn abort(&self) -> Result<(), AgentError> {
        self.aborts.fetch_add(1, Ordering::SeqCst);
        self.finish(String::new(), true);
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
        Some(0)
    }
}

impl ControlledAgent {
    fn finish(&self, text: String, aborted: bool) {
        if self
            .settled
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        if !text.is_empty() {
            let _ = self.events.send(AgentEvent::AssistantMessage { text });
        }
        let _ = self.events.send(AgentEvent::RunSettled { aborted });
    }
}

impl ControlledEngine {
    fn new(settings: ControlledSettings) -> Arc<Self> {
        let (start_tx, starts) = tokio::sync::mpsc::unbounded_channel();
        let (message_tx, messages) = tokio::sync::mpsc::unbounded_channel();
        Arc::new(Self {
            settings,
            specs: std::sync::Mutex::new(Vec::new()),
            starts: Mutex::new(starts),
            start_tx,
            messages: Mutex::new(messages),
            message_tx,
            start_permits: Arc::new(Semaphore::new(if settings.block_start { 0 } else { 64 })),
            settle_permits: Arc::new(Semaphore::new(if settings.block_settle { 0 } else { 64 })),
            aborts: Arc::new(AtomicUsize::new(0)),
            stops: Arc::new(AtomicUsize::new(0)),
        })
    }

    async fn started(&self) -> AgentSpec {
        timeout(WAIT, self.starts.lock().await.recv())
            .await
            .expect("start timeout")
            .expect("start channel closed")
    }

    async fn sent(&self) -> String {
        timeout(WAIT, self.messages.lock().await.recv())
            .await
            .expect("send timeout")
            .expect("message channel closed")
    }

    fn release_start(&self) {
        self.start_permits.add_permits(1);
    }

    fn release_settle(&self) {
        self.settle_permits.add_permits(1);
    }

    fn spec_count(&self) -> usize {
        self.specs.lock().unwrap().len()
    }
}

struct Harness {
    _dir: TempDir,
    store: Arc<Store>,
    runtime: Arc<Runtime>,
    tasks: Arc<TaskRuntime>,
}

fn harness(settings: ControlledSettings) -> (Harness, Arc<ControlledEngine>) {
    let dir = TempDir::new().unwrap();
    let store = Arc::new(Store::new(dir.path()));
    let engine = ControlledEngine::new(settings);
    let mut options = RuntimeOptions::with_pi(vec![fake_pi()]);
    options
        .engines
        .insert("controlled".into(), engine.clone() as Arc<dyn Engine>);
    options.engine_launch_resolver = Some(Arc::new(RecordingResolver));
    options.restart_delays.clear();
    let runtime = Runtime::new(store.clone(), options);
    let tasks = TaskRuntime::new(runtime.clone(), store.clone());
    (
        Harness {
            _dir: dir,
            store,
            runtime,
            tasks,
        },
        engine,
    )
}

impl Harness {
    fn project(&self) -> aic_store::Project {
        let project = self
            .store
            .create_project(NewProject {
                name: "p".into(),
                ..NewProject::default()
            })
            .unwrap();
        let mut card = project.cards[0].clone();
        card.engine = "controlled".into();
        self.store.update_card("p", card).unwrap();
        self.store.load_project("p").unwrap()
    }

    fn add_card(&self, name: &str, kind: CardKind) -> Card {
        self.store
            .add_card(
                "p",
                NewCard {
                    name: name.into(),
                    kind,
                    created_by: "human".into(),
                    ..NewCard::default()
                },
            )
            .unwrap()
    }

    async fn queue_status(&self) -> TaskQueueStatus {
        self.tasks.open_project("p").await
    }

    async fn task_store(&self) -> Arc<dyn TaskStore> {
        self.tasks.task_store("p").await.unwrap()
    }

    async fn add_group(&self, name: &str) -> String {
        match self
            .task_store()
            .await
            .apply(TaskMutation::CreateGroup(CreateGroup {
                name: name.into(),
                archive_after_hours: Some(3),
            }))
            .unwrap()
        {
            TaskEvent::GroupChanged { group } => group.id,
            other => panic!("expected group event, got {other:?}"),
        }
    }

    async fn add_task(
        &self,
        group_id: &str,
        title: &str,
        kind: TaskKind,
        target: Option<&str>,
        order: i64,
    ) -> Task {
        let task_store = self.task_store().await;
        task_store
            .apply(TaskMutation::CreateTask(CreateTask {
                group_id: group_id.into(),
                title: title.into(),
                details: format!("details for {title}"),
                kind,
                target: target.map(str::to_string),
                depends_on: Vec::new(),
                related: Vec::new(),
                order: Some(order),
                command: (kind == TaskKind::Command).then(|| TaskCommand {
                    line: Some("echo command".into()),
                    script: None,
                    working_dir: Some(".".into()),
                    timeout_seconds: Some(30),
                }),
                sequence: false,
                source: TaskSource::Page,
                source_lead_id: None,
                session_id: None,
            }))
            .unwrap();
        self.tasks_list(group_id)
            .await
            .into_iter()
            .find(|task| task.title == title)
            .unwrap()
    }

    async fn tasks_list(&self, group_id: &str) -> Vec<Task> {
        match self
            .task_store()
            .await
            .query(TaskQuery::Tasks {
                group_id: Some(group_id.into()),
                state: None,
                archived: true,
            })
            .unwrap()
        {
            TaskPage::Tasks(tasks) => tasks,
            other => panic!("expected tasks, got {other:?}"),
        }
    }

    async fn task(&self, id: &str) -> Task {
        match self
            .task_store()
            .await
            .query(TaskQuery::Task { id: id.into() })
            .unwrap()
        {
            TaskPage::Task(task) => task,
            other => panic!("expected task, got {other:?}"),
        }
    }
}

fn normal() -> (Harness, Arc<ControlledEngine>) {
    harness(ControlledSettings {
        block_start: false,
        block_settle: false,
        fail_start: false,
        exit_after_start: false,
    })
}

#[tokio::test]
async fn human_message_wins_claim_race_and_task_waits() {
    let (h, engine) = harness(ControlledSettings {
        block_start: true,
        block_settle: false,
        fail_start: false,
        exit_after_start: false,
    });
    h.project();
    assert!(h.queue_status().await.enabled);
    let group = h.add_group("race").await;
    let task = h
        .add_task(&group, "queued", TaskKind::Ai, Some("main"), 1)
        .await;

    let scheduler = tokio::spawn({
        let tasks = h.tasks.clone();
        async move { tasks.schedule("p").await }
    });
    let _start = engine.started().await;
    let direct = tokio::spawn({
        let runtime = h.runtime.clone();
        async move { runtime.send("p", "main", "direct human message").await }
    });
    engine.release_start();
    assert_eq!(engine.sent().await, "direct human message");
    direct.await.unwrap().unwrap();
    let _ = scheduler.await.unwrap().unwrap();

    assert_eq!(h.task(&task.id).await.state, TaskState::Ready);
    assert!(h.tasks.active_task("p", "main").await.is_none());
}

#[tokio::test]
async fn card_stopped_between_claim_and_start_fails_attempt_once() {
    let (h, engine) = harness(ControlledSettings {
        block_start: true,
        block_settle: false,
        fail_start: false,
        exit_after_start: false,
    });
    h.project();
    h.queue_status().await;
    let group = h.add_group("stop").await;
    let task = h
        .add_task(&group, "stop race", TaskKind::Ai, Some("main"), 1)
        .await;
    let scheduler = tokio::spawn({
        let tasks = h.tasks.clone();
        async move { tasks.schedule("p").await }
    });
    engine.started().await;

    h.tasks.stop_task("p", &task.id).await.unwrap();
    engine.release_start();
    scheduler.await.unwrap().unwrap();

    let stopped = h.task(&task.id).await;
    assert_eq!(stopped.state, TaskState::Failed);
    assert_eq!(stopped.error.as_deref(), Some(STOPPED));
    assert!(h.tasks.active_task("p", "main").await.is_none());
    assert!(h.tasks.schedule("p").await.unwrap() == 0);
}

#[tokio::test]
async fn settle_and_stop_race_has_one_terminal_result() {
    let (h, engine) = harness(ControlledSettings {
        block_start: false,
        block_settle: true,
        fail_start: false,
        exit_after_start: false,
    });
    h.project();
    h.queue_status().await;
    let group = h.add_group("settle stop").await;
    let task = h
        .add_task(&group, "race", TaskKind::Ai, Some("main"), 1)
        .await;
    let scheduler = h.tasks.schedule("p").await.unwrap();
    assert_eq!(scheduler, 1);
    engine.sent().await;
    let barrier = Arc::new(Barrier::new(3));
    let settle = tokio::spawn({
        let barrier = barrier.clone();
        let engine = engine.clone();
        async move {
            barrier.wait().await;
            engine.release_settle();
            Ok::<(), RuntimeError>(())
        }
    });
    let stop = tokio::spawn({
        let barrier = barrier.clone();
        let tasks = h.tasks.clone();
        let task_id = task.id.clone();
        async move {
            barrier.wait().await;
            tasks.stop_task("p", &task_id).await
        }
    });
    barrier.wait().await;
    let outcomes = (settle.await.unwrap(), stop.await.unwrap());
    assert!(outcomes.0.is_ok());
    let final_task = h.task(&task.id).await;
    if outcomes.1.is_ok() {
        assert_eq!(final_task.state, TaskState::Failed);
        assert_eq!(final_task.error.as_deref(), Some(STOPPED));
    } else {
        assert_eq!(final_task.state, TaskState::Done);
    }
}

#[tokio::test]
async fn device_change_with_task_is_refused() {
    let (h, engine) = harness(ControlledSettings {
        block_start: false,
        block_settle: true,
        fail_start: false,
        exit_after_start: false,
    });
    h.project();
    h.queue_status().await;
    let group = h.add_group("device").await;
    let task = h
        .add_task(&group, "device task", TaskKind::Ai, Some("main"), 1)
        .await;
    h.tasks.schedule("p").await.unwrap();
    engine.sent().await;
    let error = h
        .tasks
        .set_card_device("p", "main", "missing")
        .await
        .unwrap_err();
    assert!(error.to_string().contains(&task.id));
    assert_eq!(h.task(&task.id).await.state, TaskState::Running);
    assert_eq!(h.store.load_project("p").unwrap().cards[0].device, "local");
}

#[tokio::test]
async fn card_removal_with_task_is_refused() {
    let (h, _engine) = normal();
    h.project();
    h.queue_status().await;
    let group = h.add_group("remove").await;
    let task = h
        .add_task(&group, "targeted", TaskKind::Ai, Some("main"), 1)
        .await;

    let refusal = h.tasks.remove_card("p", "main").await.unwrap_err();
    assert!(refusal.to_string().contains(&task.id));
    assert_eq!(h.task(&task.id).await.state, TaskState::Ready);
}

#[tokio::test]
async fn longest_idle_agent_is_retired_at_limit() {
    let (h, engine) = normal();
    h.project();
    let mut project = h.store.load_project("p").unwrap();
    project.limits.max_running = 1;
    h.store.save_project(&project).unwrap();
    h.queue_status().await;
    h.runtime.start_card("p", "main").await.unwrap();
    engine.started().await;
    let worker = h.add_card("Worker", CardKind::Ai);
    let mut worker = worker;
    worker.engine = "controlled".into();
    h.store.update_card("p", worker.clone()).unwrap();
    let group = h.add_group("limit").await;
    let task = h
        .add_task(&group, "queued", TaskKind::Ai, Some(&worker.id), 1)
        .await;

    assert_eq!(h.tasks.schedule("p").await.unwrap(), 1);
    assert_eq!(
        h.runtime.status("p", "main").unwrap().state,
        CardState::Stopped
    );
    assert_eq!(h.task(&task.id).await.state, TaskState::Running);
}

#[tokio::test]
async fn task_session_switch_and_continue_reuses_session_id() {
    let (h, engine) = normal();
    h.project();
    h.queue_status().await;
    let group = h.add_group("sessions").await;
    let one = h
        .add_task(&group, "one", TaskKind::Ai, Some("main"), 1)
        .await;
    h.tasks.schedule("p").await.unwrap();
    let one_spec = engine.started().await;
    assert_eq!(one_spec.session_id, one.session_id);
    assert_eq!(
        one_spec.session_dir.file_name().unwrap(),
        one.session_id.as_str()
    );

    engine.sent().await;
    h.task_store()
        .await
        .apply(TaskMutation::CreateTask(CreateTask {
            group_id: group.clone(),
            title: "two".into(),
            details: "continue".into(),
            kind: TaskKind::Ai,
            target: Some("main".into()),
            depends_on: Vec::new(),
            related: Vec::new(),
            order: Some(2),
            command: None,
            sequence: false,
            source: TaskSource::Ai,
            source_lead_id: Some("lead".into()),
            session_id: Some(one.session_id.clone()),
        }))
        .unwrap();
    let two = h
        .tasks_list(&group)
        .await
        .into_iter()
        .find(|task| task.title == "two")
        .unwrap();
    h.tasks.schedule("p").await.unwrap();
    let two_spec = engine.started().await;
    assert_eq!(two_spec.session_id, one_spec.session_id);
    assert_eq!(two.session_id, one.session_id);
}

#[tokio::test]
async fn start_failure_is_failed_no_loop() {
    let (h, _engine) = harness(ControlledSettings {
        block_start: false,
        block_settle: false,
        fail_start: true,
        exit_after_start: false,
    });
    h.project();
    h.queue_status().await;
    let group = h.add_group("start failure").await;
    let task = h
        .add_task(&group, "fail", TaskKind::Ai, Some("main"), 1)
        .await;

    assert_eq!(h.tasks.schedule("p").await.unwrap(), 0);
    let failed = h.task(&task.id).await;
    assert_eq!(failed.state, TaskState::Failed);
    assert!(failed
        .error
        .as_deref()
        .unwrap()
        .contains("controlled start failure"));
    assert!(h.tasks.schedule("p").await.unwrap() == 0);
}

#[tokio::test]
async fn stop_is_failed_not_ready() {
    let (h, engine) = harness(ControlledSettings {
        block_start: false,
        block_settle: true,
        fail_start: false,
        exit_after_start: false,
    });
    h.project();
    h.queue_status().await;
    let group = h.add_group("stop").await;
    let task = h
        .add_task(&group, "stop", TaskKind::Ai, Some("main"), 1)
        .await;
    h.tasks.schedule("p").await.unwrap();
    engine.sent().await;

    h.tasks.stop_task("p", &task.id).await.unwrap();
    let stopped = h.task(&task.id).await;
    assert_eq!(stopped.state, TaskState::Failed);
    assert_eq!(stopped.error.as_deref(), Some(STOPPED));
}

#[tokio::test]
async fn shutdown_with_running_task_has_restart_failure() {
    let (h, engine) = harness(ControlledSettings {
        block_start: false,
        block_settle: true,
        fail_start: false,
        exit_after_start: false,
    });
    h.project();
    h.queue_status().await;
    let group = h.add_group("shutdown").await;
    let task = h
        .add_task(&group, "running", TaskKind::Ai, Some("main"), 1)
        .await;
    h.tasks.schedule("p").await.unwrap();
    engine.sent().await;

    h.tasks.shutdown().await;
    let saved = h.task(&task.id).await;
    assert_eq!(saved.state, TaskState::Failed);
    assert_eq!(
        saved.error.as_deref(),
        Some("server restarted during an active attempt; review side effects before retry")
    );
}

#[tokio::test]
async fn restart_recovery_fails_saved_running_rows() {
    let (h, engine) = harness(ControlledSettings {
        block_start: false,
        block_settle: true,
        fail_start: false,
        exit_after_start: false,
    });
    h.project();
    h.queue_status().await;
    let group = h.add_group("recovery").await;
    let task = h
        .add_task(&group, "recover", TaskKind::Ai, Some("main"), 1)
        .await;
    h.tasks.schedule("p").await.unwrap();
    engine.sent().await;

    assert_eq!(h.tasks.recover_running("p", 123).await.unwrap(), 1);
    assert_eq!(h.task(&task.id).await.state, TaskState::Failed);
}

#[tokio::test]
async fn archive_timer_uses_server_clock() {
    let (h, _engine) = normal();
    h.project();
    h.queue_status().await;
    let group = h.add_group("archive").await;
    let task = h
        .add_task(&group, "done", TaskKind::Ai, Some("main"), 1)
        .await;
    h.task_store()
        .await
        .apply(TaskMutation::Done {
            task_id: task.id.clone(),
            result: Some("done manually".into()),
        })
        .unwrap();
    let finished = h.task(&task.id).await.finished_at_ms.unwrap();

    assert_eq!(
        h.tasks
            .archive_due(finished + 2 * 60 * 60_000 + 59 * 60_000)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        h.tasks
            .archive_due(finished + 3 * 60 * 60_000)
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn unwritable_gitignore_disables_only_tasks_and_cards_still_work() {
    let (h, engine) = normal();
    let project = h.project();
    let ignore = h.store.project_dir(&project.id).join(".gitignore");
    std::fs::remove_file(&ignore).unwrap();
    std::fs::create_dir(&ignore).unwrap();

    let status = h.queue_status().await;
    assert!(!status.enabled);
    assert!(status.error.as_deref().unwrap().contains(".gitignore"));
    assert_eq!(h.tasks.schedule("p").await.unwrap(), 0);

    h.runtime
        .send("p", "main", "direct still works")
        .await
        .unwrap();
    assert_eq!(engine.sent().await, "direct still works");
}

#[tokio::test]
async fn broken_tasks_database_disables_only_tasks_and_cards_still_work() {
    let (h, engine) = normal();
    let project = h.project();
    std::fs::write(
        h.store.project_dir(&project.id).join("tasks.db"),
        b"not a sqlite database",
    )
    .unwrap();

    let status = h.queue_status().await;
    assert!(!status.enabled);
    assert!(status.error.as_deref().unwrap().contains("task database"));
    h.runtime
        .send("p", "main", "card remains available")
        .await
        .unwrap();
    assert_eq!(engine.sent().await, "card remains available");
}

#[tokio::test]
async fn runner_card_is_never_given_an_ai_task() {
    let (h, engine) = normal();
    h.project();
    let runner = h.add_card("Runner", CardKind::Runner);
    h.queue_status().await;
    let group = h.add_group("runner match").await;
    let task = h
        .add_task(
            &group,
            "must not reach runner",
            TaskKind::Ai,
            Some(&runner.id),
            1,
        )
        .await;

    assert_eq!(h.tasks.schedule("p").await.unwrap(), 0);
    assert_eq!(engine.spec_count(), 0);
    assert_eq!(h.task(&task.id).await.state, TaskState::Ready);
}

#[tokio::test]
async fn runner_front_does_not_hold_up_ai_cards() {
    let (h, engine) = normal();
    h.project();
    let runner = h.add_card("Runner", CardKind::Runner);
    h.queue_status().await;
    let group = h.add_group("mixed queue").await;
    let command = h
        .add_task(&group, "command", TaskKind::Command, Some(&runner.id), 1)
        .await;
    let ai = h
        .add_task(&group, "ai", TaskKind::Ai, Some("main"), 2)
        .await;

    assert_eq!(h.tasks.schedule("p").await.unwrap(), 1);
    let spec = engine.started().await;
    assert_eq!(spec.session_id, ai.session_id);
    assert_eq!(h.task(&command.id).await.state, TaskState::Ready);
    assert_eq!(h.task(&ai.id).await.state, TaskState::Running);
}

#[tokio::test]
async fn direct_chat_remains_available_while_task_is_blocked() {
    let (h, engine) = normal();
    h.project();
    h.queue_status().await;
    let group = h.add_group("blocked chat").await;
    let first = h
        .add_task(&group, "first", TaskKind::Ai, Some("main"), 1)
        .await;
    let second = h
        .add_task(&group, "second", TaskKind::Ai, Some("main"), 2)
        .await;
    h.task_store()
        .await
        .apply(TaskMutation::AddDependency {
            task_id: second.id.clone(),
            depends_on: first.id.clone(),
        })
        .unwrap();

    assert_eq!(h.task(&second.id).await.state, TaskState::Blocked);
    h.runtime.send("p", "main", "direct chat").await.unwrap();
    assert_eq!(engine.sent().await, "direct chat");
    assert_eq!(h.task(&second.id).await.state, TaskState::Blocked);
}

#[tokio::test]
async fn project_store_open_once_and_close_drops_cached_handle() {
    let (h, _engine) = normal();
    h.project();
    let first = h.queue_status().await;
    let store = h.task_store().await;
    assert!(first.enabled);
    assert_eq!(h.tasks.open_project("p").await, first);
    assert!(Arc::ptr_eq(&store, &h.tasks.task_store("p").await.unwrap()));

    h.tasks.close_project("p").await;
    let reopened = h.task_store().await;
    assert!(!Arc::ptr_eq(&store, &reopened));
}
