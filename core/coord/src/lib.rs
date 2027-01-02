//! How a lead card hands work to other cards: the blocks it writes in a reply,
//! and the messages the tool sends back. Pure text handling; no processes, no files.

use std::collections::BTreeMap;
use std::fmt;

pub const PROMPT_TEXT_MAX_CHARS: usize = 8_000;

pub const ASK_FIRST_DEFAULT_TEXT: &str = "## Ask before assuming
- Before you start, check that you know the goal, where to work and what finished looks like. If a missing answer would change the result, ask. Do not guess.
- First look for the answer in the task, your notes, shared memory and the project files. Ask only what you cannot find there.
- Ask before you change any files where you can. Ask again before anything that is hard to undo, or when the work turns out to be larger or different than described.
- Ask all your questions at once: numbered and short, each with the options you see and the one you recommend. Then end your reply and wait. Do not carry on with the part that depends on the answer.
- For a small choice that is easy to change later, choose, and say what you chose.";

pub const QUESTIONS_DEFAULT_TEXT: &str = "## Questions for the human
- A plain-text question does not pause a task. When you need an answer, end your reply with one valid `aic-question` block and then wait.
- Start every item with `question:`; `options:` is optional and separates choices with `|`; finish every item with `recommended:`.
- A working block is:

```aic-question
question: Which login flow should be built first?
options: Email | SSO
recommended: Email
```";

pub const MEMORY_DEFAULT_TEXT: &str =
    "- `{memory}`: It is shared by the project. Read it when the task may use facts or decisions shared by other cards.\n";
pub const NOTES_DEFAULT_TEXT: &str =
    "- `{notes}`: Read this before you start. Keep it short; rewrite its purpose, current state, decisions, reasons and next step as they change.\n\
- `{notes_detail}`: append dated details of work and findings. Read it only when the short notes are not enough.\n\
- `{plan}`: For work with several steps, rewrite the whole file as a checklist: `- [ ]` to do, `- [~]` doing, `- [x]` done.\n";
pub const SCRIPTS_DEFAULT_TEXT: &str =
    "- Scripts: Look in both `{shared_scripts}` (shared) and `{scripts}` (private) before writing a reusable command. Save it in `<folder>/<name>/` with a `SKILL.md` whose opening front matter is:\n\n\
---\n\
name:\n\
description:\n\
---\n\n\
Then explain how to run it.\n";
pub const USER_CHAT_DEFAULT_TEXT: &str =
    "You are the Project Assistant for '{project_name}' (id: '{project_id}') in the project's control plane.\n\n\
Card status, errors, plans and project memory come only from the supplied read-only snapshot. Main and worker cards are the execution plane. You cannot run shell or file tools. Never edit repository code.";
pub const TOOLS_DEFAULT_TEXT: &str =
    "- Tools: the exact saved list is `{tools}`. Do not promise other tools.\n";
pub const SAFETY_DEFAULT_TEXT: &str =
    "- Safety: when approvals are on, a rejected tool call aborts the run; eight identical calls in a row also abort it, so change the method instead of retrying the same call.\n";
pub const WORKER_LIMITS_DEFAULT_TEXT: &str =
    "- Worker limits: this card cannot hand work on or create cards; it reports in an ordinary reply. A human may message it directly.\n";
pub const HANDOFF_DEFAULT_TEXT: &str =
    "## Workers\n\
{workers}
Accepted `aic-assign` keys, in order: `to`, optional `session`, optional `device`, final `task`. `task` may continue on later lines until the closing fence. `to` matches a worker by ID or name, without regard to case. Put ```aic-assign at the start of a line (the first column):\n\n\
```aic-assign\n\
to: {first_worker}\n\
task: what to do: implement the requested change; where: work in the project; what output: make the patch; what to report: summarize the result and checks; the worker has not seen this conversation.\n\
```\n\n\
Create durable AI or command work with one `aic-task` block per task. Keep `details` final; a command task uses exactly one of `command` or `script`:\n\n\
```aic-task\n\
group: Login feature\n\
title: Design login\n\
kind: ai\n\
target: any\n\
details: Describe the UI, the failure states, and the questions still open. Keep this brief self-contained and tell the lead what to report.\n\
```\n\n\
Use one block per task. Several blocks in one reply start their tasks at the same time. Give parallel workers non-overlapping file sets, or separate worktrees, so they never edit the same file at the same time. For ordered work, give one task, wait for its report, then give the next task.\n\n\
Omit `session` for `fresh`; `session: fresh` is the default and clears the worker's chat session while keeping notes.md, notes-detail.md, plan.md, scripts and shared memory. Use `session: continue` only for a quick follow-up or fix to the task that worker has just finished; every brief must be self-contained.\n\n\
Reports arrive as ordinary messages with the worker's last reply and the count of sibling workers still running. A model error or crash produces a failed result with the worker and error text. Make at most {max_chain} assignments before a human message resets the count. After handing out work, end the reply and wait. The system prompt is never searched for blocks.\n";
pub const DEVICES_DEFAULT_TEXT: &str =
    "## Devices\nConfigured choices are `local`{devices}. On `aic-assign`, optional `device` selects the worker's saved running device; the tool stops the worker if needed and changes its device; unknown IDs are rejected.\n";
pub const NEW_CARDS_DEFAULT_TEXT: &str =
    "## New cards\nAdd a worker only for a new specialist or a reusable role. A new card belongs to the replying lead and starts on `local` unless `device` is given. Limits and unknown devices can reject it; report the tool's problem back to the human. Accepted `aic-new-card` keys, in order: `name`, optional `model`, optional comma-separated `tools`, optional `device`, final multiline `prompt`.\n\n\
```aic-new-card\n\
name: Specialist\n\
prompt: You are a specialist for the project. Complete the requested role and report the result.\n\
```\n";
pub const USER_CHAT_ACTIONS_DEFAULT_TEXT: &str =
    "The only action carried out by the server is a valid `aic-new-card` block:\n\n\
```aic-new-card\n\
name: Specialist\n\
prompt: You are a specialist for the project. Complete the requested role and report the result to the human.\n\
```\n\n\
Ask for missing details, explain the snapshot, and keep replies concise.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum PromptSectionKey {
    AskFirst,
    Questions,
    Memory,
    Notes,
    Scripts,
    UserChat,
    Tools,
    Safety,
    WorkerLimits,
    Handoff,
    Devices,
    NewCards,
    UserChatActions,
}

impl PromptSectionKey {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AskFirst => "ask_first",
            Self::Questions => "questions",
            Self::Memory => "memory",
            Self::Notes => "notes",
            Self::Scripts => "scripts",
            Self::UserChat => "user_chat",
            Self::Tools => "tools",
            Self::Safety => "safety",
            Self::WorkerLimits => "worker_limits",
            Self::Handoff => "handoff",
            Self::Devices => "devices",
            Self::NewCards => "new_cards",
            Self::UserChatActions => "user_chat_actions",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptSource {
    Default,
    Global,
    Project,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptSection {
    pub key: PromptSectionKey,
    pub title: &'static str,
    pub help: &'static str,
    pub editable: bool,
    pub placeholders: Vec<&'static str>,
    pub default_text: String,
    pub global_text: Option<String>,
    pub project_text: Option<String>,
    pub source: PromptSource,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptError {
    UnknownKey(String),
    Locked(PromptSectionKey),
    MissingPlaceholder {
        key: PromptSectionKey,
        placeholder: String,
    },
    TooLong {
        actual: usize,
        max: usize,
    },
}

impl fmt::Display for PromptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownKey(key) => write!(formatter, "unknown prompt section '{key}'"),
            Self::Locked(key) => write!(formatter, "prompt section '{}' is locked", key.as_str()),
            Self::MissingPlaceholder { key, placeholder } => write!(
                formatter,
                "prompt section '{}' is missing {{{placeholder}}}",
                key.as_str()
            ),
            Self::TooLong { actual, max } => {
                write!(
                    formatter,
                    "prompt text has {actual} characters; maximum is {max}"
                )
            }
        }
    }
}

impl std::error::Error for PromptError {}

pub struct CardPromptInput<'a> {
    pub own_prompt: &'a str,
    pub memory: Option<&'a str>,
    pub notes: &'a str,
    pub notes_detail: &'a str,
    pub plan: &'a str,
    pub shared_scripts: &'a str,
    pub scripts: &'a str,
    pub tools: Option<&'a [String]>,
    pub is_worker: bool,
    pub is_runner: bool,
    pub workers: &'a [WorkerInfo],
    pub can_add_cards: bool,
    pub devices: &'a [String],
    pub max_chain: u32,
}

pub struct UserChatPromptInput<'a> {
    pub project_name: &'a str,
    pub project_id: &'a str,
}

struct PromptDefinition {
    key: PromptSectionKey,
    title: &'static str,
    help: &'static str,
    editable: bool,
    placeholders: &'static [&'static str],
    text: &'static str,
}

const PROMPT_DEFINITIONS: &[PromptDefinition] = &[
    PromptDefinition {
        key: PromptSectionKey::AskFirst,
        title: "Ask before assuming",
        help: "Questions the agent should ask before uncertain work.",
        editable: true,
        placeholders: &[],
        text: ASK_FIRST_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::Questions,
        title: "Questions for the human",
        help: "Locked question-block format for AI cards.",
        editable: false,
        placeholders: &[],
        text: QUESTIONS_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::Memory,
        title: "Shared memory",
        help: "How the agent uses the project's shared memory.",
        editable: true,
        placeholders: &["memory"],
        text: MEMORY_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::Notes,
        title: "Card notes",
        help: "How the agent keeps its short notes, detail log and plan.",
        editable: true,
        placeholders: &["notes", "notes_detail", "plan"],
        text: NOTES_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::Scripts,
        title: "Scripts",
        help: "How the agent finds and writes reusable scripts.",
        editable: true,
        placeholders: &["shared_scripts", "scripts"],
        text: SCRIPTS_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::UserChat,
        title: "User Chat",
        help: "The Project Assistant's identity and read-only project limits.",
        editable: true,
        placeholders: &["project_name", "project_id"],
        text: USER_CHAT_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::Tools,
        title: "Tools",
        help: "The saved tool list or the engine's defaults.",
        editable: false,
        placeholders: &["tools"],
        text: TOOLS_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::Safety,
        title: "Safety",
        help: "Locked approval and loop-guard guarantees.",
        editable: false,
        placeholders: &[],
        text: SAFETY_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::WorkerLimits,
        title: "Worker limits",
        help: "Locked limits for worker cards.",
        editable: false,
        placeholders: &[],
        text: WORKER_LIMITS_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::Handoff,
        title: "Worker handoff",
        help: "Locked rules for assigning work to worker cards.",
        editable: false,
        placeholders: &["workers", "first_worker", "max_chain"],
        text: HANDOFF_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::Devices,
        title: "Devices",
        help: "Locked configured-device choices.",
        editable: false,
        placeholders: &["devices"],
        text: DEVICES_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::NewCards,
        title: "New cards",
        help: "Locked rules for creating specialist cards.",
        editable: false,
        placeholders: &[],
        text: NEW_CARDS_DEFAULT_TEXT,
    },
    PromptDefinition {
        key: PromptSectionKey::UserChatActions,
        title: "User Chat actions",
        help: "Locked actions available to User Chat.",
        editable: false,
        placeholders: &[],
        text: USER_CHAT_ACTIONS_DEFAULT_TEXT,
    },
];

fn definition(key: PromptSectionKey) -> &'static PromptDefinition {
    PROMPT_DEFINITIONS
        .iter()
        .find(|definition| definition.key == key)
        .expect("every prompt key has a definition")
}

fn definition_for_name(name: &str) -> Option<&'static PromptDefinition> {
    PROMPT_DEFINITIONS
        .iter()
        .find(|definition| definition.key.as_str() == name)
}

pub fn validate_prompt_text(key: PromptSectionKey, text: &str) -> Result<(), PromptError> {
    let definition = definition(key);
    if !definition.editable {
        return Err(PromptError::Locked(key));
    }
    let actual = text.chars().count();
    if actual > PROMPT_TEXT_MAX_CHARS {
        return Err(PromptError::TooLong {
            actual,
            max: PROMPT_TEXT_MAX_CHARS,
        });
    }
    if !text.is_empty() {
        for placeholder in definition.placeholders {
            if !text.contains(&format!("{{{placeholder}}}")) {
                return Err(PromptError::MissingPlaceholder {
                    key,
                    placeholder: (*placeholder).to_string(),
                });
            }
        }
    }
    Ok(())
}

pub fn prompt_sections(
    global: &BTreeMap<String, String>,
    project: Option<&BTreeMap<String, String>>,
) -> Result<Vec<PromptSection>, PromptError> {
    for overrides in std::iter::once(global).chain(project) {
        for (name, text) in overrides {
            let Some(definition) = definition_for_name(name) else {
                return Err(PromptError::UnknownKey(name.clone()));
            };
            validate_prompt_text(definition.key, text)?;
        }
    }

    Ok(PROMPT_DEFINITIONS
        .iter()
        .map(|definition| {
            let name = definition.key.as_str();
            let global_text = global.get(name).cloned();
            let project_text = project.and_then(|values| values.get(name).cloned());
            let (source, text) = if let Some(text) = &project_text {
                (PromptSource::Project, text.clone())
            } else if let Some(text) = &global_text {
                (PromptSource::Global, text.clone())
            } else {
                (PromptSource::Default, definition.text.to_string())
            };
            PromptSection {
                key: definition.key,
                title: definition.title,
                help: definition.help,
                editable: definition.editable,
                placeholders: definition.placeholders.to_vec(),
                default_text: definition.text.to_string(),
                global_text,
                project_text,
                source,
                text,
            }
        })
        .collect())
}

fn section_text(sections: &[PromptSection], key: PromptSectionKey) -> &str {
    sections
        .iter()
        .find(|section| section.key == key)
        .map(|section| section.text.as_str())
        .unwrap_or_default()
}

fn replace_prompt_value(text: &str, name: &str, value: &str) -> String {
    text.replace(&format!("{{{name}}}"), value)
}

fn append_block(output: &mut String, text: &str) {
    if text.is_empty() {
        return;
    }
    if !output.is_empty() {
        if !output.ends_with('\n') {
            output.push('\n');
        }
        if !output.ends_with("\n\n") {
            output.push('\n');
        }
    }
    output.push_str(text);
}

fn append_line_section(output: &mut String, text: &str) {
    if text.is_empty() {
        return;
    }
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    output.push_str(text);
}

pub fn assemble_card_prompt(sections: &[PromptSection], input: &CardPromptInput<'_>) -> String {
    if input.is_runner {
        return String::new();
    }
    let mut prompt = input.own_prompt.to_string();
    append_block(
        &mut prompt,
        section_text(sections, PromptSectionKey::AskFirst),
    );
    append_block(
        &mut prompt,
        section_text(sections, PromptSectionKey::Questions),
    );

    let mut common = String::new();
    if let Some(memory) = input.memory {
        append_line_section(
            &mut common,
            &replace_prompt_value(
                section_text(sections, PromptSectionKey::Memory),
                "memory",
                memory,
            ),
        );
    }
    let notes = replace_prompt_value(
        section_text(sections, PromptSectionKey::Notes),
        "notes",
        input.notes,
    );
    let notes = replace_prompt_value(&notes, "notes_detail", input.notes_detail);
    let notes = replace_prompt_value(&notes, "plan", input.plan);
    append_line_section(&mut common, &notes);
    let scripts = replace_prompt_value(
        section_text(sections, PromptSectionKey::Scripts),
        "shared_scripts",
        input.shared_scripts,
    );
    let scripts = replace_prompt_value(&scripts, "scripts", input.scripts);
    append_line_section(&mut common, &scripts);

    let tools = match input.tools {
        Some(tools) => replace_prompt_value(
            section_text(sections, PromptSectionKey::Tools),
            "tools",
            &tools.join(", "),
        ),
        None => "- Tools: the engine's default tools apply.\n".to_string(),
    };
    append_line_section(&mut common, &tools);
    append_line_section(
        &mut common,
        section_text(sections, PromptSectionKey::Safety),
    );
    if input.is_worker {
        append_line_section(
            &mut common,
            section_text(sections, PromptSectionKey::WorkerLimits),
        );
    }
    append_block(&mut prompt, &common);

    if let Some(first) = input.workers.first() {
        let mut workers = String::new();
        for worker in input.workers {
            workers.push_str(&format!("- `{}` (`{}`)", worker.id, worker.name));
            if !worker.about.trim().is_empty() {
                workers.push_str(&format!(": {}", worker.about));
            }
            workers.push('\n');
        }
        let handoff = replace_prompt_value(
            section_text(sections, PromptSectionKey::Handoff),
            "workers",
            &workers,
        );
        let handoff = replace_prompt_value(&handoff, "first_worker", &first.id);
        let handoff = replace_prompt_value(&handoff, "max_chain", &input.max_chain.to_string());
        append_block(&mut prompt, &handoff);
    }
    if !input.devices.is_empty() {
        let devices = input
            .devices
            .iter()
            .map(|device| format!(" and `{device}`"))
            .collect::<String>();
        let text = replace_prompt_value(
            section_text(sections, PromptSectionKey::Devices),
            "devices",
            &devices,
        );
        append_block(&mut prompt, &text);
    }
    if input.can_add_cards {
        append_block(
            &mut prompt,
            section_text(sections, PromptSectionKey::NewCards),
        );
    }
    prompt
}

pub fn assemble_user_chat_prompt(
    sections: &[PromptSection],
    input: &UserChatPromptInput<'_>,
) -> String {
    let mut prompt = replace_prompt_value(
        section_text(sections, PromptSectionKey::UserChat),
        "project_name",
        input.project_name,
    );
    prompt = replace_prompt_value(&prompt, "project_id", input.project_id);
    append_block(
        &mut prompt,
        section_text(sections, PromptSectionKey::AskFirst),
    );
    append_block(
        &mut prompt,
        section_text(sections, PromptSectionKey::UserChatActions),
    );
    prompt
}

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
    Question(QuestionBlock),
    Task(TaskBlock),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionItem {
    pub number: u32,
    pub question: String,
    pub options: Vec<String>,
    pub recommended: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionBlock {
    pub items: Vec<QuestionItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskBlock {
    pub group: String,
    pub title: String,
    pub kind: String,
    pub target: Option<String>,
    pub order: Option<i64>,
    pub depends_on: Vec<String>,
    pub related: Vec<String>,
    pub sequence: bool,
    pub command: Option<String>,
    pub script: Option<String>,
    pub cwd: Option<String>,
    pub timeout_seconds: Option<u64>,
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockError {
    /// "aic-assign" or "aic-new-card".
    pub block: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerInfo {
    pub id: String,
    pub name: String,
    pub about: String,
}

pub struct CardRulesInput<'a> {
    pub memory: Option<&'a str>,
    pub notes: &'a str,
    pub notes_detail: &'a str,
    pub plan: &'a str,
    pub shared_scripts: &'a str,
    pub scripts: &'a str,
    pub tools: Option<&'a [String]>,
    pub is_worker: bool,
}

/// Every supported fenced block in `text`, in order.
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

pub fn block_allowed_for_card(block: &Block, is_worker: bool) -> bool {
    !is_worker || matches!(block, Block::Question(_))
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
pub fn lead_rules(workers: &[WorkerInfo], can_add_cards: bool, max_chain: u32) -> String {
    lead_rules_with_devices(workers, can_add_cards, &[], max_chain)
}

/// Same as `lead_rules`, also listing configured devices when remote devices exist.
pub fn lead_rules_with_devices(
    workers: &[WorkerInfo],
    can_add_cards: bool,
    devices: &[String],
    max_chain: u32,
) -> String {
    if workers.is_empty() && !can_add_cards {
        return String::new();
    }

    let mut rules = String::new();
    if let Some(first) = workers.first() {
        rules.push_str("## Workers\n");
        for worker in workers {
            rules.push_str(&format!("- `{}` (`{}`)", worker.id, worker.name));
            if !worker.about.trim().is_empty() {
                rules.push_str(&format!(": {}", worker.about));
            }
            rules.push('\n');
        }
        rules.push_str(
            "\nAccepted `aic-assign` keys, in order: `to`, optional `session`, optional `device`, final `task`. \
             `task` may continue on later lines until the closing fence. `to` matches a worker by ID or name, \
             without regard to case. Put ```aic-assign at the start of a line (the first column):\n\n",
        );
        rules.push_str(&format!(
            "```aic-assign\nto: {}\ntask: what to do: implement the requested change; where: work in the project; \
             what output: make the patch; what to report: summarize the result and checks; \
             the worker has not seen this conversation.\n```\n\n",
            first.id
        ));
        rules.push_str(
            "Create durable AI or command work with one `aic-task` block per task. \
             Keep `details` final; a command task uses exactly one of `command` or `script`:\n\n\
             ```aic-task\ngroup: Login feature\ntitle: Design login\nkind: ai\ntarget: any\n\
             details: Describe the UI, the failure states, and the questions still open. \
             Keep this brief self-contained and tell the lead what to report.\n```\n\n",
        );
        rules.push_str(
            "Use one block per task. Several blocks in one reply start their tasks at the same time. \
             Give parallel workers non-overlapping file sets, or separate worktrees, so they never edit the same file at the same time. \
             For ordered work, give one task, wait for its report, then give the next task.\n\n",
        );
        rules.push_str(
            "Omit `session` for `fresh`; `session: fresh` is the default and clears the worker's chat session while \
             keeping notes.md, notes-detail.md, plan.md, scripts and shared memory. Use `session: continue` only for \
             a quick follow-up or fix to the task that worker has just finished; every brief must be self-contained.\n\n",
        );
        rules.push_str(&format!(
            "Reports arrive as ordinary messages with the worker's last reply and the count of sibling workers still running. \
             A model error or crash produces a failed result with the worker and error text. Make at most {max_chain} assignments \
             before a human message resets the count. After handing out work, end the reply and wait. \
             The system prompt is never searched for blocks.\n",
        ));
    }
    if workers.is_empty() {
        rules.push_str(
            "Create durable AI or command work with one `aic-task` block per task. \
             Keep `details` final; a command task uses exactly one of `command` or `script`:\n\n\
             ```aic-task\ngroup: Login feature\ntitle: Design login\nkind: ai\ntarget: any\n\
             details: Describe the UI, the failure states, and the questions still open. \
             Keep this brief self-contained and tell the lead what to report.\n```\n",
        );
    }

    if !devices.is_empty() {
        rules.push_str("\n## Devices\nConfigured choices are `local`");
        for device in devices {
            rules.push_str(&format!(" and `{device}`"));
        }
        rules.push_str(
            ". On `aic-assign`, optional `device` selects the worker's saved running device; \
             the tool stops the worker if needed and changes its device; unknown IDs are rejected.\n",
        );
    }

    if can_add_cards {
        rules.push_str(
            "\n## New cards\nAdd a worker only for a new specialist or a reusable role. A new card belongs to the replying lead \
             and starts on `local` unless `device` is given. Limits and unknown devices can reject it; report the tool's problem \
             back to the human. Accepted `aic-new-card` keys, in order: `name`, optional `model`, optional comma-separated `tools`, \
             optional `device`, final multiline `prompt`.\n\n\
             ```aic-new-card\nname: Specialist\nprompt: You are a specialist for the project. Complete the requested role and report the result.\n```\n",
        );
    }

    rules
}

/// The part of every card's system prompt about its notes, plan and scripts.
pub fn card_rules(input: CardRulesInput<'_>) -> String {
    let mut rules = String::new();
    if let Some(memory) = input.memory {
        rules.push_str(&format!(
            "- `{memory}`: It is shared by the project. Read it when the task may use facts or decisions shared by other cards.\n"
        ));
    }
    rules.push_str(&format!(
        "- `{}`: Read this before you start. Keep it short; rewrite its purpose, current state, decisions, reasons and next step as they change.\n\
         - `{}`: append dated details of work and findings. Read it only when the short notes are not enough.\n\
         - `{}`: For work with several steps, rewrite the whole file as a checklist: `- [ ]` to do, `- [~]` doing, `- [x]` done.\n",
        input.notes, input.notes_detail, input.plan
    ));
    rules.push_str(&format!(
        "- Scripts: Look in both `{}` (shared) and `{}` (private) before writing a reusable command. \
         Save it in `<folder>/<name>/` with a `SKILL.md` whose opening front matter is:\n\n\
         ---\nname:\ndescription:\n---\n\nThen explain how to run it.\n",
        input.shared_scripts, input.scripts
    ));
    match input.tools {
        Some(tools) => rules.push_str(&format!(
            "- Tools: the exact saved list is `{}`. Do not promise other tools.\n",
            tools.join(", ")
        )),
        None => rules.push_str("- Tools: the engine's default tools apply.\n"),
    }
    rules.push_str(
        "- Safety: when approvals are on, a rejected tool call aborts the run; \
         eight identical calls in a row also abort it, so change the method instead of retrying the same call.\n",
    );
    if input.is_worker {
        rules.push_str(
            "- Worker limits: this card cannot hand work on or create cards; it reports in an ordinary reply. \
             A human may message it directly.\n",
        );
    }
    rules
}

fn block_opening(line: &str) -> Option<&str> {
    let info = line.strip_prefix("```")?.trim();
    if info.eq_ignore_ascii_case("aic-assign") {
        Some("aic-assign")
    } else if info.eq_ignore_ascii_case("aic-new-card") {
        Some("aic-new-card")
    } else if info.eq_ignore_ascii_case("aic-question") {
        Some("aic-question")
    } else if info.eq_ignore_ascii_case("aic-task") {
        Some("aic-task")
    } else {
        None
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
    match kind {
        "aic-question" => return parse_question_block(lines),
        "aic-task" => return parse_task_block(lines),
        "aic-assign" | "aic-new-card" => {}
        _ => unreachable!(),
    }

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

fn parse_question_block(lines: &[&str]) -> Result<Block, BlockError> {
    struct PendingQuestion {
        question: String,
        options: Vec<String>,
        recommended: Option<String>,
    }
    fn finish(
        pending: Option<PendingQuestion>,
        items: &mut Vec<QuestionItem>,
    ) -> Result<(), BlockError> {
        let Some(pending) = pending else {
            return Ok(());
        };
        let Some(recommended) = pending.recommended else {
            return Err(block_error(
                "aic-question",
                format!("question {} is missing key 'recommended'", items.len() + 1),
            ));
        };
        if pending.question.trim().is_empty() {
            return Err(block_error("aic-question", "key 'question' is empty"));
        }
        if recommended.trim().is_empty() {
            return Err(block_error("aic-question", "key 'recommended' is empty"));
        }
        if !pending.options.is_empty() && !pending.options.contains(&recommended) {
            return Err(block_error(
                "aic-question",
                format!("recommended option '{recommended}' is not in options"),
            ));
        }
        items.push(QuestionItem {
            number: items.len() as u32 + 1,
            question: pending.question,
            options: pending.options,
            recommended,
        });
        Ok(())
    }
    let mut items = Vec::new();
    let mut pending = None::<PendingQuestion>;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let Some((key, value)) = key_and_value(line) else {
            return Err(block_error(
                "aic-question",
                format!("unknown line '{}'", line.trim()),
            ));
        };
        let value = value.trim();
        if key.eq_ignore_ascii_case("question") {
            finish(pending.take(), &mut items)?;
            if value.is_empty() {
                return Err(block_error("aic-question", "key 'question' is empty"));
            }
            pending = Some(PendingQuestion {
                question: value.to_string(),
                options: Vec::new(),
                recommended: None,
            });
        } else if key.eq_ignore_ascii_case("options") {
            let Some(current) = pending.as_mut() else {
                return Err(block_error("aic-question", "missing key 'question'"));
            };
            if !current.options.is_empty() {
                return Err(block_error("aic-question", "duplicate key 'options'"));
            }
            let options: Vec<String> = value
                .split('|')
                .map(str::trim)
                .map(str::to_string)
                .collect();
            if options.iter().any(String::is_empty) {
                return Err(block_error(
                    "aic-question",
                    "key 'options' has an empty option",
                ));
            }
            for (index, option) in options.iter().enumerate() {
                if options[..index].contains(option) {
                    return Err(block_error(
                        "aic-question",
                        format!("duplicate option '{option}'"),
                    ));
                }
            }
            current.options = options;
        } else if key.eq_ignore_ascii_case("recommended") {
            let Some(current) = pending.as_mut() else {
                return Err(block_error("aic-question", "missing key 'question'"));
            };
            if current.recommended.is_some() {
                return Err(block_error("aic-question", "duplicate key 'recommended'"));
            }
            if value.is_empty() {
                return Err(block_error("aic-question", "key 'recommended' is empty"));
            }
            current.recommended = Some(value.to_string());
        } else {
            return Err(block_error("aic-question", format!("unknown key '{key}'")));
        }
    }
    finish(pending, &mut items)?;
    if items.is_empty() {
        return Err(block_error("aic-question", "missing key 'question'"));
    }
    Ok(Block::Question(QuestionBlock { items }))
}

fn parse_task_block(lines: &[&str]) -> Result<Block, BlockError> {
    let Some(details_index) = lines.iter().position(|line| {
        key_and_value(line)
            .map(|(key, _)| key.eq_ignore_ascii_case("details"))
            .unwrap_or(false)
    }) else {
        return Err(block_error("aic-task", "missing key 'details'"));
    };
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    for line in &lines[..details_index] {
        if line.trim().is_empty() {
            continue;
        }
        let Some((key, value)) = key_and_value(line) else {
            return Err(block_error(
                "aic-task",
                format!("unknown line '{}'", line.trim()),
            ));
        };
        let normalized = key.to_ascii_lowercase();
        let allowed = [
            "group",
            "title",
            "kind",
            "target",
            "order",
            "depends-on",
            "related",
            "sequence",
            "command",
            "script",
            "cwd",
            "timeout",
        ];
        if !allowed.contains(&normalized.as_str()) {
            return Err(block_error("aic-task", format!("unknown key '{key}'")));
        }
        let value = value.trim();
        if value.is_empty() {
            return Err(block_error("aic-task", format!("key '{key}' is empty")));
        }
        if values
            .insert(normalized.clone(), value.to_string())
            .is_some()
        {
            return Err(block_error(
                "aic-task",
                format!("duplicate key '{normalized}'"),
            ));
        }
    }
    let (_, initial_details) = key_and_value(lines[details_index]).expect("details key was found");
    let mut detail_lines = vec![initial_details.trim()];
    detail_lines.extend(lines[details_index + 1..].iter().copied());
    let details = detail_lines.join("\n").trim().to_string();
    if details.is_empty() {
        return Err(block_error("aic-task", "key 'details' is empty"));
    }
    let required = |key: &str| {
        values
            .get(key)
            .cloned()
            .ok_or_else(|| block_error("aic-task", format!("missing key '{key}'")))
    };
    let group = required("group")?;
    let title = required("title")?;
    let kind = values
        .get("kind")
        .cloned()
        .unwrap_or_else(|| "ai".to_string());
    if !matches!(kind.as_str(), "ai" | "command") {
        return Err(block_error("aic-task", format!("invalid kind '{kind}'")));
    }
    let order = values
        .get("order")
        .map(|value| {
            value
                .parse::<i64>()
                .map_err(|_| block_error("aic-task", format!("invalid order '{value}'")))
        })
        .transpose()?;
    let timeout_seconds = values
        .get("timeout")
        .map(|value| {
            value
                .parse::<u64>()
                .map_err(|_| block_error("aic-task", format!("invalid timeout '{value}'")))
        })
        .transpose()?;
    let sequence = values
        .get("sequence")
        .map(|value| {
            value
                .parse::<bool>()
                .map_err(|_| block_error("aic-task", format!("invalid sequence value '{value}'")))
        })
        .transpose()?
        .unwrap_or(false);
    let parse_ids = |key: &str| -> Result<Vec<String>, BlockError> {
        let Some(value) = values.get(key) else {
            return Ok(Vec::new());
        };
        let ids: Vec<String> = value
            .split(',')
            .map(str::trim)
            .map(str::to_string)
            .collect();
        if ids.iter().any(String::is_empty) {
            return Err(block_error(
                "aic-task",
                format!("key '{key}' has an empty item"),
            ));
        }
        Ok(ids)
    };
    let command = values.get("command").cloned();
    let script = values.get("script").cloned();
    if kind == "ai" && (command.is_some() || script.is_some()) {
        return Err(block_error(
            "aic-task",
            "command and script are valid only for command tasks",
        ));
    }
    if kind == "command" && command.is_some() == script.is_some() {
        return Err(block_error(
            "aic-task",
            "a command task requires exactly one of 'command' or 'script'",
        ));
    }
    if kind == "ai" && (values.contains_key("cwd") || values.contains_key("timeout")) {
        return Err(block_error(
            "aic-task",
            "cwd and timeout are valid only for command tasks",
        ));
    }
    Ok(Block::Task(TaskBlock {
        group,
        title,
        kind,
        target: values.get("target").cloned(),
        order,
        depends_on: parse_ids("depends-on")?,
        related: parse_ids("related")?,
        sequence,
        command,
        script,
        cwd: values.get("cwd").cloned(),
        timeout_seconds,
        details,
    }))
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
pub fn project_assistant_prompt(project_name: &str, project_id: &str) -> String {
    let sections = prompt_sections(&BTreeMap::new(), None)
        .expect("the built-in prompt catalog is always valid");
    assemble_user_chat_prompt(
        &sections,
        &UserChatPromptInput {
            project_name,
            project_id,
        },
    )
}
