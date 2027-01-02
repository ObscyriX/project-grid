use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod claims;
mod dependencies;
mod queries;
mod questions;
mod schema;
mod store;
mod transitions;

pub use schema::open;

pub(crate) const SCHEMA_VERSION: u32 = 1;
pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Blocked,
    Ready,
    Running,
    WaitingAnswer,
    Done,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    Ai,
    Command,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskSource {
    Page,
    Cli,
    Ai,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionState {
    Open,
    Answered,
    Skipped,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TaskError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    Storage(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskProgress {
    pub done: usize,
    pub skipped: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskGroup {
    pub id: String,
    pub name: String,
    pub order: i64,
    pub archive_after_hours: u32,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub archived_at_ms: Option<u64>,
    pub restored_at_ms: Option<u64>,
    pub progress: TaskProgress,
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskCommand {
    pub line: Option<String>,
    pub script: Option<String>,
    pub working_dir: Option<String>,
    pub timeout_seconds: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub group_id: String,
    pub title: String,
    pub details: String,
    pub kind: TaskKind,
    #[serde(with = "target_serde")]
    pub target: Option<String>,
    pub state: TaskState,
    pub depends_on: Vec<String>,
    pub related: Vec<String>,
    pub order: i64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub started_at_ms: Option<u64>,
    pub answered_at_ms: Option<u64>,
    pub finished_at_ms: Option<u64>,
    pub result: Option<String>,
    pub error: Option<String>,
    pub session_id: String,
    pub card_id: Option<String>,
    pub attempt_no: u64,
    pub source: TaskSource,
    pub source_lead_id: Option<String>,
    pub command: Option<TaskCommand>,
    pub waiting_detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreateGroup {
    pub name: String,
    pub archive_after_hours: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreateTask {
    pub group_id: String,
    pub title: String,
    pub details: String,
    pub kind: TaskKind,
    pub target: Option<String>,
    pub depends_on: Vec<String>,
    pub related: Vec<String>,
    pub order: Option<i64>,
    pub command: Option<TaskCommand>,
    pub sequence: bool,
    pub source: TaskSource,
    pub source_lead_id: Option<String>,
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditTask {
    pub id: String,
    pub title: Option<String>,
    pub details: Option<String>,
    pub target: Option<Option<String>>,
    pub depends_on: Option<Vec<String>>,
    pub related: Option<Vec<String>>,
    pub order: Option<i64>,
    pub command: Option<Option<TaskCommand>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AttemptResult {
    pub task_id: String,
    pub attempt_no: u64,
    pub result: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AttemptFailure {
    pub task_id: String,
    pub attempt_no: Option<u64>,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestionItem {
    pub number: u32,
    pub question: String,
    pub options: Vec<String>,
    pub recommended: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskQuestion {
    pub id: String,
    pub task_id: Option<String>,
    pub card_id: String,
    pub session_id: String,
    pub state: QuestionState,
    pub items: Vec<QuestionItem>,
    pub answers: Vec<QuestionAnswer>,
    pub changed_files: bool,
    pub asked_at_ms: u64,
    pub answered_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestionAnswer {
    pub number: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OpenQuestion {
    pub task_id: Option<String>,
    pub card_id: String,
    pub session_id: String,
    pub attempt_no: Option<u64>,
    pub items: Vec<QuestionItem>,
    pub changed_files: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnswerQuestion {
    pub id: String,
    pub answers: Vec<QuestionAnswer>,
    pub use_recommendations: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClaimRequest {
    pub card_id: String,
    pub kind: TaskKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TaskMutation {
    CreateGroup(CreateGroup),
    CreateTask(CreateTask),
    EditTask(EditTask),
    AddDependency {
        task_id: String,
        depends_on: String,
    },
    RemoveDependency {
        task_id: String,
        depends_on: String,
    },
    Cancel {
        task_id: String,
        attempt_no: Option<u64>,
    },
    Done {
        task_id: String,
        result: Option<String>,
    },
    Retry {
        task_id: String,
    },
    Skip {
        task_id: String,
    },
    ArchiveGroup {
        group_id: String,
    },
    RestoreGroup {
        group_id: String,
        now_ms: u64,
    },
    ArchiveDue {
        now_ms: u64,
    },
    WaitForApproval {
        task_id: String,
        attempt_no: u64,
    },
    ApprovalGranted {
        task_id: String,
        attempt_no: u64,
    },
    FinishAttempt(AttemptResult),
    FailAttempt(AttemptFailure),
    RecoverRunning {
        restarted_at_ms: u64,
    },
    OpenQuestion(OpenQuestion),
    AnswerQuestion(AnswerQuestion),
    CloseQuestion {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TaskQuery {
    Groups {
        archived: bool,
    },
    Group {
        id: String,
    },
    Tasks {
        group_id: Option<String>,
        state: Option<TaskState>,
        archived: bool,
    },
    Task {
        id: String,
    },
    Questions {
        card_id: Option<String>,
        state: Option<QuestionState>,
    },
    Question {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TaskPage {
    Groups(Vec<TaskGroup>),
    Group(TaskGroup),
    Tasks(Vec<Task>),
    Task(Task),
    Questions(Vec<TaskQuestion>),
    Question(TaskQuestion),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TaskEvent {
    GroupChanged { group: TaskGroup },
    GroupsChanged { groups: Vec<TaskGroup> },
    TasksChanged { tasks: Vec<Task> },
    QuestionChanged { question: TaskQuestion },
}

pub trait TaskStore: Send + Sync {
    fn schema_version(&self) -> u32;
    fn apply(&self, mutation: TaskMutation) -> Result<TaskEvent, TaskError>;
    fn query(&self, query: TaskQuery) -> Result<TaskPage, TaskError>;
    fn claim_ready(&self, claim: ClaimRequest) -> Result<Option<Task>, TaskError>;
}

mod target_serde {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(target: &Option<String>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(target.as_deref().unwrap_or("any"))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        if value == "any" {
            Ok(None)
        } else {
            Ok(Some(value))
        }
    }
}

pub(crate) fn storage(error: impl std::fmt::Display) -> TaskError {
    TaskError::Storage(error.to_string())
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
