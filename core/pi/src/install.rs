use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aic_agent::{
    AgentError, EngineAdministration, EngineInstallResult, EngineLaunch, EngineStatus, NodeStatus,
};
use async_trait::async_trait;
use serde_json::Value;
use tokio::process::Command;

pub const PORTABLE_ENGINE_VERSION: &str = "1.12.0";

const PACKAGE_NAME: &str = "@earendil-works/pi-coding-agent";
const NODE_MINIMUM: &str = "22.19.0";
const INSTALL_TIMEOUT: Duration = Duration::from_secs(600);

type Diagnostic = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct InstallState {
    installing: bool,
    terminal: Option<EngineStatus>,
}

pub struct PiPortableEngine {
    root: PathBuf,
    node_command: Vec<String>,
    install_command: Vec<String>,
    state: Arc<Mutex<InstallState>>,
    diagnostic: Option<Diagnostic>,
}

impl Clone for PiPortableEngine {
    fn clone(&self) -> Self {
        Self {
            root: self.root.clone(),
            node_command: self.node_command.clone(),
            install_command: self.install_command.clone(),
            state: self.state.clone(),
            diagnostic: self.diagnostic.clone(),
        }
    }
}

impl PiPortableEngine {
    pub fn new(root: PathBuf) -> Self {
        Self::with_commands(root, default_node_command(), default_install_command())
    }

    pub fn with_commands(
        root: PathBuf,
        node_command: Vec<String>,
        install_command: Vec<String>,
    ) -> Self {
        Self {
            root,
            node_command,
            install_command,
            state: Arc::new(Mutex::new(InstallState::default())),
            diagnostic: None,
        }
    }

    pub fn with_diagnostic(mut self, diagnostic: Diagnostic) -> Self {
        self.diagnostic = Some(diagnostic);
        self
    }

    fn observed_status(
        &self,
    ) -> impl std::future::Future<Output = Result<EngineStatus, AgentError>> + '_ {
        status_for(&self.root, &self.node_command)
    }

    async fn run_install(&self) -> Result<EngineInstallResult, AgentError> {
        let engine_dir = self.root.join("engine");
        let staging = engine_dir.join(".installing");
        let runtime = engine_dir.join("runtime");
        let old = engine_dir.join(".runtime-old");
        let preparation = std::fs::create_dir_all(&engine_dir)
            .map_err(|error| format!("could not prepare engine folder: {error}"))
            .and_then(|_| remove_path(&staging).map_err(|error| error.to_string()))
            .and_then(|_| remove_path(&old).map_err(|error| error.to_string()));
        let node = check_node(&self.node_command).await;
        if let Err(error) = preparation {
            return Ok(EngineInstallResult {
                status: self.failure(node, error),
            });
        }
        if !node.ok {
            let status = EngineStatus {
                state: "failed".to_string(),
                required_version: PORTABLE_ENGINE_VERSION.to_string(),
                installed_version: installed_version(&self.root).and_then(Result::ok),
                node,
                error: Some(
                    "Node.js 22.19 or newer is required before the engine can be installed"
                        .to_string(),
                ),
            };
            self.save_terminal(status.clone());
            return Ok(EngineInstallResult { status });
        }

        let (program, leading) = self.install_command.split_first().ok_or_else(|| {
            AgentError::Rejected("the engine install command is empty".to_string())
        })?;
        let mut command = Command::new(program);
        command.args(leading);
        command.args([
            "install",
            "--ignore-scripts",
            "--prefix",
            staging
                .to_str()
                .ok_or_else(|| AgentError::Other("engine staging path is not UTF-8".to_string()))?,
            &format!("{PACKAGE_NAME}@{PORTABLE_ENGINE_VERSION}"),
        ]);
        command
            .kill_on_drop(true)
            .env("NODE_OPTIONS", install_node_options())
            .env_remove("NODE_TLS_REJECT_UNAUTHORIZED")
            .env_remove("npm_config_strict_ssl")
            .env_remove("NPM_CONFIG_STRICT_SSL")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let output = match tokio::time::timeout(INSTALL_TIMEOUT, command.output()).await {
            Ok(Ok(output)) => output,
            Ok(Err(error)) => {
                return Ok(EngineInstallResult {
                    status: self.failure(
                        node,
                        format!("could not start the engine installer: {error}"),
                    ),
                });
            }
            Err(_) => {
                return Ok(EngineInstallResult {
                    status: self.failure(
                        node,
                        "the engine install took too long and was stopped".to_string(),
                    ),
                });
            }
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if let Some(diagnostic) = &self.diagnostic {
            diagnostic(&stdout);
            diagnostic(&stderr);
        }
        if !output.status.success() {
            let raw = if stderr.trim().is_empty() {
                stdout.trim().to_string()
            } else {
                stderr.trim().to_string()
            };
            return Ok(EngineInstallResult {
                status: self.failure(node, install_error_text(&raw, Some(output.status))),
            });
        }

        let installed_version = match installed_version_at(&staging) {
            Ok(version) if version == PORTABLE_ENGINE_VERSION => version,
            Ok(version) => {
                let _ = remove_path(&staging);
                return Ok(EngineInstallResult {
                    status: self.failure(
                        node,
                        format!(
                            "the downloaded engine version is {version}, expected {PORTABLE_ENGINE_VERSION}"
                        ),
                    ),
                });
            }
            Err(error) => {
                let _ = remove_path(&staging);
                return Ok(EngineInstallResult {
                    status: self.failure(node, error.to_string()),
                });
            }
        };
        if let Err(error) = verify_at(&staging, &self.node_command).await {
            let _ = remove_path(&staging);
            return Ok(EngineInstallResult {
                status: self.failure(node, error.to_string()),
            });
        }

        let had_runtime = runtime.exists();
        if had_runtime {
            if let Err(error) = std::fs::rename(&runtime, &old) {
                return Ok(EngineInstallResult {
                    status: self
                        .failure(node, format!("could not replace the ready engine: {error}")),
                });
            }
        }
        if let Err(error) = std::fs::rename(&staging, &runtime) {
            let _ = remove_path(&staging);
            if had_runtime {
                let _ = std::fs::rename(&old, &runtime);
            }
            return Ok(EngineInstallResult {
                status: self.failure(
                    node,
                    format!("could not activate the downloaded engine: {error}"),
                ),
            });
        }
        if had_runtime {
            if let Err(error) = remove_path(&old) {
                return Ok(EngineInstallResult {
                    status: self.failure(
                        node,
                        format!(
                            "the engine is ready but its old copy could not be removed: {error}"
                        ),
                    ),
                });
            }
        }

        let status = EngineStatus {
            state: "ready".to_string(),
            required_version: PORTABLE_ENGINE_VERSION.to_string(),
            installed_version: Some(installed_version),
            node,
            error: None,
        };
        self.save_terminal(status.clone());
        Ok(EngineInstallResult { status })
    }

    fn failure(&self, node: NodeStatus, error: String) -> EngineStatus {
        let status = EngineStatus {
            state: "failed".to_string(),
            required_version: PORTABLE_ENGINE_VERSION.to_string(),
            installed_version: installed_version(&self.root).and_then(Result::ok),
            node,
            error: Some(neutral_install_error(&error)),
        };
        self.save_terminal(status.clone());
        status
    }

    fn save_terminal(&self, status: EngineStatus) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.installing = false;
        state.terminal = Some(status);
    }
}

#[async_trait]
impl EngineAdministration for PiPortableEngine {
    async fn status(&self) -> Result<EngineStatus, AgentError> {
        let (installing, terminal) = {
            let state = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            (state.installing, state.terminal.clone())
        };
        if installing {
            let node = check_node(&self.node_command).await;
            return Ok(EngineStatus {
                state: "installing".to_string(),
                required_version: PORTABLE_ENGINE_VERSION.to_string(),
                installed_version: installed_version(&self.root).and_then(Result::ok),
                node,
                error: None,
            });
        }
        if let Some(mut status) = terminal {
            status.node = check_node(&self.node_command).await;
            return Ok(status);
        }
        self.observed_status().await
    }

    async fn install(&self) -> Result<EngineInstallResult, AgentError> {
        {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if state.installing {
                return Err(AgentError::Rejected(
                    "an engine installation is already running".to_string(),
                ));
            }
            state.installing = true;
            state.terminal = None;
        }
        let result = self.run_install().await;
        if result.is_err() {
            self.state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .installing = false;
        }
        result
    }

    async fn remove(&self) -> Result<(), AgentError> {
        if self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .installing
        {
            return Err(AgentError::Rejected(
                "the engine cannot be removed while it is installing".to_string(),
            ));
        }
        remove_path(&self.root.join("engine").join("runtime"))?;
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .terminal = None;
        Ok(())
    }
}

pub fn default_node_command() -> Vec<String> {
    vec!["node".to_string()]
}

pub fn default_install_command() -> Vec<String> {
    #[cfg(windows)]
    {
        vec!["npm.cmd".to_string()]
    }
    #[cfg(not(windows))]
    {
        vec!["npm".to_string()]
    }
}

pub async fn check_node(command: &[String]) -> NodeStatus {
    let minimum = NODE_MINIMUM.to_string();
    let invalid = |message: String| NodeStatus {
        ok: false,
        version: None,
        minimum: minimum.clone(),
        error: Some(message),
    };
    let Some(program) = command.first() else {
        return invalid("Node.js could not be found on PATH".to_string());
    };
    let output = match Command::new(program)
        .args(&command[1..])
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .await
    {
        Ok(output) => output,
        Err(error) => return invalid(format!("Node.js could not be started: {error}")),
    };
    if !output.status.success() {
        return invalid("Node.js could not be started; install Node.js 22.19 or newer".to_string());
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let version = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    let Some(numbers) = parse_version(version) else {
        return invalid(format!(
            "Node.js returned an unrecognised version {:?}; Node.js 22.19 or newer is required",
            raw.trim()
        ));
    };
    if numbers < (22, 19, 0) {
        return invalid(format!(
            "Node.js {version} is too old; install Node.js 22.19 or newer"
        ));
    }
    NodeStatus {
        ok: true,
        version: Some(version.to_string()),
        minimum,
        error: None,
    }
}

pub async fn verify_install(root: &Path, node_command: &[String]) -> Result<String, AgentError> {
    verify_at(&root.join("engine").join("runtime"), node_command).await
}

async fn verify_at(prefix: &Path, node_command: &[String]) -> Result<String, AgentError> {
    let version =
        installed_version_at(prefix).map_err(|error| AgentError::Other(error.to_string()))?;
    if version != PORTABLE_ENGINE_VERSION {
        return Err(AgentError::Other(format!(
            "the installed engine version is {version}, expected {PORTABLE_ENGINE_VERSION}"
        )));
    }
    let entry = portable_entry_at(prefix)?;
    let Some(program) = node_command.first() else {
        return Err(AgentError::Other(
            "the Node.js command is empty".to_string(),
        ));
    };
    let output = Command::new(program)
        .args(&node_command[1..])
        .arg(entry)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .map_err(|error| {
            AgentError::Other(format!("the installed engine could not start: {error}"))
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        return Err(AgentError::Other(if detail.is_empty() {
            format!(
                "the installed engine version check exited with {}",
                output.status
            )
        } else {
            format!(
                "the installed engine version check failed: {}",
                neutral_install_error(detail)
            )
        }));
    }
    Ok(version)
}

pub fn portable_entry(root: &Path) -> Result<PathBuf, AgentError> {
    portable_entry_at(&root.join("engine").join("runtime"))
}

fn portable_entry_at(prefix: &Path) -> Result<PathBuf, AgentError> {
    let package = prefix
        .join("node_modules")
        .join("@earendil-works")
        .join("pi-coding-agent");
    let metadata: Value = serde_json::from_slice(
        &std::fs::read(package.join("package.json")).map_err(|error| {
            AgentError::Other(format!("the installed engine metadata is missing: {error}"))
        })?,
    )
    .map_err(|error| {
        AgentError::Other(format!("the installed engine metadata is invalid: {error}"))
    })?;
    let relative = metadata
        .get("bin")
        .and_then(Value::as_object)
        .and_then(|bins| bins.get("pi"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            AgentError::Other("the installed engine has no safe pi bin entry".to_string())
        })?;
    let relative = Path::new(relative);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(AgentError::Other(
            "the installed engine bin entry escapes its package".to_string(),
        ));
    }
    let entry = package.join(relative);
    if !entry.is_file() {
        return Err(AgentError::Other(
            "the installed engine bin entry is missing".to_string(),
        ));
    }
    let package_canonical = std::fs::canonicalize(&package).map_err(|error| {
        AgentError::Other(format!(
            "the installed engine package path cannot be resolved: {error}"
        ))
    })?;
    let entry_canonical = std::fs::canonicalize(&entry).map_err(|error| {
        AgentError::Other(format!(
            "the installed engine bin path cannot be resolved: {error}"
        ))
    })?;
    if !entry_canonical.starts_with(package_canonical) {
        return Err(AgentError::Other(
            "the installed engine bin entry escapes its package".to_string(),
        ));
    }
    Ok(if entry.is_absolute() {
        entry
    } else {
        std::env::current_dir()
            .map_err(|error| AgentError::Other(error.to_string()))?
            .join(entry)
    })
}

fn installed_version(root: &Path) -> Option<Result<String, AgentError>> {
    let runtime = root.join("engine").join("runtime");
    runtime
        .exists()
        .then(|| installed_version_at(&runtime).map_err(|error| AgentError::Other(error)))
}

fn installed_version_at(prefix: &Path) -> Result<String, String> {
    let package = prefix
        .join("node_modules")
        .join("@earendil-works")
        .join("pi-coding-agent")
        .join("package.json");
    let metadata: Value = serde_json::from_slice(
        &std::fs::read(&package)
            .map_err(|error| format!("the installed engine metadata is missing: {error}"))?,
    )
    .map_err(|error| format!("the installed engine metadata is invalid: {error}"))?;
    metadata
        .get("version")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "the installed engine version is missing".to_string())
}

async fn status_for(root: &Path, node_command: &[String]) -> Result<EngineStatus, AgentError> {
    let node = check_node(node_command).await;
    let runtime = root.join("engine").join("runtime");
    if !runtime.exists() {
        return Ok(EngineStatus {
            state: "missing".to_string(),
            required_version: PORTABLE_ENGINE_VERSION.to_string(),
            installed_version: None,
            node,
            error: None,
        });
    }
    match installed_version_at(&runtime) {
        Ok(version) if version != PORTABLE_ENGINE_VERSION => Ok(EngineStatus {
            state: "outdated".to_string(),
            required_version: PORTABLE_ENGINE_VERSION.to_string(),
            installed_version: Some(version),
            node,
            error: Some("an installed engine update is available".to_string()),
        }),
        Ok(version) => match verify_at(&runtime, node_command).await {
            Ok(_) => Ok(EngineStatus {
                state: "ready".to_string(),
                required_version: PORTABLE_ENGINE_VERSION.to_string(),
                installed_version: Some(version),
                node,
                error: None,
            }),
            Err(error) => Ok(EngineStatus {
                state: "failed".to_string(),
                required_version: PORTABLE_ENGINE_VERSION.to_string(),
                installed_version: Some(version),
                node,
                error: Some(neutral_install_error(&error.to_string())),
            }),
        },
        Err(error) => Ok(EngineStatus {
            state: "failed".to_string(),
            required_version: PORTABLE_ENGINE_VERSION.to_string(),
            installed_version: None,
            node,
            error: Some(neutral_install_error(&error)),
        }),
    }
}

fn remove_path(path: &Path) -> Result<(), AgentError> {
    if !path.exists() {
        return Ok(());
    }
    let result = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    result
        .map_err(|error| AgentError::Other(format!("could not remove {}: {error}", path.display())))
}

fn parse_version(value: &str) -> Option<(u32, u32, u32)> {
    let mut parts = value.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.split('-').next()?.parse().ok()?;
    (parts.next().is_none()).then_some((major, minor, patch))
}

fn install_node_options() -> String {
    let existing = std::env::var("NODE_OPTIONS").unwrap_or_default();
    if existing
        .split_whitespace()
        .any(|option| option == "--use-system-ca")
    {
        existing
    } else if existing.trim().is_empty() {
        "--use-system-ca".to_string()
    } else {
        format!("{} --use-system-ca", existing.trim())
    }
}

fn install_error_text(raw: &str, status: Option<std::process::ExitStatus>) -> String {
    let detail = if raw.trim().is_empty() {
        status
            .map(|status| format!("the engine installer exited with {status}"))
            .unwrap_or_else(|| "the engine installer failed".to_string())
    } else {
        raw.trim().to_string()
    };
    neutral_install_error(&detail)
}

fn neutral_install_error(text: &str) -> String {
    let package_replaced = text.replace(PACKAGE_NAME, "the engine");
    let mut output = String::with_capacity(package_replaced.len());
    let chars: Vec<char> = package_replaced.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let before_is_word =
            index > 0 && (chars[index - 1].is_alphanumeric() || chars[index - 1] == '-');
        let after_index = index + 2;
        let after_is_word = after_index < chars.len()
            && (chars[after_index].is_alphanumeric() || chars[after_index] == '-');
        if chars[index].eq_ignore_ascii_case(&'p')
            && index + 1 < chars.len()
            && chars[index + 1].eq_ignore_ascii_case(&'i')
            && !before_is_word
            && !after_is_word
        {
            output.push_str("the engine");
            index += 2;
        } else {
            output.push(chars[index]);
            index += 1;
        }
    }
    output
}

pub(crate) fn path_resolution(
    root: &Path,
    is_local: bool,
    configured: Option<&[String]>,
) -> Result<EngineLaunch, AgentError> {
    if let Some(command) = configured.filter(|command| !command.is_empty()) {
        return Ok(EngineLaunch {
            command: command.to_vec(),
            env: Vec::new(),
        });
    }
    if is_local && root.join("engine").join("runtime").exists() {
        let prefix = root.join("engine").join("runtime");
        if matches!(installed_version_at(&prefix), Ok(version) if version == PORTABLE_ENGINE_VERSION)
        {
            if let Ok(entry) = portable_entry_at(&prefix) {
                return Ok(EngineLaunch {
                    command: vec!["node".to_string(), entry.to_string_lossy().into_owned()],
                    env: vec![(
                        "PI_CODING_AGENT_DIR".to_string(),
                        root.join("engine")
                            .join("agent")
                            .to_string_lossy()
                            .into_owned(),
                    )],
                });
            }
        }
    }
    Ok(EngineLaunch {
        command: vec!["pi".to_string()],
        env: Vec::new(),
    })
}
