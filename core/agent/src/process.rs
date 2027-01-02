#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProcessOwner {
    pub project_id: String,
    pub card_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentProcessIdentity {
    pub pid: u32,
    pub started_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineProcess {
    pub identity: AgentProcessIdentity,
    pub owner: AgentProcessOwner,
    pub tracking: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessAttachment {
    pub engine: EngineProcess,
    pub tracking_error: Option<String>,
}

pub struct PreparedProcess(pub Box<dyn std::any::Any + Send + 'static>);

#[async_trait::async_trait]
pub trait AgentProcessLifecycle: Send + Sync + std::fmt::Debug {
    fn prepare(&self, command: &mut tokio::process::Command) -> PreparedProcess;
    fn attach(
        &self,
        child: &tokio::process::Child,
        prepared: PreparedProcess,
        owner: AgentProcessOwner,
    ) -> ProcessAttachment;
    fn engine_ended(&self, engine: &EngineProcess);
    async fn force_stop_tree(&self, engine: &EngineProcess) -> Result<(), String>;
}
