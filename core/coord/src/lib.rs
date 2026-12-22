//! How a lead card hands work to other cards: the blocks it writes in a reply,
//! and the messages the tool sends back. Pure text handling; no processes, no files.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Give `task` to the card named `to`, in a `session` of `fresh` or `continue`.
    Assign {
        to: String,
        /// "fresh" (the default) or "continue".
        session: String,
        /// Optional device ID (`local` or a configured project device).
        device: Option<String>,
        task: String,
    },
    /// Create a new worker card.
    NewCard {
        name: String,
        model: Option<String>,
        tools: Option<Vec<String>>,
        /// Optional device ID (`local` or a configured project device).
        device: Option<String>,
        prompt: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockError {
    /// "aic-assign" or "aic-new-card".
    pub block: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerInfo {
    pub name: String,
    pub about: String,
}

/// Every `aic-assign` and `aic-new-card` block in `text`, in order.
pub fn parse_blocks(text: &str) -> Vec<Result<Block, BlockError>> {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut index = 0;

    while index < lines.len() {
        if let Some(kind) = block_opening(lines[index]) {
            let body_start = index + 1;
            index = body_start;
            while index < lines.len() && !closing_fence(lines[index]) {
                index += 1;
            }

            if index == lines.len() {
                blocks.push(Err(block_error(
                    kind,
                    format!("{kind} block was never closed"),
                )));
                break;
            }

            blocks.push(parse_block(kind, &lines[body_start..index]));
            index += 1;
            continue;
        }

        if is_fence(lines[index]) && !closing_fence(lines[index]) {
            index += 1;
            while index < lines.len() && !closing_fence(lines[index]) {
                index += 1;
            }
            if index < lines.len() {
                index += 1;
            }
        } else {
            index += 1;
        }
    }

    blocks
}

/// The message a lead receives when a worker finishes.
pub fn report_message(worker: &str, report: &str, still_running: usize) -> String {
    let report = if report.trim().is_empty() {
        "(no reply text)"
    } else {
        report
    };
    let running = match still_running {
        0 => "No workers still running".to_string(),
        1 => "1 worker still running".to_string(),
        count => format!("{count} workers still running"),
    };

    break_fences(&format!("Report from {worker}:\n\n{report}\n\n{running}."))
}

/// The message a lead receives when one of its blocks could not be carried out.
pub fn problem_message(problem: &str) -> String {
    break_fences(&format!("Could not carry out a block:\n\n{problem}"))
}

/// The part of a lead's system prompt that explains how to hand out work.
pub fn lead_rules(workers: &[WorkerInfo], can_add_cards: bool) -> String {
    lead_rules_with_devices(workers, can_add_cards, &[])
}

/// Same as `lead_rules`, also listing configured devices when remote devices exist.
pub fn lead_rules_with_devices(
    workers: &[WorkerInfo],
    can_add_cards: bool,
    devices: &[String],
) -> String {
    if workers.is_empty() && !can_add_cards {
        return String::new();
    }

    let mut rules = String::new();
    if !devices.is_empty() {
        rules.push_str("## Devices\n- local\n");
        for device in devices {
            rules.push_str(&format!("- {device}\n"));
        }
        rules.push_str(
            "You may add an optional `device: <id>` line to `aic-assign` or `aic-new-card` to choose where a worker runs.\n\n",
        );
    }
    if let Some(first) = workers.first() {
        rules.push_str("## Workers\n");
        for worker in workers {
            rules.push_str(&format!("- {}", worker.name));
            if !worker.about.trim().is_empty() {
                rules.push_str(&format!(": {}", worker.about));
            }
            rules.push('\n');
        }
        rules.push_str(
            "\nGive one task in one block. Put the three backticks at the start of a line:\n\n",
        );
        rules.push_str(&format!(
            "```aic-assign\nto: {}\ntask: Say what to do, where to do it, and what to report back; the worker has not seen this conversation.\n```\n",
            first.name
        ));
        rules.push_str(
            "Use one block per task. Several blocks in one reply start their workers at the same time.\n\
             When steps must happen in order, give one task, wait for its report, then give the next.\n\
             Each block may have a `session:` line. `session: fresh` is the default: it clears the worker's chat while keeping its notes, plan and scripts on disk, so every brief must be self-contained.\n\
             Use `session: continue` only for a quick follow-up or fix on the task that worker just finished.\n\
             Each worker's report arrives as a message. After handing out work, end the reply and wait.\n\
             Use workers only when the task needs them.\n",
        );
    }

    if can_add_cards {
        rules.push_str(
            "\nAdd a worker only when the work needs a new specialist or reusable role:\n\n\
             ```aic-new-card\nname: worker name\nmodel: optional model\ntools: optional, comma-separated tools\nprompt: the complete prompt\n```\n",
        );
    }

    rules
}

/// The part of every card's system prompt about its notes, plan and scripts.
pub fn card_rules(notes: &str, notes_detail: &str, plan: &str, scripts_dir: &str) -> String {
    format!(
        "- `{notes}`: Read this before you start a task. Keep it short: what the card is for, \
         where things stand, decisions and why, and what comes next. Rewrite it as things change.\n\
         - `{notes_detail}`: Add what you did and found to the end of it, with dates. \
         Read it only when the short notes are not enough.\n\
         - `{plan}`: Before work with more than one step, write the steps as a checklist: \
         `- [ ]` to do, `- [~]` doing, and `- [x]` done. Rewrite the whole file each time a \
         step changes; the human watches it.\n\
         - `{scripts_dir}`: Save a command or script you will need again as \
         `{scripts_dir}/<name>/`, containing the script and a `SKILL.md` that starts with this \
         header, then explains how to run it:\n\n    ---\n    name: script-name\n    description: what it does\n    ---\n\
         Look in this folder before writing something from scratch.\n"
    )
}

fn block_opening(line: &str) -> Option<&str> {
    let info = line.strip_prefix("```")?.trim();
    match info {
        "aic-assign" => Some("aic-assign"),
        "aic-new-card" => Some("aic-new-card"),
        _ => None,
    }
}

fn is_fence(line: &str) -> bool {
    line.starts_with("```")
}

fn closing_fence(line: &str) -> bool {
    line.strip_prefix("```")
        .map(|rest| rest.trim().is_empty())
        .unwrap_or(false)
}

fn parse_block(kind: &str, lines: &[&str]) -> Result<Block, BlockError> {
    let final_key = if kind == "aic-assign" {
        "task"
    } else {
        "prompt"
    };
    let final_index = lines.iter().position(|line| {
        key_and_value(line)
            .map(|(key, _)| key.eq_ignore_ascii_case(final_key))
            .unwrap_or(false)
    });

    let Some(final_index) = final_index else {
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            let Some((key, value)) = key_and_value(line) else {
                return Err(block_error(kind, format!("unknown line '{}'", line.trim())));
            };
            if !allowed_key(kind, key) {
                return Err(block_error(kind, format!("unknown key '{key}'")));
            }
            if value.trim().is_empty() {
                return Err(block_error(kind, format!("key '{key}' is empty")));
            }
        }
        return Err(block_error(kind, format!("missing key '{final_key}'")));
    };

    let mut to = None;
    let mut name = None;
    let mut model = None;
    let mut tools = None;
    let mut session = None;
    let mut device = None;

    for line in &lines[..final_index] {
        if line.trim().is_empty() {
            continue;
        }
        let Some((key, value)) = key_and_value(line) else {
            return Err(block_error(kind, format!("unknown line '{}'", line.trim())));
        };
        if !allowed_key(kind, key) {
            return Err(block_error(kind, format!("unknown key '{key}'")));
        }

        let value = value.trim();
        if value.is_empty() {
            return Err(block_error(kind, format!("key '{key}' is empty")));
        }

        if key.eq_ignore_ascii_case("to") {
            to = Some(value.to_string());
        } else if key.eq_ignore_ascii_case("name") {
            name = Some(value.to_string());
        } else if key.eq_ignore_ascii_case("model") {
            model = Some(value.to_string());
        } else if key.eq_ignore_ascii_case("tools") {
            let parsed: Vec<String> = value
                .split(',')
                .map(str::trim)
                .map(str::to_string)
                .collect();
            if parsed.iter().any(String::is_empty) {
                return Err(block_error(kind, "key 'tools' has an empty item"));
            }
            tools = Some(parsed);
        } else if key.eq_ignore_ascii_case("session") {
            session = Some(value.to_string());
        } else if key.eq_ignore_ascii_case("device") {
            device = Some(value.to_string());
        }
    }

    let (_, initial_value) = key_and_value(lines[final_index]).expect("final key was found");
    let mut final_lines = vec![initial_value.trim()];
    final_lines.extend(lines[final_index + 1..].iter().copied());
    let final_value = final_lines.join("\n").trim().to_string();
    if final_value.is_empty() {
        return Err(block_error(kind, format!("key '{final_key}' is empty")));
    }

    match kind {
        "aic-assign" => {
            let Some(to) = to else {
                return Err(block_error(kind, "missing key 'to'"));
            };
            let session = match session {
                None => "fresh".to_string(),
                Some(value) if value == "fresh" || value == "continue" => value,
                Some(value) => {
                    return Err(block_error(
                        kind,
                        format!("invalid session value '{value}'"),
                    ))
                }
            };
            Ok(Block::Assign {
                to,
                session,
                device,
                task: final_value,
            })
        }
        "aic-new-card" => {
            let Some(name) = name else {
                return Err(block_error(kind, "missing key 'name'"));
            };
            Ok(Block::NewCard {
                name,
                model,
                tools,
                device,
                prompt: final_value,
            })
        }
        _ => unreachable!(),
    }
}

fn key_and_value(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once(':')?;
    Some((key.trim(), value))
}

fn allowed_key(kind: &str, key: &str) -> bool {
    match kind {
        "aic-assign" => {
            key.eq_ignore_ascii_case("to")
                || key.eq_ignore_ascii_case("task")
                || key.eq_ignore_ascii_case("session")
                || key.eq_ignore_ascii_case("device")
        }
        "aic-new-card" => {
            key.eq_ignore_ascii_case("name")
                || key.eq_ignore_ascii_case("model")
                || key.eq_ignore_ascii_case("tools")
                || key.eq_ignore_ascii_case("device")
                || key.eq_ignore_ascii_case("prompt")
        }
        _ => false,
    }
}

fn block_error(kind: &str, message: impl Into<String>) -> BlockError {
    BlockError {
        block: kind.to_string(),
        message: message.into(),
    }
}

fn break_fences(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if line.starts_with("```") {
            safe.push(' ');
        }
        safe.push_str(line);
    }
    safe
}

/// Validates card DAG dependencies (`depends_on` edges). Rejects self-loops,
/// references to unknown cards, and cycles.
pub fn validate_dependencies(nodes: &[(String, Vec<String>)]) -> Result<(), String> {
    use std::collections::{HashMap, HashSet};
    let graph: HashMap<&str, &[String]> = nodes
        .iter()
        .map(|(id, deps)| (id.as_str(), deps.as_slice()))
        .collect();

    for (id, deps) in nodes {
        for dep in deps {
            if dep == id {
                return Err(format!("card '{id}' cannot depend on itself"));
            }
            if !graph.contains_key(dep.as_str()) {
                return Err(format!("card '{id}' depends on unknown card '{dep}'"));
            }
        }
    }

    fn visit<'a>(
        node: &'a str,
        graph: &HashMap<&'a str, &'a [String]>,
        visiting: &mut HashSet<&'a str>,
        visited: &mut HashSet<&'a str>,
    ) -> Result<(), String> {
        if visited.contains(node) {
            return Ok(());
        }
        if !visiting.insert(node) {
            return Err(format!("dependency cycle involving card '{node}'"));
        }
        if let Some(deps) = graph.get(node) {
            for dep in *deps {
                visit(dep.as_str(), graph, visiting, visited)?;
            }
        }
        visiting.remove(node);
        visited.insert(node);
        Ok(())
    }

    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    for (id, _) in nodes {
        visit(id.as_str(), &graph, &mut visiting, &mut visited)?;
    }
    Ok(())
}

/// System prompt for the project-scoped right-side assistant chat.
/// Defines its control-plane purpose, available tools, and hard boundary
/// against editing repository code directly behind `Main`.
pub fn project_assistant_prompt(project_name: &str, project_id: &str) -> String {
    format!(
        "You are the Project Assistant for the aic project '{project_name}' (id: '{project_id}').\n\
         \n\
         Purpose:\n\
         - Help the human manage, inspect, and debug this project's agent cards from the right-side control plane.\n\
         - You are scoped strictly to this project and are separate from Main and all worker cards on the canvas.\n\
         \n\
         Available tools / actions:\n\
         - `status`: inspect live state, actions, and errors across all cards.\n\
         - `errors` / `debug`: list failed cards and last model/tool errors.\n\
         - `plans`: read the current plan files for every card.\n\
         - `memory`: read shared project memory (`memory.md`).\n\
         - `create card <name>`: add a new card to this project.\n\
         - `stop <card>`: abort a running card without killing its agent.\n\
         - `reset <card>`: start a fresh session for a card while keeping its notes, plan, and scripts.\n\
         - `aic media {project_id} [--set DIR]`: view or set the project's Media Viewer folder and list image, audio, video, PDF, HTML, and text files.\n\
         - `aic media {project_id} add <name> <file>`: publish a media, HTML, or text file into the project's Media Viewer folder.\n\
         - `aic media {project_id} rm <path>`: remove a file from the project's Media Viewer folder.\n\
         - `aic wait {project_id}`: wait until no card in this project is running.\n\
         - Devices: cards run on `local` or any configured project device; leads may pass an optional `device: <id>` line in `aic-assign` or `aic-new-card`.\n\
         - Global resets: the board toolbar provides **Reset status** (clears stopped/failed/aborted display state without clearing chats) and **Reset chats** (starts fresh sessions on every card, keeping notes/plans/scripts on disk).\n\
         \n\
         Rules:\n\
         - Never edit repository code files directly behind Main's back; delegate coding work to cards.\n\
         - Keep replies concise and cite card IDs exactly.\n\
         - Do not print or store access tokens."
    )
}
