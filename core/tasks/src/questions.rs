use crate::{
    now_ms, storage, AnswerQuestion, OpenQuestion, QuestionAnswer, QuestionState, TaskError,
    TaskEvent, TaskQuestion, TaskState,
};
use rusqlite::{params, OptionalExtension, Transaction};
use std::collections::{HashMap, HashSet};

pub(crate) fn open(
    transaction: &Transaction<'_>,
    input: OpenQuestion,
) -> Result<TaskEvent, TaskError> {
    validate_items(&input)?;
    if input.card_id.is_empty() || input.session_id.is_empty() {
        return Err(TaskError::Invalid(
            "question card and session IDs cannot be empty".into(),
        ));
    }
    if let Some(task_id) = input.task_id.as_deref() {
        let task = transaction
            .query_row(
                "SELECT state, session_id, session_card_id, attempt_no
                 FROM tasks WHERE id = ?1",
                [task_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(storage)?
            .ok_or_else(|| TaskError::NotFound(format!("task {task_id} not found")))?;
        if task.0 != TaskState::Running.as_str()
            || input.attempt_no != Some(u64::try_from(task.3).map_err(storage)?)
            || task.1 != input.session_id
            || task.2.as_deref() != Some(input.card_id.as_str())
        {
            return Err(TaskError::Conflict(
                "question does not match the current task attempt".into(),
            ));
        }
        let already_open: bool = transaction
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM task_questions WHERE task_id = ?1 AND state = 'open')",
                [task_id],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if already_open {
            return Err(TaskError::Conflict(
                "the task already has an open question".into(),
            ));
        }
        transaction
            .execute(
                "UPDATE tasks
                 SET state = 'waiting_answer', session_card_id = ?2, waiting_detail = NULL,
                     updated_at_ms = ?3
                 WHERE id = ?1 AND state = 'running'",
                params![
                    task_id,
                    input.card_id,
                    i64::try_from(now_ms()).map_err(storage)?
                ],
            )
            .map_err(storage)?;
    } else if input.attempt_no.is_some() {
        return Err(TaskError::Invalid(
            "a direct question cannot have an attempt number".into(),
        ));
    }
    let id = crate::store::new_id(transaction, "q")?;
    let items_json = serde_json::to_string(&input.items)
        .map_err(|error| TaskError::Storage(error.to_string()))?;
    let asked_at_ms = i64::try_from(now_ms()).map_err(storage)?;
    transaction
        .execute(
            "INSERT INTO task_questions(
                id, task_id, card_id, session_id, state, items_json, answers_json,
                changed_files, asked_at_ms, answered_at_ms
             ) VALUES (?1, ?2, ?3, ?4, 'open', ?5, NULL, ?6, ?7, NULL)",
            params![
                id,
                input.task_id,
                input.card_id,
                input.session_id,
                items_json,
                i64::from(input.changed_files),
                asked_at_ms,
            ],
        )
        .map_err(storage)?;
    Ok(TaskEvent::QuestionChanged {
        question: crate::queries::load_question(transaction, &id)?,
    })
}

pub(crate) fn answer(
    transaction: &Transaction<'_>,
    input: AnswerQuestion,
) -> Result<TaskEvent, TaskError> {
    let question = crate::queries::load_question(transaction, &input.id)?;
    if question.state != QuestionState::Open {
        return Err(TaskError::Conflict("question is not open".into()));
    }
    if input.use_recommendations && !input.answers.is_empty() {
        return Err(TaskError::Invalid(
            "recommendation answers cannot be mixed with explicit answers".into(),
        ));
    }
    let answers = if input.use_recommendations {
        question
            .items
            .iter()
            .map(|item| QuestionAnswer {
                number: item.number,
                text: item.recommended.clone(),
            })
            .collect()
    } else {
        validate_answers(&question, &input.answers)?
    };
    let at_ms = i64::try_from(now_ms()).map_err(storage)?;
    let answers_json =
        serde_json::to_string(&answers).map_err(|error| TaskError::Storage(error.to_string()))?;
    let changed = transaction
        .execute(
            "UPDATE task_questions
             SET state = 'answered', answers_json = ?2, answered_at_ms = ?3
             WHERE id = ?1 AND state = 'open'",
            params![input.id, answers_json, at_ms],
        )
        .map_err(storage)?;
    if changed != 1 {
        return Err(TaskError::Conflict("question is no longer open".into()));
    }
    if let Some(task_id) = question.task_id.as_deref() {
        let changed = transaction
            .execute(
                "UPDATE tasks
                 SET state = 'ready', answered_at_ms = ?2, updated_at_ms = ?2,
                     waiting_detail = NULL
                 WHERE id = ?1 AND state = 'waiting_answer' AND session_id = ?3
                   AND session_card_id = ?4",
                params![task_id, at_ms, question.session_id, question.card_id],
            )
            .map_err(storage)?;
        if changed != 1 {
            return Err(TaskError::Conflict(
                "the waiting task no longer matches this question".into(),
            ));
        }
        let group_id = crate::dependencies::task_group(transaction, task_id)?;
        crate::dependencies::recalculate_group(transaction, &group_id)?;
    }
    Ok(TaskEvent::QuestionChanged {
        question: crate::queries::load_question(transaction, &input.id)?,
    })
}

pub(crate) fn close(transaction: &Transaction<'_>, id: &str) -> Result<TaskEvent, TaskError> {
    let question = crate::queries::load_question(transaction, id)?;
    if question.state != QuestionState::Open {
        return Err(TaskError::Conflict("question is not open".into()));
    }
    skip_question(transaction, id)?;
    Ok(TaskEvent::QuestionChanged {
        question: crate::queries::load_question(transaction, id)?,
    })
}

pub(crate) fn close_open_for_task(
    transaction: &Transaction<'_>,
    task_id: &str,
) -> Result<(), TaskError> {
    transaction
        .execute(
            "UPDATE task_questions SET state = 'skipped', answers_json = NULL,
                    answered_at_ms = NULL
             WHERE task_id = ?1 AND state = 'open'",
            [task_id],
        )
        .map_err(storage)?;
    Ok(())
}

fn skip_question(transaction: &Transaction<'_>, id: &str) -> Result<(), TaskError> {
    let changed = transaction
        .execute(
            "UPDATE task_questions SET state = 'skipped', answers_json = NULL,
                    answered_at_ms = NULL
             WHERE id = ?1 AND state = 'open'",
            [id],
        )
        .map_err(storage)?;
    if changed == 1 {
        Ok(())
    } else {
        Err(TaskError::Conflict("question is not open".into()))
    }
}

fn validate_items(input: &OpenQuestion) -> Result<(), TaskError> {
    if input.items.is_empty() {
        return Err(TaskError::Invalid(
            "a question must contain at least one item".into(),
        ));
    }
    let mut numbers = HashSet::new();
    for item in &input.items {
        if item.number == 0 || !numbers.insert(item.number) {
            return Err(TaskError::Invalid(
                "question item numbers must be positive and unique".into(),
            ));
        }
        if item.question.is_empty() || item.recommended.is_empty() {
            return Err(TaskError::Invalid(
                "question and recommendation cannot be empty".into(),
            ));
        }
        let mut options = HashSet::new();
        if item
            .options
            .iter()
            .any(|option| option.is_empty() || !options.insert(option))
        {
            return Err(TaskError::Invalid(
                "question options must be nonempty and unique".into(),
            ));
        }
        if !item.options.is_empty() && !item.options.contains(&item.recommended) {
            return Err(TaskError::Invalid(
                "recommendation must be one of the question options".into(),
            ));
        }
    }
    Ok(())
}

fn validate_answers(
    question: &TaskQuestion,
    provided: &[QuestionAnswer],
) -> Result<Vec<QuestionAnswer>, TaskError> {
    let expected: HashMap<_, _> = question
        .items
        .iter()
        .map(|item| (item.number, item))
        .collect();
    let mut by_number = HashMap::new();
    for answer in provided {
        let item = expected.get(&answer.number).ok_or_else(|| {
            TaskError::Invalid(format!("question item {} does not exist", answer.number))
        })?;
        if answer.text.is_empty() {
            return Err(TaskError::Invalid("answer cannot be empty".into()));
        }
        if !item.options.is_empty() && !item.options.contains(&answer.text) {
            return Err(TaskError::Invalid(format!(
                "answer is not an option for item {}",
                answer.number
            )));
        }
        if by_number.insert(answer.number, answer.clone()).is_some() {
            return Err(TaskError::Invalid(format!(
                "duplicate answer for item {}",
                answer.number
            )));
        }
    }
    if by_number.len() != expected.len() {
        return Err(TaskError::Invalid(
            "answers must include every question item".into(),
        ));
    }
    Ok(question
        .items
        .iter()
        .map(|item| {
            by_number
                .remove(&item.number)
                .expect("answer checked above")
        })
        .collect())
}
