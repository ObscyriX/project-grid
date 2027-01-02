//! Where a card's agent runs: this device, or another one reached over SSH.
//! The only package that knows how to quote a command for a remote shell.

mod command;
mod process;
pub use command::{CommandResult, HostCommandEvent, HostCommandRequest, HostProcess, OutputStream};
pub use process::{
    process_stop_action, ProcessError, ProcessKind, ProcessRegistry, ProcessSnapshot,
    ProcessStopAction, SystemProcessTracker,
};

use async_trait::async_trait;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
}

impl Os {
    /// "linux" or "windows"; anything else is an error.
    pub fn parse(text: &str) -> Result<Os, HostError> {
        if text.eq_ignore_ascii_case("linux") {
            Ok(Os::Linux)
        } else if text.eq_ignore_ascii_case("windows") {
            Ok(Os::Windows)
        } else {
            Err(HostError::Failed(format!(
                "unknown operating system: {text}"
            )))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshTarget {
    pub host: String,
    pub os: Os,
}

/// A program to start, before or after it is wrapped for a device.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HostCommand {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HostError {
    #[error("cannot be passed safely to the remote shell: {0}")]
    Unsafe(String),
    #[error("{0}")]
    Failed(String),
    #[error("i/o error: {0}")]
    Io(String),
}

/// Turns a command meant for the remote device into the local `ssh` command that runs it there.
pub fn ssh_wrap(cmd: &HostCommand, target: &SshTarget) -> Result<HostCommand, HostError> {
    validate_target(target)?;

    let mut remote = Vec::new();
    if let Some(cwd) = &cmd.cwd {
        remote.push(match target.os {
            Os::Linux => format!("cd {}", quote(cwd, target.os)?),
            Os::Windows => format!("cd /d {}", quote(cwd, target.os)?),
        });
    }

    let mut invocation = match target.os {
        Os::Linux => vec!["exec".to_string()],
        Os::Windows => Vec::new(),
    };
    if !cmd.env.is_empty() {
        match target.os {
            Os::Linux => {
                invocation.push("env".to_string());
                for (name, value) in &cmd.env {
                    validate_env_name(name)?;
                    invocation.push(quote(&format!("{name}={value}"), target.os)?);
                }
            }
            Os::Windows => {
                for (name, value) in &cmd.env {
                    validate_env_name(name)?;
                    remote.push(format!(
                        "set {}",
                        quote(&format!("{name}={value}"), target.os)?
                    ));
                }
            }
        }
    }

    invocation.push(quote(&cmd.program, target.os)?);
    for arg in &cmd.args {
        invocation.push(quote(arg, target.os)?);
    }
    remote.push(invocation.join(" "));

    Ok(ssh_command(&target.host, &remote.join(" && ")))
}

/// The local command that prints a remote file, exiting with code 3 when the file does not exist.
pub fn ssh_read_command(path: &str, target: &SshTarget) -> Result<HostCommand, HostError> {
    validate_target(target)?;
    let remote = match target.os {
        Os::Linux => {
            let path = quote(path, Os::Linux)?;
            format!("if [ -f {path} ]; then cat -- {path}; else exit 3; fi")
        }
        Os::Windows => {
            let path = quote(path, Os::Windows)?;
            format!("if exist {path} (type {path}) else (exit /b 3)")
        }
    };
    Ok(ssh_command(&target.host, &remote))
}

/// The local commands that copy `local_file` to `remote_path`: first make the folder, then `scp`.
pub fn ssh_write_commands(
    local_file: &str,
    remote_path: &str,
    target: &SshTarget,
) -> Result<Vec<HostCommand>, HostError> {
    validate_target(target)?;
    reject_line_breaks(local_file)?;
    let parent = parent_path(remote_path, target.os);
    let mkdir = match target.os {
        Os::Linux => format!("mkdir -p -- {}", quote(&parent, Os::Linux)?),
        Os::Windows => format!(
            "if not exist {} mkdir {}",
            quote(&parent, Os::Windows)?,
            quote(&parent, Os::Windows)?
        ),
    };
    let destination_path = if target.os == Os::Windows {
        remote_path.replace('\\', "/")
    } else {
        remote_path.to_string()
    };
    quote(remote_path, target.os)?;
    Ok(vec![
        ssh_command(&target.host, &mkdir),
        HostCommand {
            program: "scp".into(),
            args: vec![
                "-q".into(),
                "-B".into(),
                local_file.into(),
                format!("{}:{destination_path}", target.host),
            ],
            cwd: None,
            env: Vec::new(),
        },
    ])
}

/// The local command that ensures a remote folder (and its parents) exists.
pub fn ssh_mkdir_command(path: &str, target: &SshTarget) -> Result<HostCommand, HostError> {
    validate_target(target)?;
    let remote = match target.os {
        Os::Linux => format!("mkdir -p -- {}", quote(path, Os::Linux)?),
        Os::Windows => {
            let quoted = quote(path, Os::Windows)?;
            format!("if not exist {quoted} mkdir {quoted}")
        }
    };
    Ok(ssh_command(&target.host, &remote))
}

/// The local command that prints the remote user's home folder.
pub fn ssh_home_command(target: &SshTarget) -> HostCommand {
    let remote = match target.os {
        Os::Linux => "printf %s \"$HOME\"",
        Os::Windows => "echo %USERPROFILE%",
    };
    ssh_command(&target.host, remote)
}

#[async_trait]
pub trait Host: Send + Sync {
    /// "local" or the SSH host name.
    fn label(&self) -> String;
    /// The command to start on this device so that `cmd` runs on the card's device.
    fn wrap(&self, cmd: HostCommand) -> Result<HostCommand, HostError>;
    /// Joins path parts the way the card's device writes paths.
    fn join(&self, base: &str, parts: &[&str]) -> String;
    async fn home(&self) -> Result<String, HostError>;
    /// The file's text, or none when it does not exist.
    async fn read_file(&self, path: &str) -> Result<Option<String>, HostError>;
    /// Writes the file, creating its folder when needed.
    async fn write_file(&self, path: &str, text: &str) -> Result<(), HostError>;
    /// The names of the folders inside `path`, sorted. Empty when `path` does not exist.
    async fn list_dirs(&self, path: &str) -> Result<Vec<String>, HostError>;
    /// Creates `path` and any missing parent folders on the card's device.
    async fn ensure_dir(&self, path: &str) -> Result<(), HostError>;
    async fn spawn(
        &self,
        _request: command::HostCommandRequest,
    ) -> Result<command::HostProcess, HostError> {
        Err(HostError::Failed(
            "command spawning is not implemented by this host".into(),
        ))
    }
    async fn stop_process(&self, _id: &str) -> Result<(), HostError> {
        Err(HostError::Failed(
            "process stopping is not implemented by this host".into(),
        ))
    }
}

pub struct LocalHost;

pub struct SshHost {
    pub target: SshTarget,
}

#[async_trait]
impl Host for LocalHost {
    fn label(&self) -> String {
        "local".into()
    }
    fn wrap(&self, cmd: HostCommand) -> Result<HostCommand, HostError> {
        Ok(cmd)
    }
    fn join(&self, base: &str, parts: &[&str]) -> String {
        let mut path = PathBuf::from(base);
        for part in parts {
            path.push(part);
        }
        path.to_string_lossy().into_owned()
    }
    async fn home(&self) -> Result<String, HostError> {
        let value = if cfg!(windows) {
            std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        } else {
            std::env::var_os("HOME")
        };
        value
            .map(|path| path.to_string_lossy().into_owned())
            .ok_or_else(|| HostError::Failed("home folder is not set".into()))
    }
    async fn read_file(&self, path: &str) -> Result<Option<String>, HostError> {
        match tokio::fs::read(path).await {
            Ok(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|error| HostError::Io(error.to_string())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(HostError::Io(error.to_string())),
        }
    }
    async fn write_file(&self, path: &str, text: &str) -> Result<(), HostError> {
        let path = std::path::Path::new(path);
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|error| HostError::Io(error.to_string()))?;
        }
        tokio::fs::write(path, text)
            .await
            .map_err(|error| HostError::Io(error.to_string()))
    }
    async fn list_dirs(&self, path: &str) -> Result<Vec<String>, HostError> {
        let mut entries = match tokio::fs::read_dir(path).await {
            Ok(entries) => entries,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(Vec::new());
            }
            Err(error) => return Err(HostError::Io(error.to_string())),
        };
        let mut names = Vec::new();
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|error| HostError::Io(error.to_string()))?
        {
            if entry
                .file_type()
                .await
                .map_err(|error| HostError::Io(error.to_string()))?
                .is_dir()
            {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        sort_case_insensitive(&mut names);
        Ok(names)
    }
    async fn ensure_dir(&self, path: &str) -> Result<(), HostError> {
        tokio::fs::create_dir_all(path)
            .await
            .map_err(|error| HostError::Io(error.to_string()))
    }
    async fn spawn(
        &self,
        request: command::HostCommandRequest,
    ) -> Result<command::HostProcess, HostError> {
        command::spawn_local(request).await
    }
    async fn stop_process(&self, id: &str) -> Result<(), HostError> {
        command::stop_process(id)
    }
}

#[async_trait]
impl Host for SshHost {
    fn label(&self) -> String {
        self.target.host.clone()
    }
    fn wrap(&self, cmd: HostCommand) -> Result<HostCommand, HostError> {
        ssh_wrap(&cmd, &self.target)
    }
    fn join(&self, base: &str, parts: &[&str]) -> String {
        let separator = match self.target.os {
            Os::Linux => '/',
            Os::Windows => '\\',
        };
        let mut result = base.to_string();
        for part in parts {
            if !result.ends_with(separator) && !result.is_empty() {
                result.push(separator);
            }
            result.push_str(part.trim_start_matches(separator));
        }
        result
    }
    async fn home(&self) -> Result<String, HostError> {
        validate_target(&self.target)?;
        let output = run_command(&ssh_home_command(&self.target)).await?;
        require_success(&output)?;
        Ok(output_text(&output.stdout)?.trim().to_string())
    }
    async fn read_file(&self, path: &str) -> Result<Option<String>, HostError> {
        let command = ssh_read_command(path, &self.target)?;
        let output = run_command(&command).await?;
        match output.status.code() {
            Some(0) => Ok(Some(output_text(&output.stdout)?)),
            Some(3) => Ok(None),
            _ => Err(command_failure(&output)),
        }
    }
    async fn write_file(&self, path: &str, text: &str) -> Result<(), HostError> {
        let local_file = create_temporary_file(text).await?;
        let commands = match ssh_write_commands(&local_file, path, &self.target) {
            Ok(commands) => commands,
            Err(error) => {
                let _ = tokio::fs::remove_file(&local_file).await;
                return Err(error);
            }
        };

        let mut result = Ok(());
        for command in commands {
            let output = match run_command(&command).await {
                Ok(output) => output,
                Err(error) => {
                    result = Err(error);
                    break;
                }
            };
            if let Err(error) = require_success(&output) {
                result = Err(error);
                break;
            }
        }
        let cleanup = tokio::fs::remove_file(&local_file)
            .await
            .map_err(|error| HostError::Io(error.to_string()));
        result.and(cleanup)
    }
    async fn list_dirs(&self, path: &str) -> Result<Vec<String>, HostError> {
        let command = ssh_list_dirs_command(path, &self.target)?;
        let output = run_command(&command).await?;
        let empty_windows_listing = self.target.os == Os::Windows
            && output.status.code() == Some(1)
            && output.stdout.is_empty();
        if !output.status.success() && !empty_windows_listing {
            return Err(command_failure(&output));
        }

        let stdout = output_text(&output.stdout)?;
        let mut names: Vec<_> = stdout
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
        sort_case_insensitive(&mut names);
        Ok(names)
    }
    async fn ensure_dir(&self, path: &str) -> Result<(), HostError> {
        let command = ssh_mkdir_command(path, &self.target)?;
        let output = run_command(&command).await?;
        require_success(&output)
    }
    async fn spawn(
        &self,
        request: command::HostCommandRequest,
    ) -> Result<command::HostProcess, HostError> {
        command::spawn_ssh(self, request).await
    }
    async fn stop_process(&self, id: &str) -> Result<(), HostError> {
        command::stop_process(id)
    }
}

fn ssh_command(host: &str, remote: &str) -> HostCommand {
    HostCommand {
        program: "ssh".into(),
        args: vec![
            "-T".into(),
            "-o".into(),
            "BatchMode=yes".into(),
            host.into(),
            remote.into(),
        ],
        cwd: None,
        env: Vec::new(),
    }
}

fn validate_target(target: &SshTarget) -> Result<(), HostError> {
    reject_line_breaks(&target.host)?;
    if target.host.is_empty() || target.host.starts_with('-') {
        return Err(HostError::Unsafe(target.host.clone()));
    }
    Ok(())
}

fn validate_env_name(name: &str) -> Result<(), HostError> {
    if name.is_empty()
        || !name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err(HostError::Unsafe(name.into()));
    }
    Ok(())
}

fn reject_line_breaks(value: &str) -> Result<(), HostError> {
    if value.contains(['\r', '\n']) {
        return Err(HostError::Unsafe(value.into()));
    }
    Ok(())
}

fn quote(value: &str, os: Os) -> Result<String, HostError> {
    reject_line_breaks(value)?;
    match os {
        Os::Linux => Ok(format!("'{}'", value.replace('\'', "'\\''"))),
        Os::Windows => {
            if value
                .chars()
                .any(|character| matches!(character, '"' | '%' | '^' | '&' | '|' | '<' | '>'))
            {
                return Err(HostError::Unsafe(value.into()));
            }
            Ok(format!("\"{value}\""))
        }
    }
}

fn parent_path(path: &str, os: Os) -> String {
    let index = match os {
        Os::Linux => path.rfind('/'),
        Os::Windows => path.rfind(['\\', '/']),
    };
    match index {
        Some(0) => path[..1].to_string(),
        Some(2) if os == Os::Windows && path.as_bytes().get(1) == Some(&b':') => {
            path[..3].to_string()
        }
        Some(index) => path[..index].to_string(),
        None => ".".into(),
    }
}

async fn run_command(host_command: &HostCommand) -> Result<std::process::Output, HostError> {
    let mut command = Command::new(&host_command.program);
    command
        .args(&host_command.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = &host_command.cwd {
        command.current_dir(cwd);
    }
    for (name, value) in &host_command.env {
        command.env(name, value);
    }
    command
        .output()
        .await
        .map_err(|error| HostError::Io(error.to_string()))
}

fn command_failure(output: &std::process::Output) -> HostError {
    HostError::Failed(String::from_utf8_lossy(&output.stderr).into_owned())
}

fn require_success(output: &std::process::Output) -> Result<(), HostError> {
    if output.status.success() {
        Ok(())
    } else {
        Err(command_failure(output))
    }
}

fn output_text(bytes: &[u8]) -> Result<String, HostError> {
    String::from_utf8(bytes.to_vec()).map_err(|error| HostError::Io(error.to_string()))
}

fn sort_case_insensitive(values: &mut [String]) {
    values.sort_by(|left, right| {
        left.to_lowercase()
            .cmp(&right.to_lowercase())
            .then_with(|| left.cmp(right))
    });
}

async fn create_temporary_file(text: &str) -> Result<String, HostError> {
    static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

    loop {
        let id = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("aic-host-{}-{id}", std::process::id()));
        match tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .await
        {
            Ok(mut file) => {
                if let Err(error) = file.write_all(text.as_bytes()).await {
                    let _ = tokio::fs::remove_file(&path).await;
                    return Err(HostError::Io(error.to_string()));
                }
                return Ok(path.to_string_lossy().into_owned());
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(HostError::Io(error.to_string())),
        }
    }
}

/// The local command that prints the names of the folders inside a remote folder, one per line,
/// and prints nothing when the folder does not exist.
pub fn ssh_list_dirs_command(path: &str, target: &SshTarget) -> Result<HostCommand, HostError> {
    validate_target(target)?;
    let remote = match target.os {
        Os::Linux => {
            let path = quote(path, Os::Linux)?;
            format!(
                "if [ -d {path} ]; then cd {path} && for d in */; do if [ -d \"$d\" ]; then printf '%s\\n' \"${{d%/}}\"; fi; done; fi"
            )
        }
        Os::Windows => format!(
            "if exist {} dir /b /ad {}",
            quote(path, Os::Windows)?,
            quote(path, Os::Windows)?
        ),
    };
    Ok(ssh_command(&target.host, &remote))
}
