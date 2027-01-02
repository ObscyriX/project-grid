use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use aic_coord::QuestionBlock;
use aic_store::{Card, CardKind, Store};
use aic_tasks::{
    AnswerQuestion, AttemptFailure, AttemptResult, ClaimRequest, OpenQuestion, Task, TaskEvent,
    TaskKind, TaskMutation, TaskPage, TaskQuery, TaskQuestion, TaskState, TaskStore,
};
use tokio::sync::Mutex as AsyncMutex;

use crate::runtime::{Runtime, RuntimeError};

const RESTART_FAILURE: &str =
    "server restarted during an active attempt; review side effects before retry";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskQueueStatus {
    pub enabled: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleWake {
    TaskAdded,
    DependencyTerminal,
    CardIdle,
    CardAdded,
    LimitChanged,
}

struct ProjectState {
    store: Arc<dyn TaskStore>,
    status: TaskQueueStatus,
}

pub struct TaskRuntime {
    runtime: Arc<Runtime>,
    store: Arc<Store>,
    projects: Mutex<HashMap<String, ProjectState>>,
    schedule_locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
}

impl TaskRuntime {
    pub(crate) fn runtime_ref(&self) -> &Arc<Runtime> {
        &self.runtime
    }

    pub(crate) fn store_ref(&self) -> &Arc<Store> {
        &self.store
    }

    pub(crate) fn open_projects(&self) -> Vec<String> {
        self.projects
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .filter_map(|(project, state)| state.status.enabled.then(|| project.clone()))
            .collect()
    }

    pub fn new(runtime: Arc<Runtime>, store: Arc<Store>) -> Arc<Self> {
        let tasks = Arc::new(Self {
            runtime,
            store,
            projects: Mutex::new(HashMap::new()),
            schedule_locks: Mutex::new(HashMap::new()),
        });
        tasks.runtime.attach_task_runtime(&tasks);
        tasks
    }

    pub async fn open_project(&self, project: &str) -> TaskQueueStatus {
        if let Some(state) = self
            .projects
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(project)
        {
            return state.status.clone();
        }
        if let Err(error) = self.store.ensure_task_gitignore(project) {
            let status = TaskQueueStatus {
                enabled: false,
                error: Some(format!(".gitignore update failed: {error}")),
            };
            self.projects
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .insert(
                    project.to_string(),
                    ProjectStatePlaceholder::status(status.clone()),
                );
            return status;
        }
        let dir = self.store.project_dir(project);
        match aic_tasks::open(&dir) {
            Ok(store) => {
                let status = TaskQueueStatus {
                    enabled: true,
                    error: None,
                };
                self.projects
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .insert(
                        project.to_string(),
                        ProjectState {
                            store,
                            status: status.clone(),
                        },
                    );
                status
            }
            Err(error) => {
                let status = TaskQueueStatus {
                    enabled: false,
                    error: Some(format!("task database could not be opened: {error:?}")),
                };
                self.projects
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .insert(
                        project.to_string(),
                        ProjectStatePlaceholder::status(status.clone()),
                    );
                status
            }
        }
    }

    pub async fn close_project(&self, project: &str) {
        self.projects
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(project);
        self.schedule_locks
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(project);
    }

    pub fn project_status(&self, project: &str) -> TaskQueueStatus {
        self.projects
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(project)
            .map(|state| state.status.clone())
            .unwrap_or_else(|| TaskQueueStatus {
                enabled: false,
                error: Some("task queue is not open".to_string()),
            })
    }

    pub async fn task_store(&self, project: &str) -> Result<Arc<dyn TaskStore>, RuntimeError> {
        if let Some(state) = self
            .projects
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(project)
            .map(|state| (state.store.clone(), state.status.enabled))
        {
            if state.1 {
                return Ok(state.0);
            }
        }
        let status = self.open_project(project).await;
        if status.enabled {
            return self
                .projects
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(project)
                .map(|state| state.store.clone())
                .ok_or_else(|| RuntimeError::Store("task store was not cached".to_string()));
        }
        Err(RuntimeError::Store(
            status
                .error
                .unwrap_or_else(|| "task queue is disabled".to_string()),
        ))
    }

    pub async fn open_question(
        &self,
        card: &str,
        question: QuestionBlock,
        attempt_no: Option<u64>,
        changed_files: bool,
    ) -> Result<TaskQuestion, RuntimeError> {
        let project = self
            .store
            .list_projects()
            .unwrap_or_default()
            .into_iter()
            .find(|project| project.cards.iter().any(|saved| saved.id == card))
            .ok_or_else(|| RuntimeError::NotFound(format!("card {card}")))?;
        let store = self.task_store(&project.id).await?;
        let task_id = if let Some(attempt) = attempt_no {
            match store.query(TaskQuery::Tasks {
                group_id: None,
                state: Some(TaskState::Running),
                archived: true,
            }) {
                Ok(TaskPage::Tasks(tasks)) => tasks
                    .into_iter()
                    .find(|task| {
                        task.card_id.as_deref() == Some(card) && task.attempt_no == attempt
                    })
                    .map(|task| task.id),
                _ => None,
            }
        } else {
            None
        };
        let session_id = if let Some(task_id) = task_id.as_deref() {
            match store.query(TaskQuery::Task {
                id: task_id.to_string(),
            }) {
                Ok(TaskPage::Task(task)) => task.session_id,
                _ => return Err(RuntimeError::NotFound(task_id.to_string())),
            }
        } else {
            card.to_string()
        };
        let items = crate::runtime::questions::join_items(std::slice::from_ref(&question))
            .into_iter()
            .map(|item| aic_tasks::QuestionItem {
                number: item.number,
                question: item.question,
                options: item.options,
                recommended: item.recommended,
            })
            .collect();
        match store.apply(TaskMutation::OpenQuestion(OpenQuestion {
            task_id,
            card_id: card.to_string(),
            session_id,
            attempt_no,
            items,
            changed_files,
        })) {
            Ok(TaskEvent::QuestionChanged { question }) => Ok(question),
            Ok(_) => Err(RuntimeError::Store(
                "unexpected question mutation result".to_string(),
            )),
            Err(error) => Err(RuntimeError::Store(format!("{error:?}"))),
        }
    }

    pub async fn answer_question(
        &self,
        id: &str,
        answers: AnswerQuestion,
    ) -> Result<TaskQuestion, RuntimeError> {
        for project in self.store.list_projects().unwrap_or_default() {
            if let Ok(store) = self.task_store(&project.id).await {
                if let Ok(TaskPage::Question(_question)) =
                    store.query(TaskQuery::Question { id: id.to_string() })
                {
                    match store.apply(TaskMutation::AnswerQuestion(answers)) {
                        Ok(TaskEvent::QuestionChanged { question }) => {
                            if question.task_id.is_some() {
                                self.wake(&project.id, ScheduleWake::TaskAdded);
                            } else {
                                let resume = crate::runtime::questions::question_resume_message(
                                    &question.items,
                                    &question.answers,
                                );
                                let _ = self
                                    .runtime
                                    .send(&project.id, &question.card_id, &resume)
                                    .await;
                            }
                            return Ok(question);
                        }
                        Ok(_) => {
                            return Err(RuntimeError::Store(
                                "unexpected question answer result".to_string(),
                            ));
                        }
                        Err(error) => {
                            return Err(RuntimeError::Store(format!("{error:?}")));
                        }
                    }
                }
            }
        }
        Err(RuntimeError::NotFound(format!("question {id}")))
    }

    fn schedule_lock(&self, project: &str) -> Arc<AsyncMutex<()>> {
        let mut locks = self
            .schedule_locks
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        locks
            .entry(project.to_string())
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    pub fn wake(&self, project: &str, _reason: ScheduleWake) {
        let this = match self.runtime.task_runtime() {
            Some(tasks) => tasks,
            None => return,
        };
        let project = project.to_string();
        tokio::spawn(async move {
            let _ = this.schedule(&project).await;
        });
    }

    pub async fn schedule(&self, project: &str) -> Result<usize, RuntimeError> {
        if !self.project_status(project).enabled {
            return Ok(0);
        }
        let lock = self.schedule_lock(project);
        let _guard = lock.lock().await;
        let store = self.task_store(project).await?;
        let project_data = self
            .store
            .load_project(project)
            .map_err(|error| RuntimeError::Store(error.to_string()))?;
        let mut started = 0usize;

        loop {
            let mut claimed_any = false;
            for card in &project_data.cards {
                if card.kind != CardKind::Ai {
                    continue;
                }
                if matches!(
                    self.runtime.status(project, &card.id),
                    Ok(status) if status.state == crate::runtime::CardState::Running
                ) {
                    continue;
                }
                let task = match store.claim_ready(ClaimRequest {
                    card_id: card.id.clone(),
                    kind: TaskKind::Ai,
                }) {
                    Ok(task) => task,
                    Err(error) => return Err(RuntimeError::Store(format!("{error:?}"))),
                };
                let Some(task) = task else {
                    continue;
                };
                claimed_any = true;

                if let Err(error) = self
                    .runtime
                    .start_task_locked(project, &card.id, &task)
                    .await
                {
                    let text = error.to_string();
                    if text.contains("human message") {
                        let _ = store.apply(TaskMutation::FailAttempt(AttemptFailure {
                            task_id: task.id.clone(),
                            attempt_no: Some(task.attempt_no),
                            error: "card became unavailable for human chat".to_string(),
                        }));
                        let _ = store.apply(TaskMutation::Retry {
                            task_id: task.id.clone(),
                        });
                    } else if text.contains("limit reached") || text.contains("running cards") {
                        let relieved = self.relieve_limit(project).await;
                        if relieved {
                            if let Err(error) = self
                                .runtime
                                .start_task_locked(project, &card.id, &task)
                                .await
                            {
                                let _ = store.apply(TaskMutation::FailAttempt(AttemptFailure {
                                    task_id: task.id.clone(),
                                    attempt_no: Some(task.attempt_no),
                                    error: error.to_string(),
                                }));
                            } else {
                                started += 1;
                            }
                        } else {
                            let _ = store.apply(TaskMutation::FailAttempt(AttemptFailure {
                                task_id: task.id.clone(),
                                attempt_no: Some(task.attempt_no),
                                error: text,
                            }));
                        }
                    } else if text.contains("task attempt is no longer running")
                        || text.contains("card stopped")
                    {
                        // A stop or stale attempt owns the terminal mutation.
                    } else {
                        let _ = store.apply(TaskMutation::FailAttempt(AttemptFailure {
                            task_id: task.id.clone(),
                            attempt_no: Some(task.attempt_no),
                            error: text,
                        }));
                    }
                    continue;
                }
                started += 1;
            }
            if !claimed_any {
                break;
            }
        }
        Ok(started)
    }

    async fn relieve_limit(&self, project: &str) -> bool {
        let project_data = match self.store.load_project(project) {
            Ok(project) => project,
            Err(_) => return false,
        };
        for card in &project_data.cards {
            if card.kind != CardKind::Ai {
                continue;
            }
            if let Ok(status) = self.runtime.status(project, &card.id) {
                if status.state == crate::runtime::CardState::Idle
                    && self.active_task(project, &card.id).await.is_none()
                {
                    if self.runtime.stop_card(project, &card.id).await.is_ok() {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub async fn active_task(&self, project: &str, card: &str) -> Option<Task> {
        let store = self.task_store(project).await.ok()?;
        match store.query(TaskQuery::Tasks {
            group_id: None,
            state: Some(TaskState::Running),
            archived: true,
        }) {
            Ok(TaskPage::Tasks(tasks)) => tasks
                .into_iter()
                .find(|task| task.card_id.as_deref() == Some(card))
                .or_else(|| None),
            _ => None,
        }
    }

    pub async fn start_claimed(&self, project: &str, task: Task) -> Result<(), RuntimeError> {
        let card = task
            .card_id
            .clone()
            .or_else(|| task.card_id.clone())
            .or_else(|| task.target.clone())
            .ok_or_else(|| RuntimeError::Invalid("task has no target card".to_string()))?;
        self.runtime.start_task_locked(project, &card, &task).await
    }

    pub async fn settle(
        &self,
        project: &str,
        task_id: &str,
        attempt_no: u64,
        result: Option<String>,
    ) -> Result<Task, RuntimeError> {
        let store = self.task_store(project).await?;
        match store.apply(TaskMutation::FinishAttempt(AttemptResult {
            task_id: task_id.to_string(),
            attempt_no,
            result,
        })) {
            Ok(TaskEvent::TasksChanged { tasks }) => tasks
                .into_iter()
                .find(|task| task.id == task_id)
                .ok_or_else(|| RuntimeError::NotFound(task_id.to_string())),
            Ok(_) => Err(RuntimeError::Store(
                "unexpected task mutation result".to_string(),
            )),
            Err(error) => Err(RuntimeError::Store(format!("{error:?}"))),
        }
    }

    pub async fn fail(
        &self,
        project: &str,
        task_id: &str,
        attempt_no: Option<u64>,
        error: impl Into<String>,
    ) -> Result<Task, RuntimeError> {
        let store = self.task_store(project).await?;
        match store.apply(TaskMutation::FailAttempt(AttemptFailure {
            task_id: task_id.to_string(),
            attempt_no,
            error: error.into(),
        })) {
            Ok(TaskEvent::TasksChanged { tasks }) => tasks
                .into_iter()
                .find(|task| task.id == task_id)
                .ok_or_else(|| RuntimeError::NotFound(task_id.to_string())),
            Ok(_) => Err(RuntimeError::Store(
                "unexpected task mutation result".to_string(),
            )),
            Err(error) => Err(RuntimeError::Store(format!("{error:?}"))),
        }
    }

    pub async fn stop_task(&self, project: &str, task_id: &str) -> Result<Task, RuntimeError> {
        let store = self.task_store(project).await?;
        let task = match store.query(TaskQuery::Task {
            id: task_id.to_string(),
        }) {
            Ok(TaskPage::Task(task)) => task,
            _ => return Err(RuntimeError::NotFound(task_id.to_string())),
        };
        let result = store.apply(TaskMutation::Cancel {
            task_id: task_id.to_string(),
            attempt_no: Some(task.attempt_no),
        });
        match result {
            Ok(TaskEvent::TasksChanged { tasks }) => {
                if let Some(card) = task.card_id.as_deref() {
                    let runtime = self.runtime.clone();
                    let project = project.to_string();
                    let card = card.to_string();
                    tokio::spawn(async move {
                        let _ = runtime.stop_card(&project, &card).await;
                    });
                }
                tasks
                    .into_iter()
                    .find(|task| task.id == task_id)
                    .ok_or_else(|| RuntimeError::NotFound(task_id.to_string()))
            }
            Ok(_) => Err(RuntimeError::Store(
                "unexpected task mutation result".to_string(),
            )),
            Err(error) => Err(RuntimeError::Store(format!("{error:?}"))),
        }
    }

    pub async fn set_card_device(
        &self,
        project: &str,
        card: &str,
        device: &str,
    ) -> Result<Card, RuntimeError> {
        self.check_card_mutation(project, card).await?;
        let mut card_data = self
            .store
            .load_project(project)
            .map_err(|error| RuntimeError::Store(error.to_string()))?
            .cards
            .into_iter()
            .find(|saved| saved.id == card)
            .ok_or_else(|| RuntimeError::NotFound(card.to_string()))?;
        let _ = self.runtime.stop_card(project, card).await;
        card_data.device = device.to_string();
        self.store
            .update_card(project, card_data.clone())
            .map_err(|error| RuntimeError::Store(error.to_string()))?;
        Ok(card_data)
    }

    pub async fn remove_card(&self, project: &str, card: &str) -> Result<(), RuntimeError> {
        self.check_card_mutation(project, card).await?;
        let _ = self.runtime.stop_card(project, card).await;
        self.store
            .remove_card(project, card)
            .map_err(|error| RuntimeError::Store(error.to_string()))
    }

    async fn check_card_mutation(&self, project: &str, card: &str) -> Result<(), RuntimeError> {
        let store = self.task_store(project).await?;
        let groups = match store.query(TaskQuery::Groups { archived: true }) {
            Ok(TaskPage::Groups(groups)) => groups,
            _ => return Ok(()),
        };
        for group in groups {
            let tasks = match store.query(TaskQuery::Tasks {
                group_id: Some(group.id),
                state: None,
                archived: true,
            }) {
                Ok(TaskPage::Tasks(tasks)) => tasks,
                _ => continue,
            };
            for task in tasks {
                if matches!(
                    task.state,
                    TaskState::Blocked
                        | TaskState::Ready
                        | TaskState::Running
                        | TaskState::WaitingAnswer
                ) && (task.target.as_deref() == Some(card)
                    || task.card_id.as_deref() == Some(card))
                {
                    return Err(RuntimeError::Invalid(format!(
                        "card {} has unfinished task {}",
                        card, task.id
                    )));
                }
            }
        }
        Ok(())
    }

    pub async fn recover_running(&self, project: &str, now_ms: u64) -> Result<usize, RuntimeError> {
        let store = self.task_store(project).await?;
        let before = match store.query(TaskQuery::Tasks {
            group_id: None,
            state: Some(TaskState::Running),
            archived: true,
        }) {
            Ok(TaskPage::Tasks(tasks)) => tasks.len(),
            _ => 0,
        };
        match store.apply(TaskMutation::RecoverRunning {
            restarted_at_ms: now_ms,
        }) {
            Ok(_) => Ok(before),
            Err(error) => Err(RuntimeError::Store(format!("{error:?}"))),
        }
    }

    pub async fn archive_due(&self, now_ms: u64) -> Result<usize, RuntimeError> {
        let mut archived = 0usize;
        let projects = self.store.list_projects().unwrap_or_default();
        for project in projects {
            let store = match self.task_store(&project.id).await {
                Ok(store) => store,
                Err(_) => continue,
            };
            match store.apply(TaskMutation::ArchiveDue { now_ms }) {
                Ok(TaskEvent::GroupsChanged { groups }) => archived += groups.len(),
                Ok(_) => {}
                Err(error) => return Err(RuntimeError::Store(format!("{error:?}"))),
            }
        }
        let _ = now_ms;
        Ok(archived)
    }

    pub async fn shutdown(&self) {
        let projects: Vec<String> = self
            .projects
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .keys()
            .cloned()
            .collect();
        for project in projects {
            if let Ok(store) = self.task_store(&project).await {
                if let Ok(TaskPage::Tasks(tasks)) = store.query(TaskQuery::Tasks {
                    group_id: None,
                    state: Some(TaskState::Running),
                    archived: true,
                }) {
                    for task in tasks {
                        let _ = store.apply(TaskMutation::FailAttempt(AttemptFailure {
                            task_id: task.id,
                            attempt_no: Some(task.attempt_no),
                            error: RESTART_FAILURE.to_string(),
                        }));
                    }
                }
            }
        }
        self.runtime.shutdown().await;
    }
}

// Placeholder keeps open-project cache insertion concise without weakening the public status type.
struct ProjectStatePlaceholder;
impl ProjectStatePlaceholder {
    fn status(status: TaskQueueStatus) -> ProjectState {
        ProjectState {
            store: Arc::new(DisabledTaskStore),
            status,
        }
    }
}

struct DisabledTaskStore;
impl TaskStore for DisabledTaskStore {
    fn schema_version(&self) -> u32 {
        0
    }
    fn apply(&self, _mutation: TaskMutation) -> Result<TaskEvent, aic_tasks::TaskError> {
        Err(aic_tasks::TaskError::Storage(
            "task queue is disabled".into(),
        ))
    }
    fn query(&self, _query: TaskQuery) -> Result<TaskPage, aic_tasks::TaskError> {
        Err(aic_tasks::TaskError::Storage(
            "task queue is disabled".into(),
        ))
    }
    fn claim_ready(&self, _claim: ClaimRequest) -> Result<Option<Task>, aic_tasks::TaskError> {
        Ok(None)
    }
}
