use crate::{
    storage, ClaimRequest, Task, TaskError, TaskEvent, TaskMutation, TaskPage, TaskQuery,
    TaskStore, SCHEMA_VERSION,
};
use rusqlite::Connection;
use std::sync::Mutex;

pub(crate) struct SqliteTaskStore {
    pub(crate) connection: Mutex<Connection>,
}

impl SqliteTaskStore {
    pub(crate) fn new(connection: Connection) -> Self {
        Self {
            connection: Mutex::new(connection),
        }
    }
}

impl TaskStore for SqliteTaskStore {
    fn schema_version(&self) -> u32 {
        SCHEMA_VERSION
    }

    fn apply(&self, mutation: TaskMutation) -> Result<TaskEvent, TaskError> {
        let mut connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("task store lock was poisoned".into()))?;
        crate::transitions::apply(&mut connection, mutation)
    }

    fn query(&self, query: TaskQuery) -> Result<TaskPage, TaskError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("task store lock was poisoned".into()))?;
        crate::queries::query(&connection, query)
    }

    fn claim_ready(&self, claim: ClaimRequest) -> Result<Option<Task>, TaskError> {
        let mut connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("task store lock was poisoned".into()))?;
        crate::claims::claim_ready(&mut connection, claim)
    }
}

pub(crate) fn new_id(connection: &Connection, prefix: &str) -> Result<String, TaskError> {
    let random: String = connection
        .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
        .map_err(storage)?;
    Ok(format!("{prefix}_{random}"))
}
