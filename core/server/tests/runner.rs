use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use aic_agent::ApprovalMode;
use aic_server::{Runtime, RuntimeError, RuntimeOptions, TaskRuntime};
use aic_store::{CardKind, NewCard, NewProject, Store};
use aic_tasks::{
    ClaimRequest, CreateGroup, CreateTask, TaskCommand, TaskKind, TaskMutation, TaskQuery,
    TaskSource, TaskState,
};
use tempfile::TempDir;

async fn harness() -> (
    TempDir,
    Arc<Store>,
    Arc<Runtime>,
    Arc<TaskRuntime>,
    String,
    String,
) {
    let dir = TempDir::new().unwrap();
    let store = Arc::new(Store::new(dir.path()));
    static NEXT_PROJECT: AtomicUsize = AtomicUsize::new(1);
    let project_id = format!("runner-p{}", NEXT_PROJECT.fetch_add(1, Ordering::Relaxed));
    let project = store
        .create_project(NewProject {
            name: project_id.clone(),
            ..NewProject::default()
        })
        .unwrap();
    let card = store
        .add_card(
            &project.id,
            NewCard {
                name: "runner".into(),
                kind: CardKind::Runner,
                created_by: "human".into(),
                ..NewCard::default()
            },
        )
        .unwrap();
    let options = RuntimeOptions::with_pi(Vec::new());
    let runtime = Runtime::new(store.clone(), options);
    let tasks = TaskRuntime::new(runtime.clone(), store.clone());
    assert!(tasks.open_project(&project.id).await.enabled);
    (dir, store, runtime, tasks, card.id, project.id)
}

async fn claimed_command(
    tasks: &TaskRuntime,
    project: &str,
    card: &str,
    source: TaskSource,
) -> aic_tasks::Task {
    let store = tasks.task_store(project).await.unwrap();
    let group = match store
        .apply(TaskMutation::CreateGroup(CreateGroup {
            name: "g".into(),
            archive_after_hours: None,
        }))
        .unwrap()
    {
        aic_tasks::TaskEvent::GroupChanged { group } => group,
        other => panic!("unexpected task event: {other:?}"),
    };
    store
        .apply(TaskMutation::CreateTask(CreateTask {
            group_id: group.id,
            title: "run".into(),
            details: "details".into(),
            kind: TaskKind::Command,
            target: Some(card.into()),
            depends_on: Vec::new(),
            related: Vec::new(),
            order: Some(1),
            command: Some(TaskCommand {
                line: Some("echo runner-ok".into()),
                script: None,
                working_dir: Some(".".into()),
                timeout_seconds: Some(5),
            }),
            sequence: false,
            source,
            source_lead_id: None,
            session_id: None,
        }))
        .unwrap();
    let page = match store
        .query(TaskQuery::Tasks {
            group_id: None,
            state: Some(TaskState::Ready),
            archived: true,
        })
        .unwrap()
    {
        aic_tasks::TaskPage::Tasks(tasks) => tasks,
        other => panic!("unexpected task page: {other:?}"),
    };
    let ready = page.into_iter().next().unwrap();
    store
        .claim_ready(ClaimRequest {
            card_id: card.into(),
            kind: TaskKind::Command,
        })
        .unwrap()
        .unwrap_or(ready)
}

#[tokio::test]
async fn page_command_bypasses_prestart_approval() {
    let (_dir, _store, _runtime, tasks, card, project) = harness().await;
    let task = claimed_command(&tasks, &project, &card, TaskSource::Page).await;
    let result = tasks.start_runner(task).await;
    assert!(result.is_ok(), "{result:?}");
}

#[tokio::test]
async fn cli_and_ai_commands_wait_before_spawn() {
    let (_dir, _store, runtime, tasks, card, project) = harness().await;
    runtime.approvals().set_mode(ApprovalMode::Manual);
    let cli = claimed_command(&tasks, &project, &card, TaskSource::Cli).await;
    let handle = tokio::spawn({
        let tasks = tasks.clone();
        let cli = cli.clone();
        async move { tasks.start_runner(cli).await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let pending = runtime.approvals().list_pending();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].task_id.as_deref(), Some(cli.id.as_str()));
    assert_eq!(pending[0].attempt_no, Some(cli.attempt_no));
    let id = pending[0].id;
    assert!(runtime
        .approvals()
        .decide(id, aic_agent::ApprovalDecision::Allow)
        .is_some());
    assert!(handle.await.unwrap().is_ok());
}

#[tokio::test]
async fn runner_never_accepts_an_ai_task_or_question() {
    let (_dir, _store, _runtime, tasks, _card, project) = harness().await;
    let ai = aic_tasks::Task {
        kind: TaskKind::Ai,
        ..claimed_command(&tasks, &project, "missing", TaskSource::Page).await
    };
    assert!(matches!(
        tasks.start_runner(ai).await,
        Err(RuntimeError::Invalid(_))
    ));
}

#[tokio::test]
async fn approval_wait_is_running_with_detail_and_owns_card() {
    let (_dir, _store, runtime, tasks, card, project) = harness().await;
    runtime.approvals().set_mode(ApprovalMode::Manual);
    let task = claimed_command(&tasks, &project, &card, TaskSource::Cli).await;
    let handle = tokio::spawn({
        let tasks = tasks.clone();
        let task = task.clone();
        async move { tasks.start_runner(task).await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let store = tasks.task_store(&project).await.unwrap();
    let saved = match store
        .query(TaskQuery::Task {
            id: task.id.clone(),
        })
        .unwrap()
    {
        aic_tasks::TaskPage::Task(task) => task,
        other => panic!("unexpected task page: {other:?}"),
    };
    assert_eq!(
        saved.waiting_detail.as_deref(),
        Some("waiting for approval")
    );
    let pending = runtime.approvals().list_pending();
    assert_eq!(pending.len(), 1);
    assert_eq!(
        runtime
            .approvals()
            .decide(pending[0].id, aic_agent::ApprovalDecision::Allow),
        Some(pending[0].clone())
    );
    assert!(handle.await.unwrap().is_ok());
}
