use crate::{storage, TaskError, TaskStore, BUSY_TIMEOUT, SCHEMA_VERSION};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::path::Path;
use std::sync::Arc;

pub fn open(project_dir: &Path) -> Result<Arc<dyn TaskStore>, TaskError> {
    std::fs::create_dir_all(project_dir).map_err(storage)?;
    let path = project_dir.join("tasks.db");
    let existed = path.exists();
    let mut connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(storage)?;
    connection.busy_timeout(BUSY_TIMEOUT).map_err(storage)?;
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .map_err(storage)?;
    validate_existing(&connection, existed)?;
    let mode: String = connection
        .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))
        .map_err(storage)?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(TaskError::Storage("could not enable WAL".into()));
    }
    initialize_schema(&mut connection)?;
    Ok(Arc::new(crate::store::SqliteTaskStore::new(connection)))
}

fn validate_existing(connection: &Connection, existed: bool) -> Result<(), TaskError> {
    let check: String = connection
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(storage)?;
    if check != "ok" {
        return Err(TaskError::Storage(format!(
            "database integrity check failed: {check}"
        )));
    }
    let version: u32 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(storage)?;
    if version != 0 && version != SCHEMA_VERSION {
        return Err(TaskError::Storage(format!(
            "unsupported task database schema version {version}"
        )));
    }
    if existed && version == 0 {
        let object_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE name NOT LIKE 'sqlite_%'",
                [],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if object_count != 0 {
            return Err(TaskError::Storage(
                "unversioned database already contains application objects".into(),
            ));
        }
    }
    if version == SCHEMA_VERSION {
        validate_schema(connection)?;
    }
    Ok(())
}

fn validate_schema(connection: &Connection) -> Result<(), TaskError> {
    let schemas: [(&str, &[&str]); 5] = [
        (
            "task_groups",
            &[
                "id",
                "name",
                "order_no",
                "archive_after_hours",
                "created_at_ms",
                "updated_at_ms",
                "archived_at_ms",
                "restored_at_ms",
            ],
        ),
        (
            "tasks",
            &[
                "id",
                "group_id",
                "title",
                "details",
                "kind",
                "target_card",
                "state",
                "order_no",
                "created_at_ms",
                "updated_at_ms",
                "started_at_ms",
                "answered_at_ms",
                "finished_at_ms",
                "result",
                "error",
                "session_id",
                "session_card_id",
                "attempt_no",
                "source",
                "source_lead_id",
                "command_line",
                "script",
                "working_dir",
                "timeout_seconds",
                "waiting_detail",
            ],
        ),
        ("task_dependencies", &["task_id", "depends_on"]),
        ("task_related", &["task_id", "related_task"]),
        (
            "task_questions",
            &[
                "id",
                "task_id",
                "card_id",
                "session_id",
                "state",
                "items_json",
                "answers_json",
                "changed_files",
                "asked_at_ms",
                "answered_at_ms",
            ],
        ),
    ];
    for (table, expected_columns) in schemas {
        let found: Option<String> = connection
            .query_row(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        if found.is_none() {
            return Err(TaskError::Storage(format!(
                "task database is missing table {table}"
            )));
        }
        let mut statement = connection
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(storage)?;
        let actual_columns = statement
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        if actual_columns.len() != expected_columns.len()
            || expected_columns
                .iter()
                .any(|column| !actual_columns.iter().any(|actual| actual == column))
        {
            return Err(TaskError::Storage(format!(
                "task database table {table} has an unsupported shape"
            )));
        }
    }
    let index: Option<String> = connection
        .query_row(
            "SELECT name FROM sqlite_master
             WHERE type = 'index' AND name = 'tasks_one_running_per_card'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage)?;
    if index.is_none() {
        return Err(TaskError::Storage(
            "task database is missing its running-claim index".into(),
        ));
    }
    Ok(())
}

fn initialize_schema(connection: &mut Connection) -> Result<(), TaskError> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage)?;
    let version: u32 = transaction
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(storage)?;
    if version == SCHEMA_VERSION {
        transaction.commit().map_err(storage)?;
        return Ok(());
    }
    if version != 0 {
        return Err(TaskError::Storage(format!(
            "unsupported task database schema version {version}"
        )));
    }
    transaction
        .execute_batch(
            r#"
CREATE TABLE task_groups (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    order_no INTEGER NOT NULL,
    archive_after_hours INTEGER NOT NULL CHECK(archive_after_hours >= 0),
    created_at_ms INTEGER NOT NULL CHECK(created_at_ms >= 0),
    updated_at_ms INTEGER NOT NULL CHECK(updated_at_ms >= 0),
    archived_at_ms INTEGER NULL CHECK(archived_at_ms >= 0),
    restored_at_ms INTEGER NULL CHECK(restored_at_ms >= 0)
);
CREATE TABLE tasks (
    id TEXT PRIMARY KEY,
    group_id TEXT NOT NULL REFERENCES task_groups(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    details TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('ai','command')),
    target_card TEXT NULL,
    state TEXT NOT NULL CHECK(state IN ('blocked','ready','running','waiting_answer','done','failed','skipped')),
    order_no INTEGER NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK(created_at_ms >= 0),
    updated_at_ms INTEGER NOT NULL CHECK(updated_at_ms >= 0),
    started_at_ms INTEGER NULL CHECK(started_at_ms >= 0),
    answered_at_ms INTEGER NULL CHECK(answered_at_ms >= 0),
    finished_at_ms INTEGER NULL CHECK(finished_at_ms >= 0),
    result TEXT NULL,
    error TEXT NULL,
    session_id TEXT NOT NULL,
    session_card_id TEXT NULL,
    attempt_no INTEGER NOT NULL CHECK(attempt_no >= 0),
    source TEXT NOT NULL CHECK(source IN ('page','cli','ai')),
    source_lead_id TEXT NULL,
    command_line TEXT NULL,
    script TEXT NULL,
    working_dir TEXT NULL,
    timeout_seconds INTEGER NULL CHECK(timeout_seconds > 0),
    waiting_detail TEXT NULL
);
CREATE TABLE task_dependencies (
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    depends_on TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    PRIMARY KEY(task_id, depends_on)
);
CREATE TABLE task_related (
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    related_task TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    PRIMARY KEY(task_id, related_task)
);
CREATE TABLE task_questions (
    id TEXT PRIMARY KEY,
    task_id TEXT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    card_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('open','answered','skipped')),
    items_json TEXT NOT NULL,
    answers_json TEXT NULL,
    changed_files INTEGER NOT NULL CHECK(changed_files IN (0,1)),
    asked_at_ms INTEGER NOT NULL CHECK(asked_at_ms >= 0),
    answered_at_ms INTEGER NULL CHECK(answered_at_ms >= 0)
);
CREATE INDEX task_groups_visible_order ON task_groups(archived_at_ms, order_no, created_at_ms);
CREATE INDEX tasks_group_state_order ON tasks(group_id, state, order_no, created_at_ms);
CREATE INDEX tasks_claim_order ON tasks(kind, state, answered_at_ms, order_no, created_at_ms);
CREATE INDEX task_dependencies_reverse ON task_dependencies(depends_on, task_id);
CREATE INDEX task_related_reverse ON task_related(related_task, task_id);
CREATE INDEX task_questions_card_state ON task_questions(card_id, state, asked_at_ms);
CREATE INDEX task_questions_task_state ON task_questions(task_id, state);
CREATE UNIQUE INDEX tasks_one_running_per_card
    ON tasks(session_card_id) WHERE state = 'running' AND session_card_id IS NOT NULL;
PRAGMA user_version = 1;
"#,
        )
        .map_err(storage)?;
    transaction.commit().map_err(storage)
}
