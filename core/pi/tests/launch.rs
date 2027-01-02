use std::path::PathBuf;

use aic_pi::{build_command, PiError, SessionSpec};

/*
Prompt launch contract fixed by these tests:

#[derive(Debug, Clone)]
pub struct SessionSpec {
    pub pi_command: Vec<String>,
    pub working_dir: PathBuf,
    pub session_id: String,
    pub session_dir: PathBuf,
    pub model: Option<String>,
    pub tools: Option<Vec<String>>,
    pub thinking: Option<String>,
    pub system_prompt_file: Option<PathBuf>,
    pub skill_dirs: Vec<PathBuf>,
    pub env: Vec<(String, String)>,
}
pub fn build_command(spec: &SessionSpec) -> Result<LaunchCommand, PiError>;

There is no `replace_system_prompt` field. A supplied prompt always becomes
`--append-system-prompt <file>` and never `--system-prompt`.
*/

fn minimal() -> SessionSpec {
    SessionSpec {
        pi_command: vec!["pi".to_string()],
        working_dir: PathBuf::from("work"),
        session_id: "card-1".to_string(),
        session_dir: PathBuf::from("chats"),
        model: None,
        tools: None,
        thinking: None,
        system_prompt_file: None,
        skill_dirs: Vec::new(),
        env: Vec::new(),
    }
}

#[test]
fn thinking_adds_the_flag_and_no_thinking_leaves_it_out() {
    let mut spec = minimal();
    spec.thinking = Some("xhigh".to_string());
    let cmd = build_command(&spec).unwrap();
    assert!(cmd
        .args
        .windows(2)
        .any(|pair| pair == ["--thinking", "xhigh"]));
    assert!(!build_command(&minimal())
        .unwrap()
        .args
        .contains(&"--thinking".to_string()));
}

#[test]
fn prompt_files_are_always_appended() {
    let mut spec = minimal();
    spec.system_prompt_file = Some(PathBuf::from("prompt.md"));
    let cmd = build_command(&spec).unwrap();
    assert!(cmd.args.ends_with(&[
        "--append-system-prompt".to_string(),
        "prompt.md".to_string()
    ]));
    assert!(!cmd.args.contains(&"--system-prompt".to_string()));
}

#[test]
fn the_tool_free_user_chat_prompt_is_appended_too() {
    let mut spec = minimal();
    spec.tools = Some(Vec::new());
    spec.system_prompt_file = Some(PathBuf::from("chat.system-prompt.md"));
    let cmd = build_command(&spec).unwrap();

    assert!(cmd.args.contains(&"--no-tools".to_string()));
    assert!(cmd
        .args
        .windows(2)
        .any(|pair| pair == ["--append-system-prompt", "chat.system-prompt.md",]));
    assert!(!cmd.args.contains(&"--system-prompt".to_string()));
}

#[test]
fn tool_selection_distinguishes_defaults_none_and_allowlist() {
    let defaults = build_command(&minimal()).unwrap();
    assert!(!defaults.args.contains(&"--tools".to_string()));
    assert!(!defaults.args.contains(&"--no-tools".to_string()));

    let mut spec = minimal();
    spec.tools = Some(Vec::new());
    let none = build_command(&spec).unwrap();
    assert!(none.args.contains(&"--no-tools".to_string()));
    assert!(!none.args.contains(&"--tools".to_string()));

    spec.tools = Some(vec!["read".into(), "bash".into()]);
    let selected = build_command(&spec).unwrap();
    assert!(selected
        .args
        .windows(2)
        .any(|pair| pair == ["--tools", "read,bash"]));
    assert!(!selected.args.contains(&"--no-tools".to_string()));
}

fn is_invalid(spec: &SessionSpec) -> bool {
    matches!(build_command(spec), Err(PiError::InvalidSpec(_)))
}

#[test]
fn minimal_spec_gives_only_the_required_arguments() {
    let cmd = build_command(&minimal()).unwrap();
    assert_eq!(cmd.program, "pi");
    assert_eq!(
        cmd.args,
        [
            "--mode",
            "rpc",
            "--session-id",
            "card-1",
            "--session-dir",
            "chats"
        ]
    );
    assert_eq!(cmd.cwd, PathBuf::from("work"));
    assert!(cmd.env.is_empty());
}

#[test]
fn full_spec_adds_each_option_in_order() {
    let mut spec = minimal();
    spec.pi_command = vec!["cmd".into(), "/c".into(), "pi".into()];
    spec.model = Some("gateway/model-x".into());
    spec.tools = Some(vec!["read".into(), "bash".into()]);
    spec.thinking = Some("high".into());
    spec.system_prompt_file = Some(PathBuf::from("prompt.md"));
    spec.skill_dirs = vec![PathBuf::from("scripts-a"), PathBuf::from("scripts-b")];
    spec.env = vec![("KEY".into(), "value".into())];

    let cmd = build_command(&spec).unwrap();
    assert_eq!(cmd.program, "cmd");
    assert_eq!(
        cmd.args,
        [
            "/c",
            "pi",
            "--mode",
            "rpc",
            "--session-id",
            "card-1",
            "--session-dir",
            "chats",
            "--model",
            "gateway/model-x",
            "--tools",
            "read,bash",
            "--thinking",
            "high",
            "--append-system-prompt",
            "prompt.md",
            "--skill",
            "scripts-a",
            "--skill",
            "scripts-b",
        ]
    );
    assert_eq!(cmd.env, [("KEY".to_string(), "value".to_string())]);
}

#[test]
fn empty_pi_command_is_invalid() {
    let mut spec = minimal();
    spec.pi_command = Vec::new();
    assert!(is_invalid(&spec));
}

#[test]
fn bad_session_ids_are_invalid() {
    for id in [
        "",
        "has space",
        "a/b",
        "-lead",
        "trail-",
        ".dot",
        "semi;colon",
    ] {
        let mut spec = minimal();
        spec.session_id = id.to_string();
        assert!(is_invalid(&spec), "session id {id:?} should be refused");
    }
}

#[test]
fn good_session_ids_are_accepted() {
    for id in ["a", "7", "A1", "card.1_x-2"] {
        let mut spec = minimal();
        spec.session_id = id.to_string();
        assert!(
            build_command(&spec).is_ok(),
            "session id {id:?} should be accepted"
        );
    }
}
