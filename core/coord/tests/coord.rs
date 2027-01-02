use std::collections::BTreeMap;

use aic_coord::{
    assemble_card_prompt, assemble_user_chat_prompt, block_allowed_for_card, lead_rules,
    lead_rules_with_devices, parse_blocks, problem_message, prompt_sections, report_message,
    validate_prompt_text, Block, CardPromptInput, PromptError, PromptSectionKey, PromptSource,
    QuestionBlock, QuestionItem, TaskBlock, UserChatPromptInput, WorkerInfo,
    ASK_FIRST_DEFAULT_TEXT, DEVICES_DEFAULT_TEXT, HANDOFF_DEFAULT_TEXT, MEMORY_DEFAULT_TEXT,
    NEW_CARDS_DEFAULT_TEXT, NOTES_DEFAULT_TEXT, PROMPT_TEXT_MAX_CHARS, QUESTIONS_DEFAULT_TEXT,
    SAFETY_DEFAULT_TEXT, SCRIPTS_DEFAULT_TEXT, TOOLS_DEFAULT_TEXT, USER_CHAT_ACTIONS_DEFAULT_TEXT,
    USER_CHAT_DEFAULT_TEXT, WORKER_LIMITS_DEFAULT_TEXT,
};

/*
Expected public contract for prompts:

pub const PROMPT_TEXT_MAX_CHARS: usize = 8_000;
pub const ASK_FIRST_DEFAULT_TEXT: &str;
pub const QUESTIONS_DEFAULT_TEXT: &str;
pub const MEMORY_DEFAULT_TEXT: &str;
pub const NOTES_DEFAULT_TEXT: &str;
pub const SCRIPTS_DEFAULT_TEXT: &str;
pub const USER_CHAT_DEFAULT_TEXT: &str;
pub const TOOLS_DEFAULT_TEXT: &str;
pub const SAFETY_DEFAULT_TEXT: &str;
pub const WORKER_LIMITS_DEFAULT_TEXT: &str;
pub const HANDOFF_DEFAULT_TEXT: &str;
pub const DEVICES_DEFAULT_TEXT: &str;
pub const NEW_CARDS_DEFAULT_TEXT: &str;
pub const USER_CHAT_ACTIONS_DEFAULT_TEXT: &str;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum PromptSectionKey {
    AskFirst, Questions, Memory, Notes, Scripts, UserChat, Tools, Safety,
    WorkerLimits, Handoff, Devices, NewCards, UserChatActions,
}
impl PromptSectionKey { pub const fn as_str(self) -> &'static str; }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptSource { Default, Global, Project }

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
    MissingPlaceholder { key: PromptSectionKey, placeholder: String },
    TooLong { actual: usize, max: usize },
}

pub fn prompt_sections(
    global: &BTreeMap<String, String>,
    project: Option<&BTreeMap<String, String>>,
) -> Result<Vec<PromptSection>, PromptError>;
pub fn validate_prompt_text(
    key: PromptSectionKey,
    text: &str,
) -> Result<(), PromptError>;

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
pub fn assemble_card_prompt(
    sections: &[PromptSection],
    input: &CardPromptInput<'_>,
) -> String;
pub fn assemble_user_chat_prompt(
    sections: &[PromptSection],
    input: &UserChatPromptInput<'_>,
) -> String;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionItem {
    pub number: u32,
    pub question: String,
    pub options: Vec<String>,
    pub recommended: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionBlock { pub items: Vec<QuestionItem> }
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
pub enum Block {
    Assign { /* existing fields */ },
    NewCard { /* existing fields */ },
    Question(QuestionBlock),
    Task(TaskBlock),
}
pub fn block_allowed_for_card(block: &Block, is_worker: bool) -> bool;

pub struct WorkerInfo {
    pub id: String,
    pub name: String,
    pub about: String,
}
pub fn lead_rules(
    workers: &[WorkerInfo],
    can_add_cards: bool,
    max_chain: u32,
) -> String;
pub fn lead_rules_with_devices(
    workers: &[WorkerInfo],
    can_add_cards: bool,
    devices: &[String],
    max_chain: u32,
) -> String;

Required locked phrases include: "non-overlapping", "cannot hand work on",
"at most <passed max_chain> assignments", "when approvals are on",
"eight identical calls in a row", "engine's default tools apply", and
"human may message it directly".
*/

fn has_standalone_pi(text: &str) -> bool {
    text.split(|character: char| !character.is_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("pi"))
}

fn empty_overrides() -> BTreeMap<String, String> {
    BTreeMap::new()
}

fn default_sections() -> Vec<aic_coord::PromptSection> {
    prompt_sections(&empty_overrides(), None).expect("built-in prompt sections")
}

fn in_text_order(text: &str, needles: &[&str]) -> bool {
    let mut rest = text;
    needles.iter().all(|needle| {
        let Some(index) = rest.find(needle) else {
            return false;
        };
        rest = &rest[index + needle.len()..];
        true
    })
}

fn assign(to: &str, task: &str) -> Block {
    Block::Assign {
        to: to.into(),
        session: "fresh".into(),
        device: None,
        task: task.into(),
    }
}

fn ok(text: &str) -> Vec<Block> {
    parse_blocks(text)
        .into_iter()
        .map(|b| b.expect("a valid block"))
        .collect()
}

fn errors(text: &str) -> Vec<(String, String)> {
    parse_blocks(text)
        .into_iter()
        .map(|b| b.expect_err("an invalid block"))
        .map(|e| (e.block, e.message))
        .collect()
}

#[test]
fn text_without_blocks_gives_nothing() {
    assert!(parse_blocks("").is_empty());
    assert!(parse_blocks("Just a reply.\n```rust\nfn main() {}\n```\n").is_empty());
    assert!(parse_blocks("I could use aic-assign here but did not.").is_empty());
}

#[test]
fn one_assignment() {
    let text = "I'll hand this out.\n\n```aic-assign\nto: worker-a\ntask: Write the parser\n```\n\nThen wait.";
    assert_eq!(ok(text), [assign("worker-a", "Write the parser")]);
}

#[test]
fn several_assignments_keep_their_order() {
    let text =
        "```aic-assign\nto: a\ntask: one\n```\ntext between\n```aic-assign\nto: b\ntask: two\n```";
    assert_eq!(ok(text), [assign("a", "one"), assign("b", "two")]);
}

#[test]
fn the_task_runs_to_the_end_of_the_block() {
    let text = "```aic-assign\nto: Worker A\ntask: First line\n  indented: yes\n\nto: not a key\nlast line\n```";
    assert_eq!(
        ok(text),
        [assign(
            "Worker A",
            "First line\n  indented: yes\n\nto: not a key\nlast line"
        )]
    );

    let starts_below = "```aic-assign\nto: a\ntask:\nline one\nline two\n```";
    assert_eq!(ok(starts_below), [assign("a", "line one\nline two")]);
}

#[test]
fn windows_line_endings_and_spacing_are_accepted() {
    let text = "```aic-assign  \r\nTO:   a  \r\nTask:  do it  \r\n```\r\n";
    assert_eq!(ok(text), [assign("a", "do it")]);
}

#[test]
fn an_omitted_session_defaults_to_fresh() {
    let text = "```aic-assign\nto: a\ntask: do it\n```";
    assert_eq!(ok(text), [assign("a", "do it")]);
}

#[test]
fn session_fresh_parses() {
    let text = "```aic-assign\r\nto: a\r\nsession: fresh\r\ntask: do it\r\n```\r\n";
    assert_eq!(ok(text), [assign("a", "do it")]);
}

#[test]
fn session_continue_parses() {
    let text = "```aic-assign\nTO: a\nSession:   continue  \ntask: fix the last one\n```";
    assert_eq!(
        ok(text),
        [Block::Assign {
            to: "a".into(),
            session: "continue".into(),
            device: None,
            task: "fix the last one".into(),
        }]
    );
}

#[test]
fn an_invalid_session_value_is_an_error_naming_the_value() {
    let found = errors("```aic-assign\nto: a\nsession: restart\ntask: do it\n```");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "aic-assign");
    assert!(
        found[0].1.contains("session") && found[0].1.contains("restart"),
        "the error should name the bad value, got {:?}",
        found[0].1
    );
}

#[test]
fn a_new_card_block() {
    let text = "```aic-new-card\nname: Tester\nmodel: gw/small\ntools: read, bash ,grep\nprompt: You test things.\nBe brief.\n```";
    assert_eq!(
        ok(text),
        [Block::NewCard {
            name: "Tester".into(),
            model: Some("gw/small".into()),
            tools: Some(vec!["read".into(), "bash".into(), "grep".into()]),
            device: None,
            prompt: "You test things.\nBe brief.".into(),
        }]
    );

    let minimal = "```aic-new-card\nname: Helper\nprompt: Help.\n```";
    assert_eq!(
        ok(minimal),
        [Block::NewCard {
            name: "Helper".into(),
            model: None,
            tools: None,
            device: None,
            prompt: "Help.".into()
        }]
    );

    let with_device = "```aic-new-card\nname: Remote\ndevice: obs-box\nprompt: Run remotely.\n```";
    assert_eq!(
        ok(with_device),
        [Block::NewCard {
            name: "Remote".into(),
            model: None,
            tools: None,
            device: Some("obs-box".into()),
            prompt: "Run remotely.".into(),
        }]
    );

    let assign_device = "```aic-assign\nto: worker-a\ndevice: obs-box\ntask: Check linux.\n```";
    assert_eq!(
        ok(assign_device),
        [Block::Assign {
            to: "worker-a".into(),
            session: "fresh".into(),
            device: Some("obs-box".into()),
            task: "Check linux.".into(),
        }]
    );
}

#[test]
fn aic_question_parses_one_or_more_items_and_options() {
    let text = "```aic-question\nquestion: Which login?\noptions: Email | SSO\nrecommended: Email\nquestion: What if unavailable?\nrecommended: Show retry.\n```";
    assert_eq!(
        ok(text),
        [Block::Question(QuestionBlock {
            items: vec![
                QuestionItem {
                    number: 1,
                    question: "Which login?".into(),
                    options: vec!["Email".into(), "SSO".into()],
                    recommended: "Email".into(),
                },
                QuestionItem {
                    number: 2,
                    question: "What if unavailable?".into(),
                    options: Vec::new(),
                    recommended: "Show retry.".into(),
                },
            ],
        })]
    );
}

#[test]
fn aic_question_rejects_missing_question_or_recommendation() {
    for (text, word) in [
        (
            "```aic-question\noptions: A | B\nrecommended: A\n```",
            "question",
        ),
        (
            "```aic-question\nquestion: Which?\noptions: A | B\n```",
            "recommended",
        ),
        (
            "```aic-question\nquestion: Which?\nrecommended: A\nquestion: Another?\n```",
            "recommended",
        ),
    ] {
        let found = errors(text);
        assert_eq!(found.len(), 1);
        assert!(found[0].1.contains(word), "{text:?}: {:?}", found[0].1);
    }
}

#[test]
fn aic_question_rejects_empty_duplicate_or_invalid_recommended_option() {
    for (text, word) in [
        (
            "```aic-question\nquestion: Which?\noptions: A | | B\nrecommended: A\n```",
            "empty",
        ),
        (
            "```aic-question\nquestion: Which?\noptions: A | B | A\nrecommended: A\n```",
            "duplicate",
        ),
        (
            "```aic-question\nquestion: Which?\noptions: A | B\nrecommended: C\n```",
            "recommend",
        ),
    ] {
        let found = errors(text);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].1.to_ascii_lowercase().contains(word),
            "{text:?}: {:?}",
            found[0].1
        );
    }
}

#[test]
fn aic_question_accepts_case_crlf_trailing_text_and_requires_closed_fence() {
    let text =
        "```AIC-QUESTION\r\nQUESTION: Pick one\r\nOPTIONS: One | Two\r\nRECOMMENDED: One\r\n```\r\n \r\n";
    let blocks = ok(text);
    assert!(matches!(
        blocks.as_slice(),
        [Block::Question(QuestionBlock { items })]
            if items[0].question == "Pick one"
                && items[0].recommended == "One"
    ));

    let trailing = "```aic-question\nquestion: Pick one\nrecommended: One\n```\nMore text";
    assert!(matches!(
        ok(trailing).as_slice(),
        [Block::Question(QuestionBlock { items })] if items[0].question == "Pick one"
    ));
    assert!(
        errors("```aic-question\nquestion: Pick one\nrecommended: One")[0]
            .1
            .contains("closed")
    );
}

#[test]
fn two_question_blocks_are_returned_in_reply_order_for_the_server_to_join() {
    let text = "```aic-question\nquestion: First?\nrecommended: One\n```\nwords\n```aic-question\nquestion: Second?\nrecommended: Two\n```";
    assert_eq!(
        ok(text),
        [
            Block::Question(QuestionBlock {
                items: vec![QuestionItem {
                    number: 1,
                    question: "First?".into(),
                    options: Vec::new(),
                    recommended: "One".into(),
                }],
            }),
            Block::Question(QuestionBlock {
                items: vec![QuestionItem {
                    number: 1,
                    question: "Second?".into(),
                    options: Vec::new(),
                    recommended: "Two".into(),
                }],
            }),
        ]
    );
}

#[test]
fn plain_text_question_is_not_a_block() {
    assert!(parse_blocks("Should I use SSO?").is_empty());
    assert!(parse_blocks("I need an answer: which path should I choose?").is_empty());
}

#[test]
fn aic_task_parses_ai_command_sequence_dependencies_and_related() {
    let ai = "```aic-task\ngroup: Login feature\ntitle: Design login\nkind: ai\ntarget: any\norder: 10\ndepends-on: t_00, t_01\nrelated: t_05\nsequence: true\ndetails: Describe the UI.\nKeep it self-contained.\n```";
    assert_eq!(
        ok(ai),
        [Block::Task(TaskBlock {
            group: "Login feature".into(),
            title: "Design login".into(),
            kind: "ai".into(),
            target: Some("any".into()),
            order: Some(10),
            depends_on: vec!["t_00".into(), "t_01".into()],
            related: vec!["t_05".into()],
            sequence: true,
            command: None,
            script: None,
            cwd: None,
            timeout_seconds: None,
            details: "Describe the UI.\nKeep it self-contained.".into(),
        })]
    );

    let command = "```aic-task\ngroup: Login checks\ntitle: Run checks\nkind: command\ntarget: runner\ncommand: npm test\ncwd: packages/login\ntimeout: 300\ndetails: Report the output tail.\n```";
    let blocks = ok(command);
    assert!(matches!(
        blocks.as_slice(),
        [Block::Task(task)] if task.kind == "command"
            && task.command.as_deref() == Some("npm test")
            && task.cwd.as_deref() == Some("packages/login")
            && task.timeout_seconds == Some(300)
    ));
}

#[test]
fn aic_task_rejects_unknown_keys_missing_group_title_or_details_and_bad_kind() {
    for (text, word) in [
        (
            "```aic-task\ntitle: x\ncolour: red\ndetails: y\n```",
            "colour",
        ),
        ("```aic-task\ntitle: x\ndetails: y\n```", "group"),
        ("```aic-task\ngroup: g\ndetails: y\n```", "title"),
        (
            "```aic-task\ngroup: g\ntitle: x\n```",
            "details",
        ),
        (
            "```aic-task\ngroup: g\ntitle: x\nkind: shell\ndetails: y\n```",
            "kind",
        ),
        (
            "```aic-task\ngroup: g\ntitle: x\nkind: command\ndetails: y\n```",
            "command",
        ),
        (
            "```aic-task\ngroup: g\ntitle: x\nkind: command\ncommand: npm test\nscript: checks\ndetails: y\n```",
            "command",
        ),
    ] {
        let found = errors(text);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].1.to_ascii_lowercase().contains(word),
            "{text:?}: {:?}",
            found[0].1
        );
    }
}

#[test]
fn aic_task_takes_final_multiline_details() {
    let text = "```aic-task\ngroup: g\ntitle: x\ndetails: first line\nsecond: remains detail\n\nlast line\n```";
    let blocks = ok(text);
    assert!(matches!(
        blocks.as_slice(),
        [Block::Task(task)] if task.details == "first line\nsecond: remains detail\n\nlast line"
    ));
}

#[test]
fn broken_blocks_are_reported_not_dropped() {
    let cases = [
        ("```aic-assign\ntask: no target\n```", "aic-assign", "to"),
        ("```aic-assign\nto: a\n```", "aic-assign", "task"),
        ("```aic-assign\nto: a\ntask:   \n```", "aic-assign", "task"),
        ("```aic-assign\nto:\ntask: x\n```", "aic-assign", "to"),
        (
            "```aic-assign\nto: a\ncolour: red\ntask: x\n```",
            "aic-assign",
            "colour",
        ),
        (
            "```aic-assign\nto: a\ntask: never closed",
            "aic-assign",
            "closed",
        ),
        ("```aic-new-card\nprompt: x\n```", "aic-new-card", "name"),
        ("```aic-new-card\nname: x\n```", "aic-new-card", "prompt"),
    ];
    for (text, block, word) in cases {
        let found = errors(text);
        assert_eq!(found.len(), 1, "{text:?}");
        assert_eq!(found[0].0, block, "{text:?}");
        assert!(
            found[0].1.to_lowercase().contains(word),
            "{text:?}: message {:?} should mention {word:?}",
            found[0].1
        );
    }
}

#[test]
fn a_good_block_after_a_broken_one_still_counts() {
    let text = "```aic-assign\nto: a\n```\n```aic-assign\nto: b\ntask: fine\n```";
    let found = parse_blocks(text);
    assert_eq!(found.len(), 2);
    assert!(found[0].is_err());
    assert_eq!(found[1], Ok(assign("b", "fine")));
}

#[test]
fn a_report_names_the_worker_and_how_many_are_still_running() {
    let two = report_message("worker-a", "All done.\nTests pass.", 2);
    assert!(two.contains("worker-a"));
    assert!(two.contains("All done.\nTests pass."));
    assert!(two.contains("2 workers still running"));

    assert!(report_message("w", "x", 1).contains("1 worker still running"));
    assert!(report_message("w", "x", 0).contains("No workers still running"));
    assert!(report_message("w", "   ", 0).contains("(no reply text)"));
}

#[test]
fn messages_sent_to_a_lead_never_contain_a_working_block() {
    let sneaky = "Here you go:\n```aic-assign\nto: a\ntask: loop for ever\n```\n```aic-new-card\nname: x\nprompt: y\n```";
    let report = report_message("worker-a", sneaky, 0);
    assert!(parse_blocks(&report).is_empty());
    assert!(report.contains("loop for ever"), "the text itself is kept");

    let problem = problem_message(sneaky);
    assert!(parse_blocks(&problem).is_empty());
    assert!(problem_message("No card is called 'bob'.").contains("No card is called 'bob'."));
}

#[test]
fn lead_rules_teach_a_block_the_parser_accepts() {
    let workers = [
        WorkerInfo {
            id: "worker-a".into(),
            name: "Worker A".into(),
            about: "writes Rust".into(),
        },
        WorkerInfo {
            id: "worker-b".into(),
            name: "tester".into(),
            about: String::new(),
        },
    ];
    let rules = lead_rules(&workers, false, 7);
    for needle in [
        "worker-a",
        "Worker A",
        "writes Rust",
        "worker-b",
        "tester",
        "start of a line",
        "at the same time",
        "Use one block per task",
        "non-overlapping",
        "one task, wait for its report, then give the next",
        "ID or name",
        "without regard to case",
    ] {
        assert!(rules.contains(needle), "rules should mention {needle:?}");
    }
    assert!(!rules.contains("aic-new-card"));

    for needle in [
        "session: fresh",
        "session: continue",
        "default",
        "Omit `session` for `fresh`",
        "self-contained",
        "notes.md",
        "notes-detail.md",
        "plan.md",
        "scripts",
        "shared memory",
        "chat session",
        "keeping",
        "quick follow-up",
        "ordinary messages",
        "workers still running",
        "model error",
        "crash",
        "failed result",
        "at most 7 assignments",
        "human message resets",
        "end the reply and wait",
        "system prompt is never searched",
    ] {
        assert!(rules.contains(needle), "rules should mention {needle:?}");
    }
    assert!(
        !rules.contains("20"),
        "a cap of 7 must not leak the runtime's default cap"
    );
    assert!(
        !has_standalone_pi(&rules),
        "the lead rules never name the engine product"
    );

    let example = parse_blocks(&rules);
    assert_eq!(example.len(), 2, "assign and task examples");
    let assignment = example
        .iter()
        .find(|block| matches!(block, Ok(Block::Assign { .. })))
        .expect("assign example");
    match assignment {
        Ok(Block::Assign { to, task, .. }) => {
            assert!(
                workers.iter().any(|worker| {
                    worker.id.eq_ignore_ascii_case(to) || worker.name.eq_ignore_ascii_case(to)
                }),
                "the example names a real worker: {to:?}"
            );
            let task = task.to_ascii_lowercase();
            for phrase in [
                "what to do",
                "where",
                "what output",
                "what to report",
                "has not seen this conversation",
            ] {
                assert!(task.contains(phrase), "the brief should say {phrase:?}");
            }
        }
        other => panic!("the example should be a valid assign block, got {other:?}"),
    }
    assert!(example
        .iter()
        .any(|block| matches!(block, Ok(Block::Task(_)))));
}

#[test]
fn lead_rules_teach_adding_a_card_only_when_allowed() {
    let workers = [WorkerInfo {
        id: "worker-a".into(),
        name: "Worker A".into(),
        about: String::new(),
    }];
    let with_cards = lead_rules(&workers, true, 9);
    let blocks: Vec<Block> = parse_blocks(&with_cards)
        .into_iter()
        .map(|b| b.expect("valid example"))
        .collect();
    assert_eq!(blocks.len(), 3);
    assert!(matches!(blocks[0], Block::Assign { .. }));
    assert!(matches!(blocks[1], Block::Task(_)));
    assert!(
        matches!(&blocks[2], Block::NewCard { name, prompt, .. } if !name.is_empty() && !prompt.is_empty())
    );
    assert!(
        in_text_order(
            &with_cards,
            &[
                "`name`",
                "optional `model`",
                "optional comma-separated `tools`",
                "optional `device`",
                "final multiline `prompt`",
            ]
        ),
        "new-card keys are taught in parser order"
    );
    for phrase in [
        "new specialist",
        "reusable role",
        "replying lead",
        "starts on `local`",
        "Limits",
        "unknown devices",
        "report the tool's problem back to the human",
    ] {
        assert!(
            with_cards.contains(phrase),
            "new-card rules should mention {phrase:?}"
        );
    }
    assert!(with_cards.contains("at most 9 assignments"));

    assert!(
        lead_rules(&[], false, 9).is_empty(),
        "a card with no workers that may not add cards gets no lead rules"
    );
    let only_cards = lead_rules(&[], true, 9);
    assert!(only_cards.contains("aic-new-card") && !only_cards.contains("aic-assign"));
    assert!(matches!(
        parse_blocks(&only_cards).as_slice(),
        [Ok(Block::Task(_)), Ok(Block::NewCard { .. })]
    ));
}

const ASK_FIRST_TEXT: &str = "\
## Ask before assuming
- Before you start, check that you know the goal, where to work and what finished looks like. If a missing answer would change the result, ask. Do not guess.
- First look for the answer in the task, your notes, shared memory and the project files. Ask only what you cannot find there.
- Ask before you change any files where you can. Ask again before anything that is hard to undo, or when the work turns out to be larger or different than described.
- Ask all your questions at once: numbered and short, each with the options you see and the one you recommend. Then end your reply and wait. Do not carry on with the part that depends on the answer.
- For a small choice that is easy to change later, choose, and say what you chose.";

const QUESTIONS_TEXT: &str = r#"## Questions for the human
- A plain-text question does not pause a task. When you need an answer, end your reply with one valid `aic-question` block and then wait.
- Start every item with `question:`; `options:` is optional and separates choices with `|`; finish every item with `recommended:`.
- A working block is:

```aic-question
question: Which login flow should be built first?
options: Email | SSO
recommended: Email
```"#;

const TODAY_CARD_PROMPT: &str = r#"You are the planner.

## Ask before assuming
- Before you start, check that you know the goal, where to work and what finished looks like. If a missing answer would change the result, ask. Do not guess.
- First look for the answer in the task, your notes, shared memory and the project files. Ask only what you cannot find there.
- Ask before you change any files where you can. Ask again before anything that is hard to undo, or when the work turns out to be larger or different than described.
- Ask all your questions at once: numbered and short, each with the options you see and the one you recommend. Then end your reply and wait. Do not carry on with the part that depends on the answer.
- For a small choice that is easy to change later, choose, and say what you chose.

## Questions for the human
- A plain-text question does not pause a task. When you need an answer, end your reply with one valid `aic-question` block and then wait.
- Start every item with `question:`; `options:` is optional and separates choices with `|`; finish every item with `recommended:`.
- A working block is:

```aic-question
question: Which login flow should be built first?
options: Email | SSO
recommended: Email
```

- `/project/memory.md`: It is shared by the project. Read it when the task may use facts or decisions shared by other cards.
- `/project/cards/main/notes.md`: Read this before you start. Keep it short; rewrite its purpose, current state, decisions, reasons and next step as they change.
- `/project/cards/main/notes-detail.md`: append dated details of work and findings. Read it only when the short notes are not enough.
- `/project/cards/main/plan.md`: For work with several steps, rewrite the whole file as a checklist: `- [ ]` to do, `- [~]` doing, `- [x]` done.
- Scripts: Look in both `/project/scripts` (shared) and `/project/cards/main/scripts` (private) before writing a reusable command. Save it in `<folder>/<name>/` with a `SKILL.md` whose opening front matter is:

---
name:
description:
---

Then explain how to run it.
- Tools: the exact saved list is `read, bash`. Do not promise other tools.
- Safety: when approvals are on, a rejected tool call aborts the run; eight identical calls in a row also abort it, so change the method instead of retrying the same call.
- Worker limits: this card cannot hand work on or create cards; it reports in an ordinary reply. A human may message it directly.
"#;

const TODAY_USER_CHAT_PROMPT: &str = r#"You are the Project Assistant for 'Demo Project' (id: 'demo') in the project's control plane.

Card status, errors, plans and project memory come only from the supplied read-only snapshot. Main and worker cards are the execution plane. You cannot run shell or file tools. Never edit repository code.

## Ask before assuming
- Before you start, check that you know the goal, where to work and what finished looks like. If a missing answer would change the result, ask. Do not guess.
- First look for the answer in the task, your notes, shared memory and the project files. Ask only what you cannot find there.
- Ask before you change any files where you can. Ask again before anything that is hard to undo, or when the work turns out to be larger or different than described.
- Ask all your questions at once: numbered and short, each with the options you see and the one you recommend. Then end your reply and wait. Do not carry on with the part that depends on the answer.
- For a small choice that is easy to change later, choose, and say what you chose.

The only action carried out by the server is a valid `aic-new-card` block:

```aic-new-card
name: Specialist
prompt: You are a specialist for the project. Complete the requested role and report the result to the human.
```

Ask for missing details, explain the snapshot, and keep replies concise."#;

#[test]
fn unedited_card_prompt_keeps_todays_words_except_for_ask_first() {
    assert_eq!(QUESTIONS_DEFAULT_TEXT, QUESTIONS_TEXT);
    assert_eq!(ASK_FIRST_DEFAULT_TEXT, ASK_FIRST_TEXT);
    let tools = vec!["read".to_string(), "bash".to_string()];
    let prompt = assemble_card_prompt(
        &default_sections(),
        &CardPromptInput {
            own_prompt: "You are the planner.",
            memory: Some("/project/memory.md"),
            notes: "/project/cards/main/notes.md",
            notes_detail: "/project/cards/main/notes-detail.md",
            plan: "/project/cards/main/plan.md",
            shared_scripts: "/project/scripts",
            scripts: "/project/cards/main/scripts",
            tools: Some(&tools),
            is_worker: true,
            is_runner: false,
            workers: &[],
            can_add_cards: false,
            devices: &[],
            max_chain: 20,
        },
    );
    assert_eq!(prompt, TODAY_CARD_PROMPT);
}

#[test]
fn remote_memory_is_omitted_and_the_locked_tool_and_worker_rules_remain() {
    let prompt = assemble_card_prompt(
        &default_sections(),
        &CardPromptInput {
            own_prompt: "",
            memory: None,
            notes: "/project/cards/main/notes.md",
            notes_detail: "/project/cards/main/notes-detail.md",
            plan: "/project/cards/main/plan.md",
            shared_scripts: "/project/scripts",
            scripts: "/project/cards/main/scripts",
            tools: None,
            is_worker: false,
            is_runner: false,
            workers: &[],
            can_add_cards: false,
            devices: &[],
            max_chain: 20,
        },
    );
    assert!(!prompt.contains("memory.md"));
    assert!(prompt.contains("engine's default tools apply"));
    assert!(!prompt.contains("cannot hand work on"));
    assert!(prompt.contains("eight identical calls in a row"));
    assert!(
        prompt.contains("a plain-text question does not pause a task")
            || prompt.contains("A plain-text question does not pause a task")
    );
    assert!(!has_standalone_pi(&prompt));
}

#[test]
fn prompt_resolution_is_project_then_global_then_default_and_blank_disables() {
    let global = BTreeMap::from([("ask_first".into(), "global question".into())]);
    let project = BTreeMap::from([("ask_first".into(), "".into())]);
    let sections = prompt_sections(&global, Some(&project)).unwrap();
    let ask = sections
        .iter()
        .find(|section| section.key == PromptSectionKey::AskFirst)
        .unwrap();
    assert_eq!(ask.global_text.as_deref(), Some("global question"));
    assert_eq!(ask.project_text.as_deref(), Some(""));
    assert_eq!(ask.source, PromptSource::Project);
    assert_eq!(ask.text, "");

    let sections = prompt_sections(&global, Some(&empty_overrides())).unwrap();
    let ask = sections
        .iter()
        .find(|section| section.key == PromptSectionKey::AskFirst)
        .unwrap();
    assert_eq!(ask.source, PromptSource::Global);
    assert_eq!(ask.text, "global question");

    let sections = prompt_sections(&empty_overrides(), None).unwrap();
    let ask = sections
        .iter()
        .find(|section| section.key == PromptSectionKey::AskFirst)
        .unwrap();
    assert_eq!(ask.source, PromptSource::Default);
    assert_eq!(ask.text, ASK_FIRST_TEXT);
    let questions = sections
        .iter()
        .find(|section| section.key == PromptSectionKey::Questions)
        .unwrap();
    assert!(!questions.editable);
    assert!(questions.global_text.is_none());
    assert!(questions.project_text.is_none());
    assert_eq!(questions.source, PromptSource::Default);
}

#[test]
fn prompt_catalog_names_editable_and_locked_sections() {
    let sections = default_sections();
    let keys: Vec<_> = sections
        .iter()
        .map(|section| section.key.as_str())
        .collect();
    assert_eq!(
        keys,
        [
            "ask_first",
            "questions",
            "memory",
            "notes",
            "scripts",
            "user_chat",
            "tools",
            "safety",
            "worker_limits",
            "handoff",
            "devices",
            "new_cards",
            "user_chat_actions",
        ]
    );
    for key in ["ask_first", "memory", "notes", "scripts", "user_chat"] {
        assert!(
            sections
                .iter()
                .find(|section| section.key.as_str() == key)
                .unwrap()
                .editable
        );
    }
    assert!(
        !sections
            .iter()
            .find(|section| section.key == PromptSectionKey::Questions)
            .unwrap()
            .editable
    );
    assert!(sections
        .iter()
        .filter(|section| {
            !matches!(
                section.key,
                PromptSectionKey::AskFirst
                    | PromptSectionKey::Memory
                    | PromptSectionKey::Notes
                    | PromptSectionKey::Scripts
                    | PromptSectionKey::UserChat
            )
        })
        .all(|section| !section.editable));
    let defaults = [
        (PromptSectionKey::AskFirst, ASK_FIRST_DEFAULT_TEXT),
        (PromptSectionKey::Questions, QUESTIONS_DEFAULT_TEXT),
        (PromptSectionKey::Memory, MEMORY_DEFAULT_TEXT),
        (PromptSectionKey::Notes, NOTES_DEFAULT_TEXT),
        (PromptSectionKey::Scripts, SCRIPTS_DEFAULT_TEXT),
        (PromptSectionKey::UserChat, USER_CHAT_DEFAULT_TEXT),
        (PromptSectionKey::Tools, TOOLS_DEFAULT_TEXT),
        (PromptSectionKey::Safety, SAFETY_DEFAULT_TEXT),
        (PromptSectionKey::WorkerLimits, WORKER_LIMITS_DEFAULT_TEXT),
        (PromptSectionKey::Handoff, HANDOFF_DEFAULT_TEXT),
        (PromptSectionKey::Devices, DEVICES_DEFAULT_TEXT),
        (PromptSectionKey::NewCards, NEW_CARDS_DEFAULT_TEXT),
        (
            PromptSectionKey::UserChatActions,
            USER_CHAT_ACTIONS_DEFAULT_TEXT,
        ),
    ];
    for (key, text) in defaults {
        assert_eq!(
            sections
                .iter()
                .find(|section| section.key == key)
                .unwrap()
                .default_text,
            text
        );
    }
    let notes = sections
        .iter()
        .find(|section| section.key == PromptSectionKey::Notes)
        .unwrap();
    assert_eq!(notes.placeholders, ["notes", "notes_detail", "plan"]);
}

#[test]
fn prompt_validation_preserves_unknown_braces_and_requires_only_named_placeholders() {
    assert_eq!(validate_prompt_text(PromptSectionKey::AskFirst, ""), Ok(()));
    assert_eq!(
        validate_prompt_text(
            PromptSectionKey::Notes,
            "N {notes} {notes_detail} {plan} {other}"
        ),
        Ok(())
    );
    assert_eq!(
        validate_prompt_text(PromptSectionKey::Notes, "N {notes} {plan}"),
        Err(PromptError::MissingPlaceholder {
            key: PromptSectionKey::Notes,
            placeholder: "notes_detail".into(),
        })
    );
    assert_eq!(
        validate_prompt_text(PromptSectionKey::Tools, "custom tools"),
        Err(PromptError::Locked(PromptSectionKey::Tools))
    );
    assert!(prompt_sections(
        &BTreeMap::from([("not_a_section".into(), "x".into())]),
        None,
    )
    .is_err());
}

#[test]
fn prompt_text_limit_counts_unicode_characters() {
    let at_limit = "😀".repeat(PROMPT_TEXT_MAX_CHARS);
    assert_eq!(
        validate_prompt_text(PromptSectionKey::AskFirst, &at_limit),
        Ok(())
    );
    assert!(matches!(
        validate_prompt_text(PromptSectionKey::AskFirst, &format!("{at_limit}😀"),),
        Err(PromptError::TooLong {
            actual: 8_001,
            max: 8_000
        })
    ));
}

#[test]
fn ask_first_default_text_is_unchanged() {
    assert_eq!(ASK_FIRST_DEFAULT_TEXT, ASK_FIRST_TEXT);
}

#[test]
fn questions_is_locked_and_directly_after_ask_first_for_ai_cards() {
    let prompt = assemble_card_prompt(
        &default_sections(),
        &CardPromptInput {
            own_prompt: "",
            memory: None,
            notes: "/project/cards/main/notes.md",
            notes_detail: "/project/cards/main/notes-detail.md",
            plan: "/project/cards/main/plan.md",
            shared_scripts: "/project/scripts",
            scripts: "/project/cards/main/scripts",
            tools: None,
            is_worker: false,
            is_runner: false,
            workers: &[],
            can_add_cards: false,
            devices: &[],
            max_chain: 20,
        },
    );
    assert!(in_text_order(
        &prompt,
        &[
            ASK_FIRST_TEXT,
            QUESTIONS_TEXT,
            "/project/cards/main/notes.md"
        ],
    ));
    assert_eq!(
        validate_prompt_text(PromptSectionKey::Questions, "override"),
        Err(PromptError::Locked(PromptSectionKey::Questions))
    );
}

#[test]
fn questions_is_absent_from_user_chat_and_runners() {
    let user_chat = assemble_user_chat_prompt(
        &default_sections(),
        &UserChatPromptInput {
            project_name: "Demo",
            project_id: "demo",
        },
    );
    assert!(!user_chat.contains("aic-question"));

    let runner = assemble_card_prompt(
        &default_sections(),
        &CardPromptInput {
            own_prompt: "runner prompt should not exist",
            memory: Some("/project/memory.md"),
            notes: "/project/cards/runner/notes.md",
            notes_detail: "/project/cards/runner/notes-detail.md",
            plan: "/project/cards/runner/plan.md",
            shared_scripts: "/project/scripts",
            scripts: "/project/cards/runner/scripts",
            tools: None,
            is_worker: false,
            is_runner: true,
            workers: &[],
            can_add_cards: false,
            devices: &[],
            max_chain: 20,
        },
    );
    assert_eq!(runner, "");
}

#[test]
fn lead_prompt_teaches_exact_task_and_question_examples() {
    let workers = [WorkerInfo {
        id: "worker-a".into(),
        name: "Worker A".into(),
        about: "implements".into(),
    }];
    let prompt = format!(
        "{QUESTIONS_TEXT}\n\n{}",
        lead_rules_with_devices(&workers, true, &["box".into()], 6)
    );
    let parsed: Vec<Block> = parse_blocks(&prompt)
        .into_iter()
        .map(|block| block.expect("prompt examples parse"))
        .collect();
    assert!(parsed.iter().any(|block| matches!(
        block,
        Block::Question(QuestionBlock { items }) if items.len() == 1
    )));
    assert!(parsed.iter().any(|block| matches!(
        block,
        Block::Task(TaskBlock {
            group,
            title,
            kind,
            details,
            ..
        }) if !group.is_empty() && !title.is_empty() && kind == "ai" && !details.is_empty()
    )));
    assert!(parsed
        .iter()
        .any(|block| matches!(block, Block::Assign { .. })));
    assert!(parsed
        .iter()
        .any(|block| matches!(block, Block::NewCard { .. })));
}

#[test]
fn every_prompt_example_round_trips_through_parse_blocks() {
    let workers = [WorkerInfo {
        id: "worker-a".into(),
        name: "Worker A".into(),
        about: "implements".into(),
    }];
    let prompts: [String; 3] = [
        QUESTIONS_TEXT.to_string(),
        lead_rules_with_devices(&workers, true, &[], 6),
        assemble_user_chat_prompt(
            &default_sections(),
            &UserChatPromptInput {
                project_name: "Demo",
                project_id: "demo",
            },
        ),
    ];
    for prompt in prompts {
        assert!(!parse_blocks(&prompt).is_empty());
        assert!(parse_blocks(&prompt).into_iter().all(|block| block.is_ok()));
    }
}

#[test]
fn hand_off_and_question_sections_remain_below_prompt_size_budgets() {
    let workers: Vec<WorkerInfo> = (0..3)
        .map(|index| WorkerInfo {
            id: format!("worker-{index}"),
            name: format!("Worker {index}"),
            about: "implements and reports".into(),
        })
        .collect();
    assert!(QUESTIONS_DEFAULT_TEXT.chars().count() < 1_000);
    assert!(
        lead_rules_with_devices(&workers, true, &["box".into()], 20)
            .chars()
            .count()
            < 4_000
    );
}

#[test]
fn worker_question_block_is_allowed_but_assignment_task_and_new_card_are_rejected() {
    let question = ok("```aic-question\nquestion: Which?\nrecommended: Use the first.\n```")
        .pop()
        .unwrap();
    let assignment = ok("```aic-assign\nto: other\ntask: do it\n```")
        .pop()
        .unwrap();
    let task = ok("```aic-task\ngroup: g\ntitle: x\ndetails: do it\n```")
        .pop()
        .unwrap();
    let new_card = ok("```aic-new-card\nname: W\nprompt: help\n```")
        .pop()
        .unwrap();

    assert!(block_allowed_for_card(&question, true));
    assert!(!block_allowed_for_card(&assignment, true));
    assert!(!block_allowed_for_card(&task, true));
    assert!(!block_allowed_for_card(&new_card, true));
    assert!(block_allowed_for_card(&assignment, false));
    assert!(block_allowed_for_card(&task, false));
    assert!(block_allowed_for_card(&new_card, false));
}

#[test]
fn validate_dependencies_accepts_dag_and_rejects_cycles_and_missing() {
    use aic_coord::validate_dependencies;

    let valid = vec![
        ("main".to_string(), vec![]),
        ("worker-a".to_string(), vec![]),
        ("worker-b".to_string(), vec!["worker-a".to_string()]),
    ];
    assert!(validate_dependencies(&valid).is_ok());

    let self_loop = vec![("a".to_string(), vec!["a".to_string()])];
    assert!(validate_dependencies(&self_loop)
        .unwrap_err()
        .contains("itself"));

    let unknown = vec![("a".to_string(), vec!["missing".to_string()])];
    assert!(validate_dependencies(&unknown)
        .unwrap_err()
        .contains("unknown"));

    let cycle = vec![
        ("a".to_string(), vec!["b".to_string()]),
        ("b".to_string(), vec!["a".to_string()]),
    ];
    assert!(validate_dependencies(&cycle).unwrap_err().contains("cycle"));
}

#[test]
fn user_chat_prompt_keeps_its_old_words_and_adds_ask_first() {
    let prompt = assemble_user_chat_prompt(
        &default_sections(),
        &UserChatPromptInput {
            project_name: "Demo Project",
            project_id: "demo",
        },
    );
    assert_eq!(prompt, TODAY_USER_CHAT_PROMPT);
    for needle in [
        "Demo Project",
        "demo",
        "control plane",
        "supplied read-only snapshot",
        "status",
        "errors",
        "plans",
        "memory",
        "aic-new-card",
    ] {
        assert!(prompt.contains(needle), "missing {needle:?} in:\n{prompt}");
    }
    let blocks = parse_blocks(&prompt);
    assert_eq!(blocks.len(), 1, "the only taught action has an example");
    assert!(matches!(
        blocks.as_slice(),
        [Ok(Block::NewCard { name, prompt, .. })] if !name.is_empty() && !prompt.is_empty()
    ));
    for forbidden in [
        "aic-assign",
        "stop <card>",
        "reset <card>",
        "aic media",
        "aic wait",
        "Global resets",
        "file access",
        "shell access",
    ] {
        assert!(
            !prompt
                .to_ascii_lowercase()
                .contains(&forbidden.to_ascii_lowercase()),
            "User Chat must not promise {forbidden:?}"
        );
    }
    let action_prompt = prompt.replace(ASK_FIRST_TEXT, "");
    for forbidden_word in ["stop", "reset", "media", "wait"] {
        assert!(
            !action_prompt
                .split(|character: char| !character.is_alphanumeric())
                .any(|word| word.eq_ignore_ascii_case(forbidden_word)),
            "User Chat must not teach the {forbidden_word:?} action"
        );
    }
    assert!(
        !has_standalone_pi(&prompt),
        "User Chat must not name the engine product"
    );
    assert!(in_text_order(
        &prompt,
        &[
            "read-only snapshot",
            ASK_FIRST_TEXT.lines().next().unwrap(),
            "aic-new-card",
        ],
    ));
}

#[test]
fn lead_rules_with_devices_list_configured_devices() {
    let workers = [
        WorkerInfo {
            id: "worker-a".into(),
            name: "Worker A".into(),
            about: "implements".into(),
        },
        WorkerInfo {
            id: "worker-b".into(),
            name: "Worker B".into(),
            about: "tests".into(),
        },
        WorkerInfo {
            id: "worker-c".into(),
            name: "Worker C".into(),
            about: "reviews".into(),
        },
    ];
    let rules = lead_rules_with_devices(&workers, true, &["obs-box".into()], 6);
    assert!(
        in_text_order(
            &rules,
            &[
                "`to`",
                "optional `session`",
                "optional `device`",
                "final `task`",
            ],
        ),
        "assign keys are taught in parser order"
    );
    for needle in [
        "local",
        "obs-box",
        "saved running device",
        "stops",
        "changes its device",
        "unknown IDs are rejected",
    ] {
        assert!(
            rules.contains(needle),
            "device rules should mention {needle:?}"
        );
    }
    assert!(
        rules
            .find("local")
            .is_some_and(|local| rules[local..].contains("obs-box")),
        "remote devices list local and the configured IDs"
    );
    let no_devices = lead_rules_with_devices(&workers, false, &[], 6);
    assert!(
        !no_devices.contains("saved running device")
            && !no_devices.contains("changes its device")
            && !no_devices.contains("unknown IDs are rejected"),
        "device-running rules appear only when a remote device exists"
    );
    assert!(
        parse_blocks(&rules).into_iter().all(|block| block.is_ok()),
        "every fenced action example is accepted"
    );
    assert!(rules.len() < 3000, "three-worker lead rules stay concise");
    assert!(!has_standalone_pi(&rules));
}
