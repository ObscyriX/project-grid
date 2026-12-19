use std::path::PathBuf;

use crate::PiError;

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
    pub replace_system_prompt: bool,
    pub skill_dirs: Vec<PathBuf>,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct LaunchCommand {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
}

pub fn build_command(spec: &SessionSpec) -> Result<LaunchCommand, PiError> {
    if spec.pi_command.is_empty() {
        return Err(PiError::InvalidSpec(
            "the Pi command must not be empty".to_string(),
        ));
    }

    let id = spec.session_id.as_bytes();
    let valid_id = !id.is_empty()
        && id[0].is_ascii_alphanumeric()
        && id[id.len() - 1].is_ascii_alphanumeric()
        && id
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(*byte, b'.' | b'_' | b'-'));
    if !valid_id {
        return Err(PiError::InvalidSpec(format!(
            "invalid session ID {:?}",
            spec.session_id
        )));
    }

    let mut args = spec.pi_command[1..].to_vec();
    args.extend([
        "--mode".to_string(),
        "rpc".to_string(),
        "--session-id".to_string(),
        spec.session_id.clone(),
        "--session-dir".to_string(),
        spec.session_dir.to_string_lossy().into_owned(),
    ]);
    if let Some(model) = &spec.model {
        args.extend(["--model".to_string(), model.clone()]);
    }
    if let Some(tools) = &spec.tools {
        args.extend(["--tools".to_string(), tools.join(",")]);
    }
    if let Some(thinking) = &spec.thinking {
        args.extend(["--thinking".to_string(), thinking.clone()]);
    }
    if let Some(path) = &spec.system_prompt_file {
        args.extend([
            if spec.replace_system_prompt {
                "--system-prompt"
            } else {
                "--append-system-prompt"
            }
            .to_string(),
            path.to_string_lossy().into_owned(),
        ]);
    }
    for path in &spec.skill_dirs {
        args.extend(["--skill".to_string(), path.to_string_lossy().into_owned()]);
    }

    Ok(LaunchCommand {
        program: spec.pi_command[0].clone(),
        args,
        cwd: spec.working_dir.clone(),
        env: spec.env.clone(),
    })
}
