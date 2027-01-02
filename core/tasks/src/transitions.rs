use crate::{
    now_ms, storage, AttemptFailure, AttemptResult, CreateGroup, CreateTask, EditTask, Task,
    TaskCommand, TaskError, TaskEvent, TaskKind, TaskMutation, TaskState,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use std::collections::HashSet;

pub(crate) fn apply(
    connection: &mut Connection,
    mutation: TaskMutation,
) -> Result<TaskEvent, TaskError> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage)?;
    let event = apply_mutation(&transaction, mutation)?;
    transaction.commit().map_err(storage)?;
    Ok(event)
}

fn apply_mutation(
    transaction: &Transaction<'_>,
    mutation: TaskMutation,
) -> Result<TaskEvent, TaskError> {
    match mutation {
        TaskMutation::CreateGroup(input) => create_group(transaction, input),
        TaskMutation::CreateTask(input) => create_task(transaction, input),
        TaskMutation::EditTask(input) => edit_task(transaction, input),
        TaskMutation::AddDependency {
            task_id,
            depends_on,
        } => change_dependency(transaction, &task_id, &depends_on, true),
        TaskMutation::RemoveDependency {
            task_id,
            depends_on,
        } => change_dependency(transaction, &task_id, &depends_on, false),
        TaskMutation::Cancel {
            task_id,
            attempt_no,
        } => cancel(transaction, &task_id, attempt_no),
        TaskMutation::Done { task_id, result } => finish_manually(transaction, &task_id, result),
        TaskMutation::Retry { task_id } => retry(transaction, &task_id),
        TaskMutation::Skip { task_id } => skip(transaction, &task_id),
        TaskMutation::ArchiveGroup { group_id } => archive_group(transaction, &group_id),
        TaskMutation::RestoreGroup { group_id, now_ms } => {
            restore_group(transaction, &group_id, now_ms)
        }
        TaskMutation::ArchiveDue { now_ms } => archive_due(transaction, now_ms),
        TaskMutation::WaitForApproval {
            task_id,
            attempt_no,
        } => set_approval_wait(transaction, &task_id, attempt_no, true),
        TaskMutation::ApprovalGranted {
            task_id,
            attempt_no,
        } => set_approval_wait(transaction, &task_id, attempt_no, false),
        TaskMutation::FinishAttempt(input) => finish_attempt(transaction, input),
        TaskMutation::FailAttempt(input) => fail_attempt(transaction, input),
        TaskMutation::RecoverRunning { restarted_at_ms } => {
            recover_running(transaction, restarted_at_ms)
        }
        TaskMutation::OpenQuestion(input) => crate::questions::open(transaction, input),
        TaskMutation::AnswerQuestion(input) => crate::questions::answer(transaction, input),
        TaskMutation::CloseQuestion { id } => crate::questions::close(transaction, &id),
    }
}

fn create_group(transaction: &Transaction<'_>, input: CreateGroup) -> Result<TaskEvent, TaskError> {
    if input.name.trim().is_empty() {
        return Err(TaskError::Invalid("group name cannot be empty".into()));
    }
    let id = crate::store::new_id(transaction, "g")?;
    let order: i64 = transaction
        .query_row(
            "SELECT COALESCE(MAX(order_no), 0) + 1 FROM task_groups",
            [],
            |row| row.get(0),
        )
        .map_err(storage)?;
    let at_ms = at_i64()?;
    transaction
        .execute(
            "INSERT INTO task_groups(
                id, name, order_no, archive_after_hours, created_at_ms, updated_at_ms,
                archived_at_ms, restored_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?5, NULL, NULL)",
            params![
                id,
                input.name,
                order,
                i64::from(input.archive_after_hours.unwrap_or(3)),
                at_ms
            ],
        )
        .map_err(storage)?;
    Ok(TaskEvent::GroupChanged {
        group: crate::queries::load_group(transaction, &id)?,
    })
}

fn create_task(
    transaction: &Transaction<'_>,
    mut input: CreateTask,
) -> Result<TaskEvent, TaskError> {
    if input.title.trim().is_empty() {
        return Err(TaskError::Invalid("task title cannot be empty".into()));
    }
    let archived: Option<i64> = transaction
        .query_row(
            "SELECT archived_at_ms FROM task_groups WHERE id = ?1",
            [&input.group_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage)?
        .ok_or_else(|| TaskError::NotFound(format!("group {} not found", input.group_id)))?;
    if archived.is_some() {
        return Err(TaskError::Conflict(
            "cannot create a task in an archived group".into(),
        ));
    }
    validate_command(input.kind, input.command.as_ref())?;
    if input.sequence {
        if let Some(previous) = transaction
            .query_row(
                "SELECT id FROM tasks WHERE group_id = ?1
                 ORDER BY order_no DESC, created_at_ms DESC, id DESC LIMIT 1",
                [&input.group_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(storage)?
        {
            input.depends_on.push(previous);
        }
    }
    deduplicate_explicit_edges(&mut input.depends_on)?;
    deduplicate_explicit_edges(&mut input.related)?;
    let id = crate::store::new_id(transaction, "t")?;
    let order = match input.order {
        Some(order) => order,
        None => transaction
            .query_row(
                "SELECT COALESCE(MAX(order_no), 0) + 1 FROM tasks WHERE group_id = ?1",
                [&input.group_id],
                |row| row.get(0),
            )
            .map_err(storage)?,
    };
    let session_id = input.session_id.unwrap_or_else(|| format!("task-{id}"));
    let (line, script, working_dir, timeout) = command_columns(input.command);
    let at_ms = at_i64()?;
    transaction
        .execute(
            "INSERT INTO tasks(
                id, group_id, title, details, kind, target_card, state, order_no,
                created_at_ms, updated_at_ms, started_at_ms, answered_at_ms,
                finished_at_ms, result, error, session_id, session_card_id,
                attempt_no, source, source_lead_id, command_line, script,
                working_dir, timeout_seconds, waiting_detail
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, 'blocked', ?7, ?8, ?8, NULL, NULL,
                NULL, NULL, NULL, ?9, NULL, 0, ?10, ?11, ?12, ?13, ?14, ?15, NULL
             )",
            params![
                id,
                input.group_id,
                input.title,
                input.details,
                input.kind.as_str(),
                input.target,
                order,
                at_ms,
                session_id,
                input.source.as_str(),
                input.source_lead_id,
                line,
                script,
                working_dir,
                timeout
            ],
        )
        .map_err(storage)?;
    crate::dependencies::set_dependencies(transaction, &id, &input.depends_on)?;
    crate::dependencies::set_related(transaction, &id, &input.related)?;
    crate::dependencies::recalculate_group(transaction, &input.group_id)?;
    touch_group(transaction, &input.group_id, at_ms)?;
    Ok(TaskEvent::TasksChanged {
        tasks: vec![crate::queries::load_task(transaction, &id)?],
    })
}

fn edit_task(transaction: &Transaction<'_>, input: EditTask) -> Result<TaskEvent, TaskError> {
    let task = crate::queries::load_task(transaction, &input.id)?;
    if task.state == TaskState::Running
        || task.state == TaskState::Done
        || task.state == TaskState::Skipped
    {
        return Err(TaskError::Conflict(format!(
            "task {} cannot be edited while {:?}",
            task.id, task.state
        )));
    }
    if input
        .title
        .as_deref()
        .is_some_and(|value| value.trim().is_empty())
    {
        return Err(TaskError::Invalid("task title cannot be empty".into()));
    }
    let command = input.command.clone().unwrap_or(task.command.clone());
    validate_command(task.kind, command.as_ref())?;
    let at_ms = at_i64()?;
    if let Some(title) = input.title {
        transaction
            .execute(
                "UPDATE tasks SET title = ?2 WHERE id = ?1",
                params![task.id, title],
            )
            .map_err(storage)?;
    }
    if let Some(details) = input.details {
        transaction
            .execute(
                "UPDATE tasks SET details = ?2 WHERE id = ?1",
                params![task.id, details],
            )
            .map_err(storage)?;
    }
    if let Some(target) = input.target {
        transaction
            .execute(
                "UPDATE tasks SET target_card = ?2 WHERE id = ?1",
                params![task.id, target],
            )
            .map_err(storage)?;
    }
    if let Some(command) = input.command {
        let (line, script, working_dir, timeout) = command_columns(command);
        transaction
            .execute(
                "UPDATE tasks
                 SET command_line = ?2, script = ?3, working_dir = ?4,
                     timeout_seconds = ?5
                 WHERE id = ?1",
                params![task.id, line, script, working_dir, timeout],
            )
            .map_err(storage)?;
    }
    if let Some(order) = input.order {
        transaction
            .execute(
                "UPDATE tasks SET order_no = ?2 WHERE id = ?1",
                params![task.id, order],
            )
            .map_err(storage)?;
    }
    if let Some(dependencies) = input.depends_on.as_deref() {
        crate::dependencies::set_dependencies(transaction, &task.id, dependencies)?;
    }
    if let Some(related) = input.related.as_deref() {
        crate::dependencies::set_related(transaction, &task.id, related)?;
    }
    transaction
        .execute(
            "UPDATE tasks SET updated_at_ms = ?2 WHERE id = ?1",
            params![task.id, at_ms],
        )
        .map_err(storage)?;
    let mut changed = crate::dependencies::recalculate_group(transaction, &task.group_id)?;
    if !changed.contains(&task.id) {
        changed.push(task.id.clone());
    }
    touch_group(transaction, &task.group_id, at_ms)?;
    tasks_changed(transaction, changed)
}

fn change_dependency(
    transaction: &Transaction<'_>,
    task_id: &str,
    depends_on: &str,
    add: bool,
) -> Result<TaskEvent, TaskError> {
    let task = crate::queries::load_task(transaction, task_id)?;
    if task.state == TaskState::Running
        || task.state == TaskState::Done
        || task.state == TaskState::Skipped
    {
        return Err(TaskError::Conflict(
            "dependency changes are not allowed in this task state".into(),
        ));
    }
    if add {
        crate::dependencies::add_dependency(transaction, task_id, depends_on)?;
    } else {
        crate::dependencies::remove_dependency(transaction, task_id, depends_on)?;
    }
    let mut changed = crate::dependencies::recalculate_group(transaction, &task.group_id)?;
    if !changed.contains(&task.id) {
        changed.push(task.id.clone());
    }
    touch_group(transaction, &task.group_id, at_i64()?)?;
    tasks_changed(transaction, changed)
}

fn cancel(
    transaction: &Transaction<'_>,
    task_id: &str,
    attempt_no: Option<u64>,
) -> Result<TaskEvent, TaskError> {
    let task = crate::queries::load_task(transaction, task_id)?;
    require_running_attempt(&task, attempt_no)?;
    fail_task(transaction, &task, "stopped by you".into(), now_ms())?;
    changed_after_task(transaction, &task.group_id, task_id)
}

fn finish_manually(
    transaction: &Transaction<'_>,
    task_id: &str,
    result: Option<String>,
) -> Result<TaskEvent, TaskError> {
    let task = crate::queries::load_task(transaction, task_id)?;
    if !matches!(
        task.state,
        TaskState::Blocked | TaskState::Ready | TaskState::WaitingAnswer | TaskState::Failed
    ) {
        return Err(TaskError::Conflict(
            "only blocked, ready, waiting-answer, or failed tasks can be marked done".into(),
        ));
    }
    crate::questions::close_open_for_task(transaction, task_id)?;
    transaction
        .execute(
            "UPDATE tasks SET state = 'done', result = ?2, error = NULL,
                    finished_at_ms = ?3, updated_at_ms = ?3, waiting_detail = NULL
             WHERE id = ?1",
            params![task_id, result, at_i64()?],
        )
        .map_err(storage)?;
    changed_after_task(transaction, &task.group_id, task_id)
}

fn retry(transaction: &Transaction<'_>, task_id: &str) -> Result<TaskEvent, TaskError> {
    let task = crate::queries::load_task(transaction, task_id)?;
    if !matches!(task.state, TaskState::Failed | TaskState::WaitingAnswer) {
        return Err(TaskError::Conflict(
            "retry is allowed only for failed or waiting-answer tasks".into(),
        ));
    }
    crate::questions::close_open_for_task(transaction, task_id)?;
    let at_ms = at_i64()?;
    transaction
        .execute(
            "UPDATE tasks
             SET state = 'ready', result = NULL, error = NULL, finished_at_ms = NULL,
                 started_at_ms = NULL, answered_at_ms = NULL, waiting_detail = NULL,
                 updated_at_ms = ?2
             WHERE id = ?1",
            params![task_id, at_ms],
        )
        .map_err(storage)?;
    changed_after_task(transaction, &task.group_id, task_id)
}

fn skip(transaction: &Transaction<'_>, task_id: &str) -> Result<TaskEvent, TaskError> {
    let task = crate::queries::load_task(transaction, task_id)?;
    if matches!(task.state, TaskState::Done | TaskState::Skipped) {
        return Err(TaskError::Conflict("task is already terminal".into()));
    }
    crate::questions::close_open_for_task(transaction, task_id)?;
    let at_ms = at_i64()?;
    transaction
        .execute(
            "UPDATE tasks SET state = 'skipped', finished_at_ms = ?2, updated_at_ms = ?2,
                    waiting_detail = NULL
             WHERE id = ?1",
            params![task_id, at_ms],
        )
        .map_err(storage)?;
    changed_after_task(transaction, &task.group_id, task_id)
}

fn archive_group(transaction: &Transaction<'_>, group_id: &str) -> Result<TaskEvent, TaskError> {
    let group = crate::queries::load_group(transaction, group_id)?;
    if group.archived_at_ms.is_some() {
        return Err(TaskError::Conflict("group is already archived".into()));
    }
    if group.tasks.is_empty()
        || group
            .tasks
            .iter()
            .any(|task| !matches!(task.state, TaskState::Done | TaskState::Skipped))
    {
        return Err(TaskError::Conflict(
            "only a nonempty fully terminal group can be archived".into(),
        ));
    }
    let at_ms = at_i64()?;
    transaction
        .execute(
            "UPDATE task_groups SET archived_at_ms = ?2, updated_at_ms = ?2 WHERE id = ?1",
            params![group_id, at_ms],
        )
        .map_err(storage)?;
    Ok(TaskEvent::GroupChanged {
        group: crate::queries::load_group(transaction, group_id)?,
    })
}

fn restore_group(
    transaction: &Transaction<'_>,
    group_id: &str,
    now_ms: u64,
) -> Result<TaskEvent, TaskError> {
    let group = crate::queries::load_group(transaction, group_id)?;
    if group.archived_at_ms.is_none() {
        return Err(TaskError::Conflict("group is not archived".into()));
    }
    let at_ms = i64::try_from(now_ms).map_err(storage)?;
    transaction
        .execute(
            "UPDATE task_groups
             SET archived_at_ms = NULL, restored_at_ms = ?2, updated_at_ms = ?2
             WHERE id = ?1",
            params![group_id, at_ms],
        )
        .map_err(storage)?;
    Ok(TaskEvent::GroupChanged {
        group: crate::queries::load_group(transaction, group_id)?,
    })
}

fn archive_due(
    transaction: &Transaction<'_>,
    supplied_now_ms: u64,
) -> Result<TaskEvent, TaskError> {
    let now = i64::try_from(supplied_now_ms).map_err(storage)?;
    let mut statement = transaction
        .prepare(
            "SELECT g.id, g.archive_after_hours, g.restored_at_ms, MAX(t.finished_at_ms)
             FROM task_groups g
             JOIN tasks t ON t.group_id = g.id
             WHERE g.archived_at_ms IS NULL
             GROUP BY g.id
             HAVING COUNT(t.id) > 0
                AND SUM(CASE WHEN t.state IN ('done','skipped') THEN 0 ELSE 1 END) = 0",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
            ))
        })
        .map_err(storage)?;
    let eligible: Vec<_> = rows.collect::<Result<Vec<_>, _>>().map_err(storage)?;
    drop(statement);
    let mut changed = Vec::new();
    for (group_id, hours, restored_at, last_finished) in eligible {
        let Some(last_finished) = last_finished else {
            continue;
        };
        let baseline = restored_at.map_or(last_finished, |restored| restored.max(last_finished));
        let due = baseline
            .checked_add(hours.saturating_mul(60 * 60 * 1000))
            .unwrap_or(i64::MAX);
        if now >= due {
            let updated = transaction
                .execute(
                    "UPDATE task_groups
                     SET archived_at_ms = ?2, updated_at_ms = ?2
                     WHERE id = ?1 AND archived_at_ms IS NULL",
                    params![group_id, now],
                )
                .map_err(storage)?;
            if updated == 1 {
                changed.push(group_id);
            }
        }
    }
    let groups = changed
        .into_iter()
        .map(|id| crate::queries::load_group(transaction, &id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(TaskEvent::GroupsChanged { groups })
}

fn set_approval_wait(
    transaction: &Transaction<'_>,
    task_id: &str,
    attempt_no: u64,
    waiting: bool,
) -> Result<TaskEvent, TaskError> {
    let task = crate::queries::load_task(transaction, task_id)?;
    require_running_attempt(&task, Some(attempt_no))?;
    if !waiting && task.waiting_detail.as_deref() != Some("waiting for approval") {
        return Err(TaskError::Conflict(
            "task is not waiting for approval".into(),
        ));
    }
    let at_ms = at_i64()?;
    transaction
        .execute(
            "UPDATE tasks SET waiting_detail = ?2, updated_at_ms = ?3
             WHERE id = ?1 AND state = 'running' AND attempt_no = ?4",
            params![
                task_id,
                waiting.then_some("waiting for approval"),
                at_ms,
                i64::try_from(attempt_no).map_err(storage)?
            ],
        )
        .map_err(storage)?;
    touch_group(transaction, &task.group_id, at_ms)?;
    tasks_changed(transaction, vec![task_id.to_string()])
}

fn finish_attempt(
    transaction: &Transaction<'_>,
    input: AttemptResult,
) -> Result<TaskEvent, TaskError> {
    let task = crate::queries::load_task(transaction, &input.task_id)?;
    require_running_attempt(&task, Some(input.attempt_no))?;
    let at_ms = at_i64()?;
    transaction
        .execute(
            "UPDATE tasks SET state = 'done', result = ?2, error = NULL,
                    finished_at_ms = ?3, updated_at_ms = ?3, waiting_detail = NULL
             WHERE id = ?1 AND state = 'running'",
            params![input.task_id, input.result, at_ms],
        )
        .map_err(storage)?;
    changed_after_task(transaction, &task.group_id, &input.task_id)
}

fn fail_attempt(
    transaction: &Transaction<'_>,
    input: AttemptFailure,
) -> Result<TaskEvent, TaskError> {
    let task = crate::queries::load_task(transaction, &input.task_id)?;
    require_running_attempt(&task, input.attempt_no)?;
    fail_task(transaction, &task, input.error, now_ms())?;
    changed_after_task(transaction, &task.group_id, &input.task_id)
}

fn fail_task(
    transaction: &Transaction<'_>,
    task: &Task,
    error: String,
    finished_at_ms: u64,
) -> Result<(), TaskError> {
    transaction
        .execute(
            "UPDATE tasks SET state = 'failed', error = ?2, finished_at_ms = ?3,
                    updated_at_ms = ?3, waiting_detail = NULL
             WHERE id = ?1 AND state = 'running'",
            params![
                task.id,
                error,
                i64::try_from(finished_at_ms).map_err(storage)?
            ],
        )
        .map_err(storage)?;
    Ok(())
}

fn recover_running(
    transaction: &Transaction<'_>,
    restarted_at_ms: u64,
) -> Result<TaskEvent, TaskError> {
    let ids = crate::queries::strings(
        transaction,
        "SELECT id FROM tasks WHERE state = 'running' ORDER BY id",
        [],
    )?;
    transaction
        .execute(
            "UPDATE tasks
             SET state = 'failed',
                 error = 'server restarted during an active attempt; review side effects before retry',
                 finished_at_ms = ?1, updated_at_ms = ?1, waiting_detail = NULL
             WHERE state = 'running'",
            [i64::try_from(restarted_at_ms).map_err(storage)?],
        )
        .map_err(storage)?;
    for id in &ids {
        let group_id = crate::dependencies::task_group(transaction, id)?;
        touch_group(transaction, &group_id, at_i64()?)?;
    }
    let tasks = ids
        .into_iter()
        .map(|id| crate::queries::load_task(transaction, &id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(TaskEvent::TasksChanged { tasks })
}

fn require_running_attempt(task: &Task, attempt_no: Option<u64>) -> Result<(), TaskError> {
    if task.state != TaskState::Running {
        return Err(TaskError::Conflict("task has no running attempt".into()));
    }
    if attempt_no.is_some_and(|attempt| attempt != task.attempt_no) {
        return Err(TaskError::Conflict("stale task attempt".into()));
    }
    Ok(())
}

fn changed_after_task(
    transaction: &Transaction<'_>,
    group_id: &str,
    task_id: &str,
) -> Result<TaskEvent, TaskError> {
    let mut changed = crate::dependencies::recalculate_group(transaction, group_id)?;
    if !changed.contains(&task_id.to_string()) {
        changed.push(task_id.to_string());
    }
    touch_group(transaction, group_id, at_i64()?)?;
    tasks_changed(transaction, changed)
}

fn tasks_changed(
    transaction: &Transaction<'_>,
    mut ids: Vec<String>,
) -> Result<TaskEvent, TaskError> {
    ids.sort();
    ids.dedup();
    let tasks = ids
        .into_iter()
        .map(|id| crate::queries::load_task(transaction, &id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(TaskEvent::TasksChanged { tasks })
}

fn touch_group(transaction: &Transaction<'_>, group_id: &str, at_ms: i64) -> Result<(), TaskError> {
    transaction
        .execute(
            "UPDATE task_groups SET updated_at_ms = ?2 WHERE id = ?1",
            params![group_id, at_ms],
        )
        .map_err(storage)?;
    Ok(())
}

fn validate_command(kind: TaskKind, command: Option<&TaskCommand>) -> Result<(), TaskError> {
    match kind {
        TaskKind::Ai => {
            if command.is_some() {
                Err(TaskError::Invalid("AI tasks cannot have a command".into()))
            } else {
                Ok(())
            }
        }
        TaskKind::Command => {
            let Some(command) = command else {
                return Ok(());
            };
            let line = command
                .line
                .as_deref()
                .filter(|value| !value.trim().is_empty());
            let script = command
                .script
                .as_deref()
                .filter(|value| !value.trim().is_empty());
            if line.is_some() == script.is_some() {
                return Err(TaskError::Invalid(
                    "command tasks require exactly one of line or script".into(),
                ));
            }
            if command.timeout_seconds == Some(0) {
                return Err(TaskError::Invalid(
                    "command timeout must be positive".into(),
                ));
            }
            Ok(())
        }
    }
}

fn command_columns(
    command: Option<TaskCommand>,
) -> (Option<String>, Option<String>, Option<String>, Option<i64>) {
    match command {
        Some(command) => (
            command.line,
            command.script,
            command.working_dir,
            command
                .timeout_seconds
                .map(|value| i64::try_from(value).unwrap_or(i64::MAX)),
        ),
        None => (None, None, None, None),
    }
}

fn deduplicate_explicit_edges(values: &mut Vec<String>) -> Result<(), TaskError> {
    let mut unique = HashSet::new();
    for value in values.iter() {
        if value.is_empty() {
            return Err(TaskError::Invalid("task edge cannot be empty".into()));
        }
        if !unique.insert(value.clone()) {
            return Err(TaskError::Conflict("duplicate task edge".into()));
        }
    }
    Ok(())
}

fn at_i64() -> Result<i64, TaskError> {
    i64::try_from(now_ms()).map_err(storage)
}
