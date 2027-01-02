/*
 * Task-store contract fixed by these tests.
 *
 * core/tasks/src/lib.rs:
 *   pub fn open(project_dir: &Path) -> Result<Arc<dyn TaskStore>, TaskError>;
 *
 *   pub trait TaskStore: Send + Sync {
 *       fn schema_version(&self) -> u32;
 *       fn apply(&self, mutation: TaskMutation) -> Result<TaskEvent, TaskError>;
 *       fn query(&self, query: TaskQuery) -> Result<TaskPage, TaskError>;
 *       fn claim_ready(&self, claim: ClaimRequest) -> Result<Option<Task>, TaskError>;
 *   }
 *
 *   Every public struct and enum derives Debug + Clone + PartialEq.
 *   Task, TaskGroup, TaskQuestion, TaskCommand, TaskProgress, QuestionItem and
 *   QuestionAnswer also derive Serialize + Deserialize. Their JSON field names are
 *   the exact Rust names below. Enums use snake_case. Task.target serializes its
 *   Rust None as JSON "any" and deserializes "any" as None.
 *
 *   pub enum TaskState {
 *       Blocked, Ready, Running, WaitingAnswer, Done, Failed, Skipped
 *   }
 *   pub enum TaskKind { Ai, Command }
 *   pub enum TaskSource { Page, Cli, Ai }
 *   pub enum QuestionState { Open, Answered, Skipped }
 *   pub enum TaskError {
 *       Invalid(String), NotFound(String), Conflict(String), Storage(String)
 *   }
 *   pub struct TaskProgress {
 *       pub done: usize, pub skipped: usize, pub total: usize
 *   }
 *   pub struct TaskGroup {
 *       pub id: String, pub name: String, pub order: i64,
 *       pub archive_after_hours: u32, pub created_at_ms: u64,
 *       pub updated_at_ms: u64, pub archived_at_ms: Option<u64>,
 *       pub restored_at_ms: Option<u64>,
 *       pub progress: TaskProgress, pub tasks: Vec<Task>,
 *   }
 *   pub struct TaskCommand {
 *       pub line: Option<String>, pub script: Option<String>,
 *       pub working_dir: Option<String>, pub timeout_seconds: Option<u64>,
 *   }
 *   pub struct Task {
 *       pub id: String, pub group_id: String, pub title: String,
 *       pub details: String, pub kind: TaskKind, pub target: Option<String>,
 *       pub state: TaskState, pub depends_on: Vec<String>, pub related: Vec<String>,
 *       pub order: i64, pub created_at_ms: u64, pub updated_at_ms: u64,
 *       pub started_at_ms: Option<u64>, pub answered_at_ms: Option<u64>,
 *       pub finished_at_ms: Option<u64>, pub result: Option<String>,
 *       pub error: Option<String>, pub session_id: String,
 *       pub card_id: Option<String>, pub attempt_no: u64, pub source: TaskSource,
 *       pub source_lead_id: Option<String>, pub command: Option<TaskCommand>,
 *       pub waiting_detail: Option<String>,
 *   }
 *   pub struct CreateGroup {
 *       pub name: String, pub archive_after_hours: Option<u32>
 *   }
 *   pub struct CreateTask {
 *       pub group_id: String, pub title: String, pub details: String,
 *       pub kind: TaskKind, pub target: Option<String>,
 *       pub depends_on: Vec<String>, pub related: Vec<String>,
 *       pub order: Option<i64>, pub command: Option<TaskCommand>,
 *       pub sequence: bool, pub source: TaskSource,
 *       pub source_lead_id: Option<String>, pub session_id: Option<String>,
 *   }
 *   pub struct EditTask {
 *       pub id: String, pub title: Option<String>, pub details: Option<String>,
 *       pub target: Option<Option<String>>,
 *       pub depends_on: Option<Vec<String>>, pub related: Option<Vec<String>>,
 *       pub order: Option<i64>, pub command: Option<Option<TaskCommand>>,
 *   }
 *   pub struct AttemptResult {
 *       pub task_id: String, pub attempt_no: u64, pub result: Option<String>
 *   }
 *   pub struct AttemptFailure {
 *       pub task_id: String, pub attempt_no: Option<u64>, pub error: String
 *   }
 *   pub struct QuestionItem {
 *       pub number: u32, pub question: String, pub options: Vec<String>,
 *       pub recommended: String,
 *   }
 *   pub struct QuestionAnswer { pub number: u32, pub text: String }
 *   pub struct TaskQuestion {
 *       pub id: String, pub task_id: Option<String>, pub card_id: String,
 *       pub session_id: String, pub state: QuestionState,
 *       pub items: Vec<QuestionItem>, pub answers: Vec<QuestionAnswer>,
 *       pub changed_files: bool, pub asked_at_ms: u64,
 *       pub answered_at_ms: Option<u64>,
 *   }
 *   pub struct OpenQuestion {
 *       pub task_id: Option<String>, pub card_id: String, pub session_id: String,
 *       pub attempt_no: Option<u64>, pub items: Vec<QuestionItem>,
 *       pub changed_files: bool,
 *   }
 *   pub struct AnswerQuestion {
 *       pub id: String, pub answers: Vec<QuestionAnswer>,
 *       pub use_recommendations: bool,
 *   }
 *   pub struct ClaimRequest { pub card_id: String, pub kind: TaskKind }
 *   pub enum TaskMutation {
 *       CreateGroup(CreateGroup),
 *       CreateTask(CreateTask),
 *       EditTask(EditTask),
 *       AddDependency { task_id: String, depends_on: String },
 *       RemoveDependency { task_id: String, depends_on: String },
 *       Cancel { task_id: String, attempt_no: Option<u64> },
 *       Done { task_id: String, result: Option<String> },
 *       Retry { task_id: String },
 *       Skip { task_id: String },
 *       ArchiveGroup { group_id: String },
 *       RestoreGroup { group_id: String, now_ms: u64 },
 *       ArchiveDue { now_ms: u64 },
 *       WaitForApproval { task_id: String, attempt_no: u64 },
 *       ApprovalGranted { task_id: String, attempt_no: u64 },
 *       FinishAttempt(AttemptResult),
 *       FailAttempt(AttemptFailure),
 *       RecoverRunning { restarted_at_ms: u64 },
 *       OpenQuestion(OpenQuestion),
 *       AnswerQuestion(AnswerQuestion),
 *       CloseQuestion { id: String },
 *   }
 *   pub enum TaskQuery {
 *       Groups { archived: bool }, Group { id: String },
 *       Tasks {
 *           group_id: Option<String>, state: Option<TaskState>, archived: bool
 *       },
 *       Task { id: String },
 *       Questions { card_id: Option<String>, state: Option<QuestionState> },
 *       Question { id: String },
 *   }
 *   pub enum TaskPage {
 *       Groups(Vec<TaskGroup>), Group(TaskGroup), Tasks(Vec<Task>), Task(Task),
 *       Questions(Vec<TaskQuestion>), Question(TaskQuestion),
 *   }
 *   pub enum TaskEvent {
 *       GroupChanged { group: TaskGroup },
 *       GroupsChanged { groups: Vec<TaskGroup> },
 *       TasksChanged { tasks: Vec<Task> },
 *       QuestionChanged { question: TaskQuestion },
 *   }
 */

use std::fmt::Debug;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aic_tasks::{
    open, AnswerQuestion, AttemptFailure, AttemptResult, ClaimRequest, CreateGroup, CreateTask,
    EditTask, OpenQuestion, QuestionAnswer, QuestionItem, QuestionState, Task, TaskCommand,
    TaskError, TaskEvent, TaskGroup, TaskKind, TaskMutation, TaskPage, TaskQuery, TaskSource,
    TaskState, TaskStore,
};

static NEXT_DIR: AtomicU64 = AtomicU64::new(1);
const HOUR: u64 = 60 * 60 * 1000;
const MINUTE: u64 = 60 * 1000;

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let number = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("aic-tasks-{label}-{}-{number}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn add_group(store: &Arc<dyn TaskStore>, name: &str, hours: u32) -> TaskGroup {
    match store
        .apply(TaskMutation::CreateGroup(CreateGroup {
            name: name.into(),
            archive_after_hours: Some(hours),
        }))
        .unwrap()
    {
        TaskEvent::GroupChanged { group } => group,
        other => panic!("expected GroupChanged, got {other:?}"),
    }
}

fn add_task(
    store: &Arc<dyn TaskStore>,
    group: &TaskGroup,
    title: &str,
    order: i64,
    kind: TaskKind,
    target: Option<&str>,
    depends_on: &[&str],
    session_id: Option<&str>,
) -> Task {
    store
        .apply(TaskMutation::CreateTask(CreateTask {
            group_id: group.id.clone(),
            title: title.into(),
            details: format!("details for {title}"),
            kind,
            target: target.map(str::to_string),
            depends_on: depends_on.iter().map(|id| (*id).to_string()).collect(),
            related: Vec::new(),
            order: Some(order),
            command: None,
            sequence: false,
            source: TaskSource::Page,
            source_lead_id: None,
            session_id: session_id.map(str::to_string),
        }))
        .unwrap();
    tasks(store, Some(&group.id))
        .into_iter()
        .find(|task| task.title == title)
        .unwrap()
}

fn tasks(store: &Arc<dyn TaskStore>, group_id: Option<&str>) -> Vec<Task> {
    match store
        .query(TaskQuery::Tasks {
            group_id: group_id.map(str::to_string),
            state: None,
            archived: true,
        })
        .unwrap()
    {
        TaskPage::Tasks(tasks) => tasks,
        other => panic!("expected Tasks, got {other:?}"),
    }
}

fn task(store: &Arc<dyn TaskStore>, id: &str) -> Task {
    match store.query(TaskQuery::Task { id: id.into() }).unwrap() {
        TaskPage::Task(task) => task,
        other => panic!("expected Task, got {other:?}"),
    }
}

fn group(store: &Arc<dyn TaskStore>, id: &str) -> TaskGroup {
    match store.query(TaskQuery::Group { id: id.into() }).unwrap() {
        TaskPage::Group(group) => group,
        other => panic!("expected Group, got {other:?}"),
    }
}

fn claim(store: &Arc<dyn TaskStore>, card_id: &str, kind: TaskKind) -> Option<Task> {
    store
        .claim_ready(ClaimRequest {
            card_id: card_id.into(),
            kind,
        })
        .unwrap()
}

fn open_question(store: &Arc<dyn TaskStore>, task: &Task) -> String {
    store
        .apply(TaskMutation::OpenQuestion(OpenQuestion {
            task_id: Some(task.id.clone()),
            card_id: task.card_id.clone().unwrap(),
            session_id: task.session_id.clone(),
            attempt_no: Some(task.attempt_no),
            items: vec![QuestionItem {
                number: 1,
                question: "Pick one".into(),
                options: vec!["A".into(), "B".into()],
                recommended: "A".into(),
            }],
            changed_files: false,
        }))
        .unwrap();
    questions(store, Some(&task.id), QuestionState::Open)[0]
        .id
        .clone()
}

fn questions(
    store: &Arc<dyn TaskStore>,
    task_id: Option<&str>,
    state: QuestionState,
) -> Vec<aic_tasks::TaskQuestion> {
    let found = match store
        .query(TaskQuery::Questions {
            card_id: None,
            state: Some(state),
        })
        .unwrap()
    {
        TaskPage::Questions(questions) => questions,
        other => panic!("expected Questions, got {other:?}"),
    };
    found
        .into_iter()
        .filter(|question| {
            task_id
                .map(|id| question.task_id.as_deref() == Some(id))
                .unwrap_or(true)
        })
        .collect()
}

fn expect_conflict<T: Debug>(result: Result<T, TaskError>) {
    match result {
        Err(TaskError::Conflict(_)) => {}
        other => panic!("expected Conflict, got {other:?}"),
    }
}

fn expect_invalid<T: Debug>(result: Result<T, TaskError>) {
    match result {
        Err(TaskError::Invalid(_)) => {}
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn case_file_is_created_on_first_use_and_survives_reopen() {
    let dir = TestDir::new("reopen");
    let store = open(dir.path()).unwrap();
    assert!(dir.path().join("tasks.db").is_file());
    assert_eq!(store.schema_version(), 1);

    let group = add_group(&store, "saved", 3);
    let saved = add_task(
        &store,
        &group,
        "saved task",
        7,
        TaskKind::Ai,
        Some("card-a"),
        &[],
        None,
    );
    drop(store);

    let reopened = open(dir.path()).unwrap();
    assert_eq!(reopened.schema_version(), 1);
    assert_eq!(task(&reopened, &saved.id), saved);
}

#[test]
fn case_transition_table_and_refusals_are_exact() {
    let dir = TestDir::new("transitions");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "transitions", 3);
    let root = add_task(&store, &group, "root", 1, TaskKind::Ai, None, &[], None);
    let blocked = add_task(
        &store,
        &group,
        "blocked",
        2,
        TaskKind::Ai,
        None,
        &[&root.id],
        None,
    );
    assert_eq!(blocked.state, TaskState::Blocked);
    expect_conflict(store.apply(TaskMutation::Retry {
        task_id: blocked.id.clone(),
    }));

    let done_blocked = store
        .apply(TaskMutation::Done {
            task_id: blocked.id.clone(),
            result: Some("manual".into()),
        })
        .unwrap();
    assert!(matches!(done_blocked, TaskEvent::TasksChanged { .. }));
    assert_eq!(task(&store, &blocked.id).state, TaskState::Done);

    let running = claim(&store, "card-a", TaskKind::Ai).unwrap();
    let attempt = running.attempt_no;
    expect_conflict(store.apply(TaskMutation::Done {
        task_id: running.id.clone(),
        result: None,
    }));
    store
        .apply(TaskMutation::Cancel {
            task_id: running.id.clone(),
            attempt_no: Some(attempt),
        })
        .unwrap();
    let stopped = task(&store, &running.id);
    assert_eq!(stopped.state, TaskState::Failed);
    assert_eq!(stopped.error.as_deref(), Some("stopped by you"));
    assert!(claim(&store, "card-a", TaskKind::Ai).is_none());

    let failed_manual = add_task(
        &store,
        &group,
        "failed manual",
        30,
        TaskKind::Ai,
        Some("failed-card"),
        &[],
        None,
    );
    let failed_running = claim(&store, "failed-card", TaskKind::Ai).unwrap();
    assert_eq!(failed_running.id, failed_manual.id);
    store
        .apply(TaskMutation::FailAttempt(AttemptFailure {
            task_id: failed_running.id.clone(),
            attempt_no: Some(failed_running.attempt_no),
            error: "expected".into(),
        }))
        .unwrap();
    store
        .apply(TaskMutation::Done {
            task_id: failed_manual.id.clone(),
            result: Some("accepted".into()),
        })
        .unwrap();
    assert_eq!(task(&store, &failed_manual.id).state, TaskState::Done);

    store
        .apply(TaskMutation::Retry {
            task_id: running.id.clone(),
        })
        .unwrap();
    assert_eq!(task(&store, &running.id).state, TaskState::Ready);

    let waiting = claim(&store, "card-a", TaskKind::Ai).unwrap();
    open_question(&store, &waiting);
    assert_eq!(task(&store, &waiting.id).state, TaskState::WaitingAnswer);
    store
        .apply(TaskMutation::Done {
            task_id: waiting.id.clone(),
            result: Some("done".into()),
        })
        .unwrap();
    assert_eq!(task(&store, &waiting.id).state, TaskState::Done);
    assert!(questions(&store, Some(&waiting.id), QuestionState::Open).is_empty());
    assert_eq!(
        questions(&store, Some(&waiting.id), QuestionState::Skipped).len(),
        1
    );

    let ready = add_task(&store, &group, "ready", 3, TaskKind::Ai, None, &[], None);
    store
        .apply(TaskMutation::Skip {
            task_id: ready.id.clone(),
        })
        .unwrap();
    assert_eq!(task(&store, &ready.id).state, TaskState::Skipped);

    let running_skip = add_task(
        &store,
        &group,
        "running skip",
        31,
        TaskKind::Ai,
        Some("skip-card"),
        &[],
        None,
    );
    expect_conflict(store.apply(TaskMutation::Retry {
        task_id: ready.id.clone(),
    }));
    expect_conflict(store.apply(TaskMutation::Cancel {
        task_id: ready.id.clone(),
        attempt_no: None,
    }));
    let running_skip_claim = claim(&store, "skip-card", TaskKind::Ai).unwrap();
    assert_eq!(running_skip_claim.id, running_skip.id);
    store
        .apply(TaskMutation::Skip {
            task_id: running_skip.id.clone(),
        })
        .unwrap();
    assert_eq!(task(&store, &running_skip.id).state, TaskState::Skipped);

    let terminal = add_task(&store, &group, "terminal", 4, TaskKind::Ai, None, &[], None);
    store
        .apply(TaskMutation::Done {
            task_id: terminal.id.clone(),
            result: None,
        })
        .unwrap();
    expect_conflict(store.apply(TaskMutation::EditTask(EditTask {
        id: terminal.id.clone(),
        title: Some("changed".into()),
        details: None,
        target: None,
        depends_on: None,
        related: None,
        order: None,
        command: None,
    })));
}

#[test]
fn case_dependencies_wait_for_every_level_and_terminal_satisfaction() {
    let dir = TestDir::new("dependencies");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "dependencies", 3);
    let root = add_task(&store, &group, "root", 1, TaskKind::Ai, None, &[], None);
    let middle = add_task(
        &store,
        &group,
        "middle",
        2,
        TaskKind::Ai,
        None,
        &[&root.id],
        None,
    );
    let leaf = add_task(
        &store,
        &group,
        "leaf",
        3,
        TaskKind::Ai,
        None,
        &[&middle.id],
        None,
    );
    store
        .apply(TaskMutation::Skip {
            task_id: root.id.clone(),
        })
        .unwrap();
    assert_eq!(task(&store, &middle.id).state, TaskState::Ready);
    assert_eq!(task(&store, &leaf.id).state, TaskState::Blocked);

    let middle_running = claim(&store, "card", TaskKind::Ai).unwrap();
    assert_eq!(middle_running.id, middle.id);
    store
        .apply(TaskMutation::FailAttempt(AttemptFailure {
            task_id: middle_running.id.clone(),
            attempt_no: Some(middle_running.attempt_no),
            error: "failed".into(),
        }))
        .unwrap();
    assert_eq!(task(&store, &leaf.id).state, TaskState::Blocked);
    store
        .apply(TaskMutation::Retry {
            task_id: middle.id.clone(),
        })
        .unwrap();
    store
        .apply(TaskMutation::Done {
            task_id: middle.id.clone(),
            result: None,
        })
        .unwrap();
    assert_eq!(task(&store, &leaf.id).state, TaskState::Ready);
}

#[test]
fn case_claim_order_prefers_answered_then_earliest_then_task_order() {
    let dir = TestDir::new("claim-order");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "order", 3);
    let answer_later = add_task(
        &store,
        &group,
        "answered later",
        10,
        TaskKind::Ai,
        None,
        &[],
        None,
    );
    let answer_earlier = add_task(
        &store,
        &group,
        "answered earlier",
        20,
        TaskKind::Ai,
        None,
        &[],
        None,
    );

    let first = claim(&store, "card", TaskKind::Ai).unwrap();
    assert_eq!(first.id, answer_later.id);
    let first_question = open_question(&store, &first);
    let second = claim(&store, "card", TaskKind::Ai).unwrap();
    assert_eq!(second.id, answer_earlier.id);
    let second_question = open_question(&store, &second);

    store
        .apply(TaskMutation::AnswerQuestion(AnswerQuestion {
            id: second_question,
            answers: vec![QuestionAnswer {
                number: 1,
                text: "A".into(),
            }],
            use_recommendations: false,
        }))
        .unwrap();
    thread::sleep(Duration::from_millis(2));
    store
        .apply(TaskMutation::AnswerQuestion(AnswerQuestion {
            id: first_question,
            answers: Vec::new(),
            use_recommendations: true,
        }))
        .unwrap();

    let by_order_one = add_task(
        &store,
        &group,
        "unanswered one",
        5,
        TaskKind::Ai,
        None,
        &[],
        None,
    );
    let by_order_two = add_task(
        &store,
        &group,
        "unanswered two",
        8,
        TaskKind::Ai,
        None,
        &[],
        None,
    );

    let first_claimed = claim(&store, "card", TaskKind::Ai).unwrap();
    assert_eq!(first_claimed.id, answer_earlier.id);
    store
        .apply(TaskMutation::FinishAttempt(AttemptResult {
            task_id: first_claimed.id.clone(),
            attempt_no: first_claimed.attempt_no,
            result: None,
        }))
        .unwrap();
    let second_claimed = claim(&store, "card", TaskKind::Ai).unwrap();
    assert_eq!(second_claimed.id, answer_later.id);
    store
        .apply(TaskMutation::FinishAttempt(AttemptResult {
            task_id: second_claimed.id.clone(),
            attempt_no: second_claimed.attempt_no,
            result: None,
        }))
        .unwrap();
    assert_eq!(
        claim(&store, "card", TaskKind::Ai).unwrap().id,
        by_order_one.id
    );
    assert_eq!(task(&store, &by_order_two.id).state, TaskState::Ready);
}

#[test]
fn case_one_running_task_per_card_and_concurrent_claims_are_unique() {
    let dir = TestDir::new("claims");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "claims", 3);
    let one = add_task(&store, &group, "one", 1, TaskKind::Ai, None, &[], None);
    let two = add_task(&store, &group, "two", 2, TaskKind::Ai, None, &[], None);
    let first = claim(&store, "card-a", TaskKind::Ai).unwrap();
    assert_eq!(first.id, one.id);
    assert!(claim(&store, "card-a", TaskKind::Ai).is_none());

    store
        .apply(TaskMutation::Cancel {
            task_id: first.id,
            attempt_no: Some(first.attempt_no),
        })
        .unwrap();
    store
        .apply(TaskMutation::Skip {
            task_id: two.id.clone(),
        })
        .unwrap();
    let concurrent_one = add_task(
        &store,
        &group,
        "concurrent one",
        3,
        TaskKind::Ai,
        Some("card-a"),
        &[],
        None,
    );
    let concurrent_two = add_task(
        &store,
        &group,
        "concurrent two",
        4,
        TaskKind::Ai,
        Some("card-b"),
        &[],
        None,
    );
    let barrier = Arc::new(Barrier::new(3));
    let spawn = |store: Arc<dyn TaskStore>, card_id: &'static str| {
        let barrier = barrier.clone();
        thread::spawn(move || {
            barrier.wait();
            claim(&store, card_id, TaskKind::Ai).map(|task| task.id)
        })
    };
    let a = spawn(store.clone(), "card-a");
    let b = spawn(store.clone(), "card-b");
    barrier.wait();
    let ids = [a.join().unwrap(), b.join().unwrap()];
    assert_eq!(ids.iter().filter_map(|id| id.as_ref()).count(), 2);
    assert_ne!(ids[0], ids[1]);
    let expected = [concurrent_one.id, concurrent_two.id];
    for id in ids.into_iter().flatten() {
        assert!(expected.contains(&id));
    }
}

#[test]
fn case_many_cards_race_one_any_task_exactly_one_wins() {
    for round in 0..50 {
        let dir = TestDir::new("race-any");
        let group_store = open(dir.path()).unwrap();
        let group = add_group(&group_store, &format!("race any {round}"), 3);
        let only = add_task(
            &group_store,
            &group,
            &format!("any {round}"),
            1,
            TaskKind::Ai,
            None,
            &[],
            None,
        );
        let stores: Vec<Arc<dyn TaskStore>> = (0..8).map(|_| open(dir.path()).unwrap()).collect();
        let barrier = Arc::new(Barrier::new(stores.len() + 1));
        let handles: Vec<_> = stores
            .into_iter()
            .enumerate()
            .map(|(index, store)| {
                let barrier = barrier.clone();
                thread::spawn(move || {
                    barrier.wait();
                    store
                        .claim_ready(ClaimRequest {
                            card_id: format!("card-{index}"),
                            kind: TaskKind::Ai,
                        })
                        .unwrap()
                        .map(|task| task.id)
                })
            })
            .collect();
        barrier.wait();
        let claimed: Vec<_> = handles
            .into_iter()
            .filter_map(|handle| handle.join().unwrap())
            .collect();
        assert_eq!(claimed.len(), 1, "round {round}");
        assert_eq!(claimed[0], only.id, "round {round}");
        assert_eq!(
            task(&group_store, &only.id).state,
            TaskState::Running,
            "round {round}"
        );
    }
}

#[test]
fn case_same_card_races_two_ready_tasks_exactly_one_claim_succeeds() {
    for round in 0..50 {
        let dir = TestDir::new("race-same-card");
        let first_store = open(dir.path()).unwrap();
        let second_store = open(dir.path()).unwrap();
        let group = add_group(&first_store, &format!("same card {round}"), 3);
        add_task(
            &first_store,
            &group,
            &format!("one {round}"),
            1,
            TaskKind::Ai,
            None,
            &[],
            None,
        );
        add_task(
            &second_store,
            &group,
            &format!("two {round}"),
            2,
            TaskKind::Ai,
            None,
            &[],
            None,
        );
        let barrier = Arc::new(Barrier::new(3));
        let spawn = |store: Arc<dyn TaskStore>| {
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                store
                    .claim_ready(ClaimRequest {
                        card_id: "same-card".into(),
                        kind: TaskKind::Ai,
                    })
                    .unwrap()
                    .map(|task| task.id)
            })
        };
        let a = spawn(first_store.clone());
        let b = spawn(second_store.clone());
        barrier.wait();
        let claims = [a.join().unwrap(), b.join().unwrap()];
        assert_eq!(
            claims.iter().filter(|claim| claim.is_some()).count(),
            1,
            "round {round}"
        );
        assert_eq!(
            tasks(&first_store, Some(&group.id))
                .into_iter()
                .filter(|task| task.state == TaskState::Running)
                .count(),
            1,
            "round {round}"
        );
    }
}

#[test]
fn case_claims_match_target_any_answered_card_and_kind() {
    let dir = TestDir::new("matching");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "matching", 3);
    let command = add_task(
        &store,
        &group,
        "command",
        1,
        TaskKind::Command,
        Some("runner"),
        &[],
        None,
    );
    let targeted = add_task(
        &store,
        &group,
        "targeted",
        2,
        TaskKind::Ai,
        Some("card-a"),
        &[],
        None,
    );
    assert!(claim(&store, "card-a", TaskKind::Command).is_none());
    assert!(claim(&store, "wrong", TaskKind::Ai).is_none());
    assert_eq!(
        claim(&store, "runner", TaskKind::Command).unwrap().id,
        command.id
    );
    assert_eq!(
        claim(&store, "card-a", TaskKind::Ai).unwrap().id,
        targeted.id
    );

    let any = add_task(&store, &group, "any", 3, TaskKind::Ai, None, &[], None);
    let claimed_any = claim(&store, "card-b", TaskKind::Ai).unwrap();
    assert_eq!(claimed_any.id, any.id);
    let question = open_question(&store, &claimed_any);
    store
        .apply(TaskMutation::AnswerQuestion(AnswerQuestion {
            id: question,
            answers: Vec::new(),
            use_recommendations: true,
        }))
        .unwrap();
    assert!(claim(&store, "card-c", TaskKind::Ai).is_none());
    assert_eq!(claim(&store, "card-b", TaskKind::Ai).unwrap().id, any.id);
}

#[test]
fn case_stale_attempts_and_approval_changes_are_conflicts() {
    let dir = TestDir::new("attempts");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "attempts", 3);
    let created = add_task(
        &store,
        &group,
        "runner",
        1,
        TaskKind::Command,
        None,
        &[],
        None,
    );
    let running = claim(&store, "runner", TaskKind::Command).unwrap();
    assert_eq!(running.id, created.id);
    store
        .apply(TaskMutation::WaitForApproval {
            task_id: running.id.clone(),
            attempt_no: running.attempt_no,
        })
        .unwrap();
    assert_eq!(
        task(&store, &running.id).waiting_detail.as_deref(),
        Some("waiting for approval")
    );
    expect_conflict(store.apply(TaskMutation::ApprovalGranted {
        task_id: running.id.clone(),
        attempt_no: running.attempt_no + 1,
    }));
    store
        .apply(TaskMutation::ApprovalGranted {
            task_id: running.id.clone(),
            attempt_no: running.attempt_no,
        })
        .unwrap();
    assert_eq!(task(&store, &running.id).waiting_detail, None);
    expect_conflict(store.apply(TaskMutation::Cancel {
        task_id: running.id.clone(),
        attempt_no: Some(running.attempt_no + 1),
    }));
    expect_conflict(store.apply(TaskMutation::FinishAttempt(AttemptResult {
        task_id: running.id.clone(),
        attempt_no: running.attempt_no + 1,
        result: None,
    })));
    expect_conflict(store.apply(TaskMutation::FailAttempt(AttemptFailure {
        task_id: running.id.clone(),
        attempt_no: Some(running.attempt_no + 1),
        error: "stale".into(),
    })));
}

#[test]
fn case_questions_answer_recommendation_close_and_no_answer_for_task_actions() {
    let dir = TestDir::new("questions");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "questions", 3);
    let item = QuestionItem {
        number: 1,
        question: "Which?".into(),
        options: vec!["one".into(), "two".into()],
        recommended: "two".into(),
    };

    let no_task = store
        .apply(TaskMutation::OpenQuestion(OpenQuestion {
            task_id: None,
            card_id: "direct".into(),
            session_id: "direct-session".into(),
            attempt_no: None,
            items: vec![item.clone()],
            changed_files: true,
        }))
        .unwrap();
    let no_task_id = match no_task {
        TaskEvent::QuestionChanged { question } => question.id,
        other => panic!("expected QuestionChanged, got {other:?}"),
    };
    store
        .apply(TaskMutation::AnswerQuestion(AnswerQuestion {
            id: no_task_id.clone(),
            answers: Vec::new(),
            use_recommendations: true,
        }))
        .unwrap();
    let answered = questions(&store, None, QuestionState::Answered);
    assert_eq!(answered[0].answers[0].text, "two");

    let retry_task = add_task(
        &store,
        &group,
        "retry question",
        1,
        TaskKind::Ai,
        None,
        &[],
        None,
    );
    let running = claim(&store, "card", TaskKind::Ai).unwrap();
    assert_eq!(running.id, retry_task.id);
    let retry_question = open_question(&store, &running);
    store
        .apply(TaskMutation::Retry {
            task_id: running.id.clone(),
        })
        .unwrap();
    assert_eq!(task(&store, &running.id).state, TaskState::Ready);
    assert!(questions(&store, Some(&running.id), QuestionState::Open).is_empty());
    let skipped = questions(&store, Some(&running.id), QuestionState::Skipped);
    assert_eq!(skipped[0].id, retry_question);
    assert!(skipped[0].answers.is_empty());
    store
        .apply(TaskMutation::Done {
            task_id: running.id.clone(),
            result: Some("retried without resuming".into()),
        })
        .unwrap();

    let skipped_task = add_task(
        &store,
        &group,
        "skip question",
        2,
        TaskKind::Ai,
        Some("skip-card"),
        &[],
        None,
    );
    let running = claim(&store, "skip-card", TaskKind::Ai).unwrap();
    assert_eq!(running.id, skipped_task.id);
    open_question(&store, &running);
    store
        .apply(TaskMutation::Skip {
            task_id: running.id.clone(),
        })
        .unwrap();
    assert_eq!(task(&store, &running.id).state, TaskState::Skipped);
    assert_eq!(
        questions(&store, Some(&running.id), QuestionState::Skipped)[0]
            .answers
            .len(),
        0
    );
}

#[test]
fn case_waiting_task_blocks_only_its_dependents() {
    let dir = TestDir::new("waiting-dependencies");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "waiting", 3);
    let paused = add_task(&store, &group, "paused", 1, TaskKind::Ai, None, &[], None);
    let dependent = add_task(
        &store,
        &group,
        "dependent",
        2,
        TaskKind::Ai,
        None,
        &[&paused.id],
        None,
    );
    let unrelated = add_task(
        &store,
        &group,
        "unrelated",
        3,
        TaskKind::Ai,
        None,
        &[],
        None,
    );
    let claimed = claim(&store, "card", TaskKind::Ai).unwrap();
    open_question(&store, &claimed);
    assert_eq!(task(&store, &paused.id).state, TaskState::WaitingAnswer);
    assert_eq!(task(&store, &dependent.id).state, TaskState::Blocked);
    assert_eq!(task(&store, &unrelated.id).state, TaskState::Ready);
    assert_eq!(
        claim(&store, "card", TaskKind::Ai).unwrap().id,
        unrelated.id
    );
}

#[test]
fn case_archive_due_at_boundary_and_restore_leave_unfinished_and_empty_groups() {
    let dir = TestDir::new("archive");
    let store = open(dir.path()).unwrap();
    let complete = add_group(&store, "complete", 3);
    let incomplete = add_group(&store, "incomplete", 3);
    let empty = add_group(&store, "empty", 3);
    let done = add_task(&store, &complete, "done", 1, TaskKind::Ai, None, &[], None);
    store
        .apply(TaskMutation::Done {
            task_id: done.id.clone(),
            result: None,
        })
        .unwrap();
    let finished = task(&store, &done.id).finished_at_ms.unwrap();
    let _unfinished = add_task(
        &store,
        &incomplete,
        "unfinished",
        1,
        TaskKind::Ai,
        None,
        &[],
        None,
    );
    expect_conflict(store.apply(TaskMutation::ArchiveGroup {
        group_id: incomplete.id.clone(),
    }));

    let before = store
        .apply(TaskMutation::ArchiveDue {
            now_ms: finished + 2 * HOUR + 59 * MINUTE,
        })
        .unwrap();
    match before {
        TaskEvent::GroupsChanged { groups } => assert!(groups.is_empty()),
        other => panic!("expected GroupsChanged, got {other:?}"),
    }
    assert_eq!(group(&store, &complete.id).archived_at_ms, None);

    match store
        .apply(TaskMutation::ArchiveDue {
            now_ms: finished + 3 * HOUR,
        })
        .unwrap()
    {
        TaskEvent::GroupsChanged { groups } => {
            assert!(groups.iter().any(|group| group.id == complete.id))
        }
        other => panic!("expected GroupsChanged, got {other:?}"),
    }
    assert_eq!(
        group(&store, &complete.id).archived_at_ms,
        Some(finished + 3 * HOUR)
    );
    assert_eq!(group(&store, &incomplete.id).archived_at_ms, None);
    assert_eq!(group(&store, &empty.id).archived_at_ms, None);

    store
        .apply(TaskMutation::RestoreGroup {
            group_id: complete.id.clone(),
            now_ms: finished + 4 * HOUR,
        })
        .unwrap();
    let restored = group(&store, &complete.id);
    assert_eq!(restored.archived_at_ms, None);
    assert_eq!(restored.restored_at_ms, Some(finished + 4 * HOUR));
    let before_restore_delay = store
        .apply(TaskMutation::ArchiveDue {
            now_ms: restored.restored_at_ms.unwrap() + 2 * HOUR + 59 * MINUTE,
        })
        .unwrap();
    match before_restore_delay {
        TaskEvent::GroupsChanged { groups } => assert!(groups.is_empty()),
        other => panic!("expected GroupsChanged, got {other:?}"),
    }
    match store
        .apply(TaskMutation::ArchiveDue {
            now_ms: restored.restored_at_ms.unwrap() + 3 * HOUR,
        })
        .unwrap()
    {
        TaskEvent::GroupsChanged { groups } => {
            assert!(groups.iter().any(|group| group.id == complete.id))
        }
        other => panic!("expected GroupsChanged, got {other:?}"),
    }
}

#[test]
fn case_archived_group_creation_and_terminal_retry_both_conflict() {
    let dir = TestDir::new("archived-group");
    let store = open(dir.path()).unwrap();
    let task_group = add_group(&store, "archived", 3);
    let terminal = add_task(
        &store,
        &task_group,
        "terminal",
        1,
        TaskKind::Ai,
        None,
        &[],
        None,
    );
    let skipped = add_task(
        &store,
        &task_group,
        "skipped",
        2,
        TaskKind::Ai,
        None,
        &[],
        None,
    );
    store
        .apply(TaskMutation::Done {
            task_id: terminal.id.clone(),
            result: Some("first result".into()),
        })
        .unwrap();
    store
        .apply(TaskMutation::Skip {
            task_id: skipped.id.clone(),
        })
        .unwrap();
    store
        .apply(TaskMutation::ArchiveGroup {
            group_id: task_group.id.clone(),
        })
        .unwrap();

    expect_conflict(store.apply(TaskMutation::CreateTask(CreateTask {
        group_id: task_group.id.clone(),
        title: "new while archived".into(),
        details: "must wait for restore".into(),
        kind: TaskKind::Ai,
        target: None,
        depends_on: Vec::new(),
        related: Vec::new(),
        order: Some(2),
        command: None,
        sequence: false,
        source: TaskSource::Page,
        source_lead_id: None,
        session_id: None,
    })));

    expect_conflict(store.apply(TaskMutation::Retry {
        task_id: terminal.id.clone(),
    }));
    expect_conflict(store.apply(TaskMutation::Retry {
        task_id: skipped.id.clone(),
    }));
    let archived = group(&store, &task_group.id);
    assert!(archived.archived_at_ms.is_some());
    assert_eq!(archived.restored_at_ms, None);
}

#[test]
fn case_dependency_edits_recalculate_ready_and_blocked_immediately() {
    let dir = TestDir::new("dependency-state");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "dependency state", 3);
    let prerequisite = add_task(
        &store,
        &group,
        "prerequisite",
        1,
        TaskKind::Ai,
        None,
        &[],
        None,
    );
    let dependent = add_task(
        &store,
        &group,
        "dependent",
        2,
        TaskKind::Ai,
        None,
        &[],
        None,
    );
    assert_eq!(task(&store, &dependent.id).state, TaskState::Ready);
    store
        .apply(TaskMutation::AddDependency {
            task_id: dependent.id.clone(),
            depends_on: prerequisite.id.clone(),
        })
        .unwrap();
    assert_eq!(task(&store, &dependent.id).state, TaskState::Blocked);
    store
        .apply(TaskMutation::RemoveDependency {
            task_id: dependent.id.clone(),
            depends_on: prerequisite.id.clone(),
        })
        .unwrap();
    assert_eq!(task(&store, &dependent.id).state, TaskState::Ready);
}

#[test]
fn case_restart_recovery_fails_every_running_attempt_and_preserves_work() {
    let dir = TestDir::new("recovery");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "recovery", 3);
    add_task(&store, &group, "one", 1, TaskKind::Ai, Some("a"), &[], None);
    add_task(
        &store,
        &group,
        "two",
        2,
        TaskKind::Command,
        Some("b"),
        &[],
        None,
    );
    let one = claim(&store, "a", TaskKind::Ai).unwrap();
    let two = claim(&store, "b", TaskKind::Command).unwrap();
    let restarted = now_ms();
    store
        .apply(TaskMutation::RecoverRunning {
            restarted_at_ms: restarted,
        })
        .unwrap();
    for id in [&one.id, &two.id] {
        let failed = task(&store, id);
        assert_eq!(failed.state, TaskState::Failed);
        assert_eq!(
            failed.error.as_deref(),
            Some("server restarted during an active attempt; review side effects before retry")
        );
    }
    assert_eq!(task(&store, &one.id).details, "details for one");
}

#[test]
fn case_cycle_self_unknown_cross_group_are_rolled_back() {
    let dir = TestDir::new("graph");
    let store = open(dir.path()).unwrap();
    let first_group = add_group(&store, "first", 3);
    let second_group = add_group(&store, "second", 3);
    let a = add_task(&store, &first_group, "a", 1, TaskKind::Ai, None, &[], None);
    let b = add_task(&store, &first_group, "b", 2, TaskKind::Ai, None, &[], None);
    let outside = add_task(
        &store,
        &second_group,
        "outside",
        1,
        TaskKind::Ai,
        None,
        &[],
        None,
    );
    expect_invalid(store.apply(TaskMutation::AddDependency {
        task_id: a.id.clone(),
        depends_on: a.id.clone(),
    }));
    expect_invalid(store.apply(TaskMutation::AddDependency {
        task_id: a.id.clone(),
        depends_on: "missing".into(),
    }));
    expect_invalid(store.apply(TaskMutation::AddDependency {
        task_id: a.id.clone(),
        depends_on: outside.id.clone(),
    }));
    store
        .apply(TaskMutation::AddDependency {
            task_id: a.id.clone(),
            depends_on: b.id.clone(),
        })
        .unwrap();
    expect_invalid(store.apply(TaskMutation::AddDependency {
        task_id: b.id.clone(),
        depends_on: a.id.clone(),
    }));
    assert_eq!(task(&store, &b.id).depends_on, Vec::<String>::new());
}

#[test]
fn case_broken_database_is_storage_error_and_not_overwritten() {
    let dir = TestDir::new("broken");
    let bytes = b"this is not sqlite\0but keep it";
    fs::write(dir.path().join("tasks.db"), bytes).unwrap();
    let result = open(dir.path());
    match result {
        Err(TaskError::Storage(_)) => {}
        Err(other) => panic!("expected Storage, got {other:?}"),
        Ok(_) => panic!("expected Storage"),
    }
    assert_eq!(fs::read(dir.path().join("tasks.db")).unwrap(), bytes);
}

#[test]
fn case_two_concurrent_cycle_edges_cannot_both_commit() {
    let dir = TestDir::new("concurrent-cycle");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "concurrent cycle", 3);
    let a = add_task(&store, &group, "a", 1, TaskKind::Ai, None, &[], None);
    let b = add_task(&store, &group, "b", 2, TaskKind::Ai, None, &[], None);
    let barrier = Arc::new(Barrier::new(3));
    let mutate = |task_id: String, depends_on: String| {
        let store = store.clone();
        let barrier = barrier.clone();
        thread::spawn(move || {
            barrier.wait();
            store.apply(TaskMutation::AddDependency {
                task_id,
                depends_on,
            })
        })
    };
    let a_to_b = mutate(a.id.clone(), b.id.clone());
    let b_to_a = mutate(b.id.clone(), a.id.clone());
    barrier.wait();
    let results = [a_to_b.join().unwrap(), b_to_a.join().unwrap()];
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|result| matches!(result, Err(TaskError::Invalid(_))))
            .count(),
        1
    );
    let dependencies = task(&store, &a.id).depends_on.len() + task(&store, &b.id).depends_on.len();
    assert_eq!(dependencies, 1);
}

#[test]
fn case_continue_session_is_reused_and_none_makes_a_fresh_session() {
    let dir = TestDir::new("sessions");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "sessions", 3);
    let continued = add_task(
        &store,
        &group,
        "continued",
        1,
        TaskKind::Ai,
        Some("worker"),
        &[],
        Some("worker-task-session"),
    );
    let fresh = add_task(
        &store,
        &group,
        "fresh",
        2,
        TaskKind::Ai,
        Some("worker"),
        &[],
        None,
    );
    assert_eq!(continued.session_id, "worker-task-session");
    assert!(!fresh.session_id.is_empty());
    assert_ne!(fresh.session_id, continued.session_id);
}

#[test]
fn case_group_names_archive_due_and_commands_use_public_json_contract() {
    let dir = TestDir::new("json");
    let store = open(dir.path()).unwrap();
    let group = add_group(&store, "JSON", 3);
    let command = store
        .apply(TaskMutation::CreateTask(CreateTask {
            group_id: group.id.clone(),
            title: "command".into(),
            details: "run".into(),
            kind: TaskKind::Command,
            target: Some("runner".into()),
            depends_on: Vec::new(),
            related: Vec::new(),
            order: Some(1),
            command: Some(TaskCommand {
                line: Some("echo ok".into()),
                script: None,
                working_dir: Some(".".into()),
                timeout_seconds: Some(30),
            }),
            sequence: false,
            source: TaskSource::Cli,
            source_lead_id: None,
            session_id: None,
        }))
        .unwrap();
    assert!(matches!(command, TaskEvent::TasksChanged { .. }));
    let task = tasks(&store, Some(&group.id))[0].clone();
    let json = serde_json::to_value(&task).unwrap();
    assert_eq!(json["kind"], "command");
    assert_eq!(json["source"], "cli");
    assert_eq!(json["state"], "ready");
    assert_eq!(serde_json::from_value::<Task>(json).unwrap(), task);

    let any = add_task(&store, &group, "any task", 2, TaskKind::Ai, None, &[], None);
    let any_json = serde_json::to_value(&any).unwrap();
    assert_eq!(any_json["target"], "any");
    assert_eq!(serde_json::from_value::<Task>(any_json).unwrap(), any);
}
