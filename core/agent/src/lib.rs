//! The tool's own agent interface. Nothing here knows about any engine.
//! An engine (Pi today) implements `Engine` and `Agent` in its own package.

mod process;
pub use process::{
    AgentProcessIdentity, AgentProcessLifecycle, AgentProcessOwner, EngineProcess, PreparedProcess,
    ProcessAttachment,
};

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedReceiver;

/// Everything an engine needs to start one agent session for one card.
#[derive(Debug, Clone, Default)]
pub struct AgentSpec {
    /// Program and leading arguments that start the engine, for example `["pi"]`.
    pub engine_command: Vec<String>,
    pub working_dir: PathBuf,
    pub session_id: String,
    pub session_dir: PathBuf,
    pub model: Option<String>,
    /// No value uses the engine defaults. An empty list disables tools; a non-empty list
    /// is an allowlist.
    pub tools: Option<Vec<String>>,
    /// The engine's reasoning effort, when the card has one.
    pub thinking: Option<String>,
    pub system_prompt_file: Option<PathBuf>,
    pub skill_dirs: Vec<PathBuf>,
    pub env: Vec<(String, String)>,
    /// Set when the card runs on another device. The engine builds its command as usual, then
    /// starts whatever this returns instead.
    pub wrapper: Option<Arc<dyn CommandWrapper>>,
    /// Set in debug mode. The engine shows it the command it starts and every record that
    /// passes between the tool and the engine.
    pub tap: Option<Arc<dyn AgentTap>>,
    pub process_owner: Option<AgentProcessOwner>,
    pub process_lifecycle: Option<Arc<dyn AgentProcessLifecycle>>,
}

/// What an `AgentTap` is being shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapKind {
    /// The command really started, once: `{"program", "args", "cwd", "env_names"}` as JSON.
    Launch,
    /// One command sent to the engine, in the engine's own format.
    ToEngine,
    /// One record received from the engine, in the engine's own format.
    FromEngine,
    /// How the process ended, once: `{"code", "stderr"}` as JSON.
    Exit,
}

/// Watches what passes between the tool and one engine process, for the debug log.
/// It is shown a record before the events made from that record are passed on.
pub trait AgentTap: Send + Sync + std::fmt::Debug {
    fn record(&self, kind: TapKind, text: &str);
}

/// Rewrites an engine's start command so that it runs on the card's device.
pub trait CommandWrapper: Send + Sync + std::fmt::Debug {
    /// Returns the program and arguments to start on this device. The working folder and the
    /// environment variables are for the card's device, so the result must carry them itself.
    fn wrap(
        &self,
        program: &str,
        args: &[String],
        cwd: &str,
        env: &[(String, String)],
    ) -> Result<(String, Vec<String>), String>;
}

/// What an agent session reports, in the tool's own terms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    RunStarted,
    UserMessage {
        text: String,
    },
    TextDelta {
        text: String,
    },
    ThinkingDelta {
        text: String,
    },
    /// A finished assistant reply. `text` is the whole reply.
    AssistantMessage {
        text: String,
    },
    ToolStarted {
        call_id: String,
        name: String,
        args: Value,
    },
    ToolOutput {
        call_id: String,
        text: String,
    },
    ToolFinished {
        call_id: String,
        is_error: bool,
        text: String,
        duration_ms: Option<u64>,
    },
    /// Tokens and cost of one finished assistant reply. Add these up for a session total.
    Usage {
        input_tokens: u64,
        output_tokens: u64,
        cost: f64,
    },
    /// The model call of this run failed. `text` is what the provider said, word for word.
    /// The agent itself is fine: the run still settles, and the next message starts a new one.
    ModelError {
        text: String,
    },
    /// The agent will do nothing more until it is sent another message.
    RunSettled {
        aborted: bool,
    },
    Notice {
        text: String,
    },
    ProcessTrackingFailed {
        text: String,
    },
    /// The engine process ended. Always the last event.
    Exited {
        code: Option<i32>,
        detail: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub provider: String,
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AgentError {
    #[error("invalid agent spec: {0}")]
    Invalid(String),
    #[error("could not start the agent: {0}")]
    StartFailed(String),
    #[error("the agent refused: {0}")]
    Rejected(String),
    #[error("the agent did not answer in time")]
    Timeout,
    #[error("the agent session has ended")]
    Ended,
    #[error("invalid provider request: {0}")]
    ProviderInvalid(String),
    #[error("provider not found: {0}")]
    ProviderNotFound(String),
    #[error("provider administration unavailable: {0}")]
    ProviderUnavailable(String),
    #[error("gateway refused the credential: {0}")]
    ProviderRefused(String),
    #[error("provider storage failed: {0}")]
    ProviderStorage(String),
    #[error("{0}")]
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeStatus {
    pub ok: bool,
    pub version: Option<String>,
    pub minimum: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineStatus {
    pub state: String,
    pub required_version: String,
    pub installed_version: Option<String>,
    pub node: NodeStatus,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInstallResult {
    pub status: EngineStatus,
}

#[async_trait]
pub trait EngineAdministration: Send + Sync {
    async fn status(&self) -> Result<EngineStatus, AgentError>;
    async fn install(&self) -> Result<EngineInstallResult, AgentError>;
    async fn remove(&self) -> Result<(), AgentError>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub signed_in: bool,
    pub address: Option<String>,
    pub model_count: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewaySpec {
    pub name: String,
    pub address: String,
    pub token: String,
}

#[async_trait]
pub trait ProviderAdministration: Send + Sync {
    async fn list(&self) -> Result<Vec<ProviderStatus>, AgentError>;
    async fn save_token(&self, id: &str, token: &str) -> Result<ProviderStatus, AgentError>;
    async fn remove_token(&self, id: &str) -> Result<(), AgentError>;
    async fn create_gateway(&self, spec: GatewaySpec) -> Result<ProviderStatus, AgentError>;
    async fn update_gateway(
        &self,
        id: &str,
        spec: GatewaySpec,
    ) -> Result<ProviderStatus, AgentError>;
    async fn refresh_gateway(&self, id: &str) -> Result<ProviderStatus, AgentError>;
    async fn remove_gateway(&self, id: &str) -> Result<(), AgentError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineLaunch {
    pub command: Vec<String>,
    pub env: Vec<(String, String)>,
}

pub trait EngineLaunchResolver: Send + Sync {
    fn resolve_launch(
        &self,
        root: &Path,
        is_local: bool,
        configured_command: Option<&[String]>,
    ) -> Result<EngineLaunch, AgentError>;
}

/// One running agent session.
#[async_trait]
pub trait Agent: Send + Sync {
    /// Gives the agent a message. Starts a run when idle; when a run is in
    /// progress the message is queued and handled after it.
    async fn send(&self, text: &str) -> Result<(), AgentError>;
    /// Stops the run in progress, if any.
    async fn abort(&self) -> Result<(), AgentError>;
    async fn models(&self) -> Result<Vec<ModelInfo>, AgentError>;
    async fn set_model(&self, provider: &str, id: &str) -> Result<(), AgentError>;
    /// Changes the agent's reasoning effort for later model calls.
    async fn set_thinking(&self, level: &str) -> Result<(), AgentError>;
    /// Ends the session. Returns the exit code, or none if it had to be killed.
    async fn stop(self: Box<Self>, grace: Duration) -> Option<i32>;
}

/// A kind of agent that can be started. One implementation per engine.
#[async_trait]
pub trait Engine: Send + Sync {
    fn name(&self) -> &'static str;
    async fn start(
        &self,
        spec: AgentSpec,
    ) -> Result<(Box<dyn Agent>, UnboundedReceiver<AgentEvent>), AgentError>;
}

/// Global human-in-the-loop approval policy for agent actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalMode {
    /// Every action runs without asking.
    Auto,
    /// Low-risk reads run automatically; risky actions wait for confirmation.
    #[default]
    Assisted,
    /// Every action waits for human confirmation.
    Manual,
}

/// Risk level attached to an approval request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalRisk {
    Low,
    High,
}

/// Engine-neutral request asking the human to approve or reject an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub project: String,
    pub card: String,
    pub action: String,
    /// Pattern matched when the user chooses `allow_similar` (e.g. tool name or command prefix).
    pub pattern: String,
    pub risk: ApprovalRisk,
    pub preview: Option<String>,
}

/// Human decision returned to the waiting engine/runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum ApprovalDecision {
    Allow,
    AllowSimilar,
    Reject { reason: Option<String> },
}
