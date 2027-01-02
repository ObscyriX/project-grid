use crate::{
    storage, QuestionAnswer, QuestionItem, QuestionState, Task, TaskCommand, TaskError, TaskGroup,
    TaskKind, TaskPage, TaskProgress, TaskQuery, TaskQuestion, TaskSource, TaskState,
};
use rusqlite::{params, Connection, Row};
use std::collections::HashMap;

pub(crate) fn query(connection: &Connection, query: TaskQuery) -> Result<TaskPage, TaskError> {
    match query {
        TaskQuery::Groups { archived } => {
            let ids = group_ids(connection, archived)?;
            let groups = ids
                .into_iter()
                .map(|id| load_group(connection, &id))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(TaskPage::Groups(groups))
        }
        TaskQuery::Group { id } => Ok(TaskPage::Group(load_group(connection, &id)?)),
        TaskQuery::Tasks {
            group_id,
            state,
            archived,
        } => Ok(TaskPage::Tasks(load_tasks(
            connection,
            group_id.as_deref(),
            state.as_ref(),
            archived,
        )?)),
        TaskQuery::Task { id } => Ok(TaskPage::Task(load_task(connection, &id)?)),
        TaskQuery::Questions { card_id, state } => Ok(TaskPage::Questions(load_questions(
            connection,
            card_id.as_deref(),
            state.as_ref(),
        )?)),
        TaskQuery::Question { id } => Ok(TaskPage::Question(load_question(connection, &id)?)),
    }
}

pub(crate) fn load_task(connection: &Connection, id: &str) -> Result<Task, TaskError> {
    let mut tasks = select_tasks(connection, "WHERE t.id = ?1", params![id])?;
    tasks
        .pop()
        .ok_or_else(|| TaskError::NotFound(format!("task {id} not found")))
}

pub(crate) fn load_tasks(
    connection: &Connection,
    group_id: Option<&str>,
    state: Option<&TaskState>,
    archived: bool,
) -> Result<Vec<Task>, TaskError> {
    let state = state.map(TaskState::as_str);
    select_tasks(
        connection,
        r#"
JOIN task_groups g ON g.id = t.group_id
WHERE (?1 IS NULL OR t.group_id = ?1)
  AND (?2 IS NULL OR t.state = ?2)
  AND (?3 = 1 OR g.archived_at_ms IS NULL)
ORDER BY g.order_no, g.created_at_ms, t.order_no, t.created_at_ms, t.id"#,
        params![group_id, state, i64::from(archived)],
    )
}

fn select_tasks(
    connection: &Connection,
    suffix: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<Task>, TaskError> {
    let sql = format!(
        "SELECT t.id, t.group_id, t.title, t.details, t.kind, t.target_card, t.state,
                t.order_no, t.created_at_ms, t.updated_at_ms, t.started_at_ms,
                t.answered_at_ms, t.finished_at_ms, t.result, t.error, t.session_id,
                t.session_card_id, t.attempt_no, t.source, t.source_lead_id,
                t.command_line, t.script, t.working_dir, t.timeout_seconds, t.waiting_detail
         FROM tasks t {suffix}"
    );
    let mut statement = connection.prepare(&sql).map_err(storage)?;
    let rows = statement
        .query_map(params, task_base_from_row)
        .map_err(storage)?;
    let mut tasks = rows.collect::<Result<Vec<_>, _>>().map_err(storage)?;
    drop(statement);
    for task in &mut tasks {
        task.depends_on = strings_for(
            connection,
            "SELECT depends_on FROM task_dependencies WHERE task_id = ?1 ORDER BY depends_on",
            &task.id,
        )?;
        task.related = strings_for(
            connection,
            "SELECT related_task FROM task_related WHERE task_id = ?1 ORDER BY related_task",
            &task.id,
        )?;
    }
    Ok(tasks)
}

fn task_base_from_row(row: &Row<'_>) -> rusqlite::Result<Task> {
    let kind = TaskKind::from_str(&row.get::<_, String>(4)?).ok_or_else(sql_value_error)?;
    let state = TaskState::from_str(&row.get::<_, String>(6)?).ok_or_else(sql_value_error)?;
    let source = TaskSource::from_str(&row.get::<_, String>(18)?).ok_or_else(sql_value_error)?;
    let line = row.get::<_, Option<String>>(20)?;
    let script = row.get::<_, Option<String>>(21)?;
    let command = if line.is_some() || script.is_some() {
        Some(TaskCommand {
            line,
            script,
            working_dir: row.get(22)?,
            timeout_seconds: row.get::<_, Option<i64>>(23)?.map(sql_u64).transpose()?,
        })
    } else {
        None
    };
    Ok(Task {
        id: row.get(0)?,
        group_id: row.get(1)?,
        title: row.get(2)?,
        details: row.get(3)?,
        kind,
        target: row.get(5)?,
        state,
        depends_on: Vec::new(),
        related: Vec::new(),
        order: row.get(7)?,
        created_at_ms: sql_u64(row.get(8)?)?,
        updated_at_ms: sql_u64(row.get(9)?)?,
        started_at_ms: sql_optional_u64(row.get(10)?)?,
        answered_at_ms: sql_optional_u64(row.get(11)?)?,
        finished_at_ms: sql_optional_u64(row.get(12)?)?,
        result: row.get(13)?,
        error: row.get(14)?,
        session_id: row.get(15)?,
        card_id: row.get(16)?,
        attempt_no: sql_u64(row.get(17)?)?,
        source,
        source_lead_id: row.get(19)?,
        command,
        waiting_detail: row.get(24)?,
    })
}

pub(crate) fn load_group(connection: &Connection, id: &str) -> Result<TaskGroup, TaskError> {
    let mut statement = connection
        .prepare(
            "SELECT id, name, order_no, archive_after_hours, created_at_ms, updated_at_ms,
                    archived_at_ms, restored_at_ms
             FROM task_groups WHERE id = ?1",
        )
        .map_err(storage)?;
    let group = statement
        .query_row([id], group_base_from_row)
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                TaskError::NotFound(format!("group {id} not found"))
            }
            other => storage(other),
        })?;
    drop(statement);
    group_with_tasks(connection, group)
}

fn group_ids(connection: &Connection, archived: bool) -> Result<Vec<String>, TaskError> {
    let sql = if archived {
        "SELECT id FROM task_groups ORDER BY order_no, created_at_ms, id"
    } else {
        "SELECT id FROM task_groups WHERE archived_at_ms IS NULL
         ORDER BY order_no, created_at_ms, id"
    };
    strings(connection, sql, [])
}

fn group_base_from_row(row: &Row<'_>) -> rusqlite::Result<TaskGroup> {
    Ok(TaskGroup {
        id: row.get(0)?,
        name: row.get(1)?,
        order: row.get(2)?,
        archive_after_hours: sql_u32(row.get(3)?)?,
        created_at_ms: sql_u64(row.get(4)?)?,
        updated_at_ms: sql_u64(row.get(5)?)?,
        archived_at_ms: sql_optional_u64(row.get(6)?)?,
        restored_at_ms: sql_optional_u64(row.get(7)?)?,
        progress: TaskProgress {
            done: 0,
            skipped: 0,
            total: 0,
        },
        tasks: Vec::new(),
    })
}

fn group_with_tasks(connection: &Connection, mut group: TaskGroup) -> Result<TaskGroup, TaskError> {
    group.tasks = load_tasks(connection, Some(&group.id), None, true)?;
    group.progress.total = group.tasks.len();
    group.progress.done = group
        .tasks
        .iter()
        .filter(|task| task.state == TaskState::Done)
        .count();
    group.progress.skipped = group
        .tasks
        .iter()
        .filter(|task| task.state == TaskState::Skipped)
        .count();
    Ok(group)
}

pub(crate) fn load_question(connection: &Connection, id: &str) -> Result<TaskQuestion, TaskError> {
    load_questions_where(connection, "WHERE id = ?1", [id]).and_then(|mut questions| {
        questions
            .pop()
            .ok_or_else(|| TaskError::NotFound(format!("question {id} not found")))
    })
}

pub(crate) fn load_questions(
    connection: &Connection,
    card_id: Option<&str>,
    state: Option<&QuestionState>,
) -> Result<Vec<TaskQuestion>, TaskError> {
    let state = state.map(QuestionState::as_str);
    load_questions_where(
        connection,
        r#"WHERE (?1 IS NULL OR card_id = ?1)
             AND (?2 IS NULL OR state = ?2)
          ORDER BY asked_at_ms, id"#,
        params![card_id, state],
    )
}

fn load_questions_where(
    connection: &Connection,
    suffix: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<TaskQuestion>, TaskError> {
    let sql = format!(
        "SELECT id, task_id, card_id, session_id, state, items_json, answers_json,
                changed_files, asked_at_ms, answered_at_ms
         FROM task_questions {suffix}"
    );
    let mut statement = connection.prepare(&sql).map_err(storage)?;
    let rows = statement
        .query_map(params, question_from_row)
        .map_err(storage)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(storage)
}

fn question_from_row(row: &Row<'_>) -> rusqlite::Result<TaskQuestion> {
    let state = QuestionState::from_str(&row.get::<_, String>(4)?).ok_or_else(sql_value_error)?;
    let items_json: String = row.get(5)?;
    let answers_json: Option<String> = row.get(6)?;
    let items: Vec<QuestionItem> = serde_json::from_str(&items_json).map_err(json_sql_error)?;
    let answers: Vec<QuestionAnswer> = answers_json
        .map(|value| serde_json::from_str(&value))
        .transpose()
        .map_err(json_sql_error)?
        .unwrap_or_default();
    Ok(TaskQuestion {
        id: row.get(0)?,
        task_id: row.get(1)?,
        card_id: row.get(2)?,
        session_id: row.get(3)?,
        state,
        items,
        answers,
        changed_files: row.get::<_, i64>(7)? != 0,
        asked_at_ms: sql_u64(row.get(8)?)?,
        answered_at_ms: sql_optional_u64(row.get(9)?)?,
    })
}

pub(crate) fn strings_for(
    connection: &Connection,
    sql: &str,
    value: &str,
) -> Result<Vec<String>, TaskError> {
    strings(connection, sql, [value])
}

pub(crate) fn strings(
    connection: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<String>, TaskError> {
    let mut statement = connection.prepare(sql).map_err(storage)?;
    let rows = statement
        .query_map(params, |row| row.get(0))
        .map_err(storage)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(storage)
}

pub(crate) fn task_state_map(
    connection: &Connection,
    group_id: &str,
) -> Result<HashMap<String, TaskState>, TaskError> {
    let mut statement = connection
        .prepare("SELECT id, state FROM tasks WHERE group_id = ?1")
        .map_err(storage)?;
    let rows = statement
        .query_map([group_id], |row| {
            let state =
                TaskState::from_str(&row.get::<_, String>(1)?).ok_or_else(sql_value_error)?;
            Ok((row.get::<_, String>(0)?, state))
        })
        .map_err(storage)?;
    Ok(rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(storage)?
        .into_iter()
        .collect())
}

fn sql_u64(value: i64) -> rusqlite::Result<u64> {
    u64::try_from(value).map_err(|_| sql_value_error())
}

fn sql_optional_u64(value: Option<i64>) -> rusqlite::Result<Option<u64>> {
    value.map(sql_u64).transpose()
}

fn sql_u32(value: i64) -> rusqlite::Result<u32> {
    u32::try_from(value).map_err(|_| sql_value_error())
}

fn sql_value_error() -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        rusqlite::types::Type::Integer,
        Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid task-store value",
        )),
    )
}

fn json_sql_error(error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
}

impl TaskState {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Blocked => "blocked",
            Self::Ready => "ready",
            Self::Running => "running",
            Self::WaitingAnswer => "waiting_answer",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }

    pub(crate) fn from_str(value: &str) -> Option<Self> {
        match value {
            "blocked" => Some(Self::Blocked),
            "ready" => Some(Self::Ready),
            "running" => Some(Self::Running),
            "waiting_answer" => Some(Self::WaitingAnswer),
            "done" => Some(Self::Done),
            "failed" => Some(Self::Failed),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }
}

impl TaskKind {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Ai => "ai",
            Self::Command => "command",
        }
    }

    pub(crate) fn from_str(value: &str) -> Option<Self> {
        match value {
            "ai" => Some(Self::Ai),
            "command" => Some(Self::Command),
            _ => None,
        }
    }
}

impl TaskSource {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Cli => "cli",
            Self::Ai => "ai",
        }
    }

    pub(crate) fn from_str(value: &str) -> Option<Self> {
        match value {
            "page" => Some(Self::Page),
            "cli" => Some(Self::Cli),
            "ai" => Some(Self::Ai),
            _ => None,
        }
    }
}

impl QuestionState {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Answered => "answered",
            Self::Skipped => "skipped",
        }
    }

    pub(crate) fn from_str(value: &str) -> Option<Self> {
        match value {
            "open" => Some(Self::Open),
            "answered" => Some(Self::Answered),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }
}
