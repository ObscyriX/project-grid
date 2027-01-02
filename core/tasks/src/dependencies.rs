use crate::{now_ms, storage, TaskError, TaskState};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use std::collections::{HashMap, HashSet};

pub(crate) fn set_dependencies(
    transaction: &Transaction<'_>,
    task_id: &str,
    dependencies: &[String],
) -> Result<(), TaskError> {
    validate_lists(dependencies, "dependency")?;
    let group_id = task_group(transaction, task_id)?;
    for dependency in dependencies {
        let dependency_group = find_task_group(transaction, dependency)?;
        if dependency_group.as_deref() != Some(group_id.as_str()) {
            return Err(TaskError::Invalid(format!(
                "dependency {dependency} must belong to group {group_id}"
            )));
        }
        if dependency == task_id {
            return Err(TaskError::Invalid("a task cannot depend on itself".into()));
        }
    }
    transaction
        .execute(
            "DELETE FROM task_dependencies WHERE task_id = ?1",
            [task_id],
        )
        .map_err(storage)?;
    for dependency in dependencies {
        transaction
            .execute(
                "INSERT INTO task_dependencies(task_id, depends_on) VALUES (?1, ?2)",
                params![task_id, dependency],
            )
            .map_err(storage)?;
    }
    validate_dependencies(transaction, &group_id)
}

pub(crate) fn add_dependency(
    transaction: &Transaction<'_>,
    task_id: &str,
    depends_on: &str,
) -> Result<(), TaskError> {
    let group_id = task_group(transaction, task_id)?;
    let dependency_group = find_task_group(transaction, depends_on)?;
    if dependency_group.as_deref() != Some(group_id.as_str()) {
        return Err(TaskError::Invalid(format!(
            "dependency {depends_on} must belong to group {group_id}"
        )));
    }
    if task_id == depends_on {
        return Err(TaskError::Invalid("a task cannot depend on itself".into()));
    }
    let exists: bool = transaction
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM task_dependencies WHERE task_id = ?1 AND depends_on = ?2)",
            params![task_id, depends_on],
            |row| row.get(0),
        )
        .map_err(storage)?;
    if exists {
        return Err(TaskError::Conflict("dependency already exists".into()));
    }
    transaction
        .execute(
            "INSERT INTO task_dependencies(task_id, depends_on) VALUES (?1, ?2)",
            params![task_id, depends_on],
        )
        .map_err(storage)?;
    validate_dependencies(transaction, &group_id)
}

pub(crate) fn remove_dependency(
    transaction: &Transaction<'_>,
    task_id: &str,
    depends_on: &str,
) -> Result<(), TaskError> {
    task_group(transaction, task_id)?;
    find_task_group(transaction, depends_on)?;
    let removed = transaction
        .execute(
            "DELETE FROM task_dependencies WHERE task_id = ?1 AND depends_on = ?2",
            params![task_id, depends_on],
        )
        .map_err(storage)?;
    if removed == 0 {
        return Err(TaskError::Conflict("dependency does not exist".into()));
    }
    Ok(())
}

pub(crate) fn set_related(
    transaction: &Transaction<'_>,
    task_id: &str,
    related: &[String],
) -> Result<(), TaskError> {
    validate_lists(related, "related task")?;
    let group_id = task_group(transaction, task_id)?;
    for related_id in related {
        if related_id == task_id {
            return Err(TaskError::Invalid(
                "a task cannot list itself as related".into(),
            ));
        }
        let related_group = find_task_group(transaction, related_id)?;
        if related_group.as_deref() != Some(group_id.as_str()) {
            return Err(TaskError::Invalid(format!(
                "related task {related_id} must belong to group {group_id}"
            )));
        }
    }
    transaction
        .execute("DELETE FROM task_related WHERE task_id = ?1", [task_id])
        .map_err(storage)?;
    for related_id in related {
        transaction
            .execute(
                "INSERT INTO task_related(task_id, related_task) VALUES (?1, ?2)",
                params![task_id, related_id],
            )
            .map_err(storage)?;
    }
    Ok(())
}

pub(crate) fn validate_dependencies(
    transaction: &Transaction<'_>,
    group_id: &str,
) -> Result<(), TaskError> {
    let mut statement = transaction
        .prepare(
            "SELECT t.id, t.group_id, d.depends_on, x.group_id
             FROM tasks t
             LEFT JOIN task_dependencies d ON d.task_id = t.id
             LEFT JOIN tasks x ON x.id = d.depends_on
             WHERE t.group_id = ?1
             ORDER BY t.id, d.depends_on",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map([group_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(storage)?;
    let mut graph: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows {
        let (task, owner_group, dependency, dependency_group) = row.map_err(storage)?;
        graph.entry(task.clone()).or_default();
        if let Some(dependency) = dependency {
            if dependency_group.as_deref() != Some(owner_group.as_str()) {
                return Err(TaskError::Invalid(
                    "dependency tasks must belong to the same group".into(),
                ));
            }
            graph.entry(task).or_default().push(dependency);
        }
    }
    drop(statement);
    if graph_has_cycle(&graph) {
        return Err(TaskError::Invalid(
            "dependency change would create a cycle".into(),
        ));
    }
    Ok(())
}

pub(crate) fn recalculate_group(
    transaction: &Transaction<'_>,
    group_id: &str,
) -> Result<Vec<String>, TaskError> {
    let states = crate::queries::task_state_map(transaction, group_id)?;
    let mut statement = transaction
        .prepare(
            "SELECT d.task_id, d.depends_on
             FROM task_dependencies d
             JOIN tasks t ON t.id = d.task_id
             WHERE t.group_id = ?1",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map([group_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(storage)?;
    let mut dependencies: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows {
        let (task, dependency) = row.map_err(storage)?;
        dependencies.entry(task).or_default().push(dependency);
    }
    drop(statement);
    let mut changed = Vec::new();
    let at_ms = i64::try_from(now_ms()).map_err(storage)?;
    for (id, state) in &states {
        if state != &TaskState::Ready && state != &TaskState::Blocked {
            continue;
        }
        let satisfied = dependencies.get(id).is_none_or(|items| {
            items.iter().all(|dependency| {
                matches!(
                    states.get(dependency),
                    Some(TaskState::Done) | Some(TaskState::Skipped)
                )
            })
        });
        let next = if satisfied {
            TaskState::Ready
        } else {
            TaskState::Blocked
        };
        if state != &next {
            transaction
                .execute(
                    "UPDATE tasks SET state = ?1, updated_at_ms = ?2 WHERE id = ?3",
                    params![next.as_str(), at_ms, id],
                )
                .map_err(storage)?;
            changed.push(id.clone());
        }
    }
    changed.sort();
    Ok(changed)
}

pub(crate) fn task_group(connection: &Connection, task_id: &str) -> Result<String, TaskError> {
    find_task_group(connection, task_id)?
        .ok_or_else(|| TaskError::NotFound(format!("task {task_id} not found")))
}

fn find_task_group(connection: &Connection, task_id: &str) -> Result<Option<String>, TaskError> {
    connection
        .query_row(
            "SELECT group_id FROM tasks WHERE id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage)
}

fn validate_lists(values: &[String], label: &str) -> Result<(), TaskError> {
    let mut unique = HashSet::new();
    for value in values {
        if value.is_empty() {
            return Err(TaskError::Invalid(format!("{label} cannot be empty")));
        }
        if !unique.insert(value) {
            return Err(TaskError::Conflict(format!("duplicate {label}")));
        }
    }
    Ok(())
}

fn graph_has_cycle(graph: &HashMap<String, Vec<String>>) -> bool {
    fn visit(
        node: &str,
        graph: &HashMap<String, Vec<String>>,
        visiting: &mut HashSet<String>,
        visited: &mut HashSet<String>,
    ) -> bool {
        if !visiting.insert(node.to_string()) {
            return true;
        }
        if visited.contains(node) {
            visiting.remove(node);
            return false;
        }
        if graph.get(node).is_some_and(|edges| {
            edges
                .iter()
                .any(|edge| visit(edge, graph, visiting, visited))
        }) {
            return true;
        }
        visiting.remove(node);
        visited.insert(node.to_string());
        false
    }

    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    graph
        .keys()
        .any(|node| !visited.contains(node) && visit(node, graph, &mut visiting, &mut visited))
}
