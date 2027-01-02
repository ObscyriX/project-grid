use crate::{storage, ClaimRequest, Task, TaskError};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

pub(crate) fn claim_ready(
    connection: &mut Connection,
    claim: ClaimRequest,
) -> Result<Option<Task>, TaskError> {
    if claim.card_id.is_empty() {
        return Err(TaskError::Invalid("card ID cannot be empty".into()));
    }
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage)?;
    let card_busy: bool = transaction
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM tasks
                WHERE state = 'running' AND session_card_id = ?1
             )",
            [&claim.card_id],
            |row| row.get(0),
        )
        .map_err(storage)?;
    if card_busy {
        transaction.commit().map_err(storage)?;
        return Ok(None);
    }
    let selected: Option<(String, i64)> = transaction
        .query_row(
            r#"SELECT t.id, t.attempt_no
               FROM tasks t
               JOIN task_groups g ON g.id = t.group_id
               WHERE t.state = 'ready'
                 AND t.kind = ?1
                 AND g.archived_at_ms IS NULL
                 AND (
                     (t.answered_at_ms IS NOT NULL AND t.session_card_id = ?2)
                     OR
                     (t.answered_at_ms IS NULL
                      AND (t.target_card IS NULL OR t.target_card = ?2))
                 )
               ORDER BY
                 CASE WHEN t.answered_at_ms IS NULL THEN 1 ELSE 0 END,
                 t.answered_at_ms,
                 t.order_no,
                 t.created_at_ms,
                 t.id
               LIMIT 1"#,
            params![claim.kind.as_str(), claim.card_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    let Some((id, attempt_no)) = selected else {
        transaction.commit().map_err(storage)?;
        return Ok(None);
    };
    let at_ms = i64::try_from(crate::now_ms()).map_err(storage)?;
    let next_attempt = attempt_no
        .checked_add(1)
        .ok_or_else(|| TaskError::Storage("task attempt number overflow".into()))?;
    let changed = transaction
        .execute(
            "UPDATE tasks
             SET state = 'running', session_card_id = ?2, attempt_no = ?3,
                 started_at_ms = ?4, updated_at_ms = ?4, finished_at_ms = NULL,
                 waiting_detail = NULL
             WHERE id = ?1 AND state = 'ready' AND attempt_no = ?5",
            params![id, claim.card_id, next_attempt, at_ms, attempt_no],
        )
        .map_err(storage)?;
    if changed != 1 {
        transaction.rollback().map_err(storage)?;
        return Ok(None);
    }
    let task = crate::queries::load_task(&transaction, &id)?;
    transaction.commit().map_err(storage)?;
    Ok(Some(task))
}
