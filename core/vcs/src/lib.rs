//! Version control for a project folder. The only package that runs git.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitStatus {
    pub is_repo: bool,
    pub branch: Option<String>,
    pub remote: Option<String>,
    pub changed: Vec<ChangedFile>,
    /// Commits here that the remote branch lacks. None when there is no remote branch to compare with.
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    /// "new", "modified" or "deleted".
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VcsError {
    #[error("git is not installed on this device")]
    NotAvailable,
    #[error("the folder is not a git repo")]
    NotARepo,
    #[error("there is nothing to commit")]
    NothingToCommit,
    #[error("the project has no remote address")]
    NoRemote,
    #[error("{0}")]
    Failed(String),
}

pub struct Git {
    _dir: PathBuf,
}

impl Git {
    pub fn new(_dir: impl Into<PathBuf>) -> Git {
        Git { _dir: _dir.into() }
    }

    pub fn available() -> bool {
        run_git_in(None, &["--version"]).is_ok()
    }

    pub fn is_repo(&self) -> bool {
        self._dir.join(".git").exists()
    }

    pub fn init(&self) -> Result<(), VcsError> {
        run_git_in(Some(&self._dir), &["init"]).map(|_| ())
    }

    pub fn status(&self) -> Result<GitStatus, VcsError> {
        if !self.is_repo() {
            return Ok(GitStatus {
                is_repo: false,
                branch: None,
                remote: None,
                changed: Vec::new(),
                ahead: None,
                behind: None,
            });
        }

        let branch_output = git_output_in(Some(&self._dir), &["branch", "--show-current"])?;
        let branch = trimmed_stdout(&branch_output);
        let branch = if branch.is_empty() {
            None
        } else {
            Some(branch)
        };

        let remote = match git_output_in(Some(&self._dir), &["remote", "get-url", "origin"]) {
            Ok(output) if output.status.success() => {
                let value = trimmed_stdout(&output);
                if value.is_empty() {
                    None
                } else {
                    Some(value)
                }
            }
            Ok(_) | Err(VcsError::Failed(_)) => None,
            Err(error) => return Err(error),
        };

        let status_output = git_output_in(
            Some(&self._dir),
            &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
        )?;
        let changed = parse_status(&status_output.stdout);

        let (ahead, behind) = match git_output_in(
            Some(&self._dir),
            &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"],
        ) {
            Ok(output) if output.status.success() => parse_ahead_behind(&output),
            Ok(_) | Err(VcsError::Failed(_)) => (None, None),
            Err(error) => return Err(error),
        };

        Ok(GitStatus {
            is_repo: true,
            branch,
            remote,
            changed,
            ahead,
            behind,
        })
    }

    /// Stages everything and commits. Returns the short hash of the new commit.
    pub fn commit(&self, message: &str) -> Result<String, VcsError> {
        if message.trim().is_empty() {
            return Err(VcsError::Failed("commit message is empty".to_string()));
        }
        if !self.is_repo() {
            return Err(VcsError::NotARepo);
        }

        git_output_in(Some(&self._dir), &["add", "-A"])?;

        let mut diff_command = git_command_in(Some(&self._dir));
        diff_command.args(["diff", "--cached", "--quiet", "--exit-code"]);
        let diff = run_output(diff_command)?;
        if diff.status.code() == Some(0) {
            return Err(VcsError::NothingToCommit);
        }
        if diff.status.code() != Some(1) {
            return Err(failed_output(&diff));
        }

        let name = git_output_in(Some(&self._dir), &["config", "user.name"]);
        let email = git_output_in(Some(&self._dir), &["config", "user.email"]);
        let missing_name = match name {
            Ok(output) if output.status.success() => trimmed_stdout(&output).is_empty(),
            Ok(_) | Err(_) => true,
        };
        let missing_email = match email {
            Ok(output) if output.status.success() => trimmed_stdout(&output).is_empty(),
            Ok(_) | Err(_) => true,
        };

        let mut args = Vec::<&str>::new();
        if missing_name {
            args.push("-c");
            args.push("user.name=aic");
        }
        if missing_email {
            args.push("-c");
            args.push("user.email=aic@localhost");
        }
        args.push("commit");
        args.push("-m");

        let mut command = git_command_in(Some(&self._dir));
        command.args(&args).arg(message);
        let output = run_output(command)?;
        if !output.status.success() {
            return Err(failed_output(&output));
        }

        let hash = git_output_in(Some(&self._dir), &["rev-parse", "--short", "HEAD"])?;
        Ok(trimmed_stdout(&hash))
    }

    pub fn set_remote(&self, url: &str) -> Result<(), VcsError> {
        if !self.is_repo() {
            return Err(VcsError::NotARepo);
        }
        match git_output_in(Some(&self._dir), &["remote", "get-url", "origin"]) {
            Ok(output) if output.status.success() => {
                git_output_in(Some(&self._dir), &["remote", "set-url", "origin", url])?;
            }
            Ok(_) | Err(VcsError::Failed(_)) => {
                git_output_in(Some(&self._dir), &["remote", "add", "origin", url])?;
            }
            Err(error) => return Err(error),
        }
        Ok(())
    }

    pub fn push(&self) -> Result<(), VcsError> {
        self.require_repo_and_remote()?;
        run_git_in(Some(&self._dir), &["push", "-u", "origin", "HEAD"]).map(|_| ())
    }

    pub fn fetch(&self) -> Result<(), VcsError> {
        self.require_repo_and_remote()?;
        run_git_in(Some(&self._dir), &["fetch", "origin"]).map(|_| ())
    }

    /// Brings in the remote's commits only when that needs no merge.
    pub fn pull(&self) -> Result<(), VcsError> {
        self.require_repo_and_remote()?;
        run_git_in(Some(&self._dir), &["pull", "--ff-only"]).map(|_| ())
    }

    pub fn clone_into(url: &str, dest: &Path) -> Result<Git, VcsError> {
        let mut command = git_command_in(None);
        command.args(["clone", url]).arg(dest);
        run_output(command).and_then(|output| {
            if output.status.success() {
                Ok(Git::new(dest))
            } else {
                Err(failed_output(&output))
            }
        })
    }

    fn require_repo_and_remote(&self) -> Result<(), VcsError> {
        if !self.is_repo() {
            return Err(VcsError::NotARepo);
        }
        match git_output_in(Some(&self._dir), &["remote", "get-url", "origin"]) {
            Ok(output) if output.status.success() => Ok(()),
            Ok(_) | Err(VcsError::Failed(_)) => Err(VcsError::NoRemote),
            Err(error) => Err(error),
        }
    }
}

fn git_command_in(dir: Option<&Path>) -> Command {
    let mut command = Command::new("git");
    command.env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null());
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    command
}

fn run_output(mut command: Command) -> Result<Output, VcsError> {
    command.output().map_err(|_| VcsError::NotAvailable)
}

fn git_output_in(dir: Option<&Path>, args: &[&str]) -> Result<Output, VcsError> {
    let mut command = git_command_in(dir);
    command.args(args);
    let output = run_output(command)?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(failed_output(&output))
    }
}

fn run_git_in(dir: Option<&Path>, args: &[&str]) -> Result<Output, VcsError> {
    git_output_in(dir, args)
}

fn failed_output(output: &Output) -> VcsError {
    let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
    VcsError::Failed(message)
}

fn trimmed_stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn parse_status(bytes: &[u8]) -> Vec<ChangedFile> {
    let mut fields = bytes.split(|byte| *byte == 0);
    let mut changed = Vec::new();
    let mut skip_next = false;

    while let Some(field) = fields.next() {
        if field.is_empty() {
            continue;
        }
        if skip_next {
            skip_next = false;
            continue;
        }

        if field.len() < 4 {
            continue;
        }
        let status = &field[..2];
        let path = String::from_utf8_lossy(&field[3..]).replace('\\', "/");
        let status_chars = (status[0] as char, status[1] as char);
        let state = if status_chars.0 == 'D'
            || status_chars.1 == 'D'
            || status_chars.0 == 'R'
            || status_chars.0 == 'C'
        {
            if status_chars.0 == 'D' || status_chars.1 == 'D' {
                "deleted"
            } else {
                "modified"
            }
        } else if status_chars.0 == 'A' || status == b"??" {
            "new"
        } else {
            "modified"
        };
        changed.push(ChangedFile {
            path,
            state: state.to_string(),
        });

        if status_chars.0 == 'R' || status_chars.0 == 'C' {
            skip_next = true;
        }
    }
    changed
}

fn parse_ahead_behind(output: &Output) -> (Option<u32>, Option<u32>) {
    let text = trimmed_stdout(output);
    let mut values = text.split_whitespace();
    match (values.next(), values.next()) {
        (Some(ahead), Some(behind)) => (ahead.parse().ok(), behind.parse().ok()),
        _ => (None, None),
    }
}
