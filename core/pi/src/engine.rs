use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use aic_agent::{
    Agent, AgentError, AgentEvent, AgentSpec, AgentTap, Engine, EngineLaunch, EngineLaunchResolver,
    ModelInfo, TapKind,
};
use async_trait::async_trait;
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{build_command, LaunchCommand, PiError, PiSession, SessionSpec, Translator};

const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);

/// Pi as an engine behind the tool's agent interface.
pub struct PiEngine;

impl EngineLaunchResolver for PiEngine {
    fn resolve_launch(
        &self,
        root: &Path,
        is_local: bool,
        configured_command: Option<&[String]>,
    ) -> Result<EngineLaunch, AgentError> {
        crate::install::path_resolution(root, is_local, configured_command)
    }
}

#[async_trait]
impl Engine for PiEngine {
    fn name(&self) -> &'static str {
        "pi"
    }

    async fn start(
        &self,
        spec: AgentSpec,
    ) -> Result<(Box<dyn Agent>, UnboundedReceiver<AgentEvent>), AgentError> {
        let AgentSpec {
            engine_command,
            working_dir,
            session_id,
            session_dir,
            model,
            tools,
            thinking,
            system_prompt_file,
            skill_dirs,
            env,
            wrapper,
            tap,
            process_owner,
            process_lifecycle,
        } = spec;

        let session_spec = SessionSpec {
            pi_command: engine_command,
            working_dir,
            session_id,
            session_dir,
            model,
            tools,
            thinking,
            system_prompt_file,
            skill_dirs,
            env,
        };
        let mut command = build_command(&session_spec).map_err(|error| map_error(error))?;
        let remote = wrapper.is_some();
        if let Some(wrapper) = wrapper {
            let (program, args) = wrapper
                .wrap(
                    &command.program,
                    &command.args,
                    &command.cwd.to_string_lossy(),
                    &command.env,
                )
                .map_err(AgentError::Invalid)?;
            command = LaunchCommand {
                program,
                args,
                cwd: PathBuf::from("."),
                env: Vec::new(),
            };
        }

        if let Some(tap) = &tap {
            let env_names: Vec<&str> = session_spec
                .env
                .iter()
                .map(|(name, _)| name.as_str())
                .collect();
            let launch = json!({
                "program": command.program,
                "args": command.args,
                "cwd": command.cwd,
                "env_names": env_names,
            });
            tap.record(TapKind::Launch, &launch.to_string());
        }

        let (process_owner, process_lifecycle) = if remote {
            (None, None)
        } else {
            (process_owner, process_lifecycle)
        };
        let (session, mut session_events) =
            PiSession::start(command, process_owner, process_lifecycle)
                .await
                .map_err(map_error)?;
        let (events_tx, events_rx) = tokio::sync::mpsc::unbounded_channel();
        let forwarding_tap = tap.clone();
        tokio::spawn(async move {
            let mut translator = Translator::new();
            while let Some(session_event) = session_events.recv().await {
                if let Some(tap) = &forwarding_tap {
                    match &session_event.kind {
                        crate::EventKind::Pi(record) => {
                            tap.record(TapKind::FromEngine, &record.to_string());
                        }
                        crate::EventKind::BadRecord(text) => {
                            tap.record(TapKind::FromEngine, text);
                        }
                        crate::EventKind::ProcessTrackingFailed { .. } => {}
                        crate::EventKind::Exited { code, stderr_tail } => {
                            let exit = json!({"code": code, "stderr": stderr_tail});
                            tap.record(TapKind::Exit, &exit.to_string());
                        }
                    }
                }
                let events = translator.translate(&session_event.kind);
                let exited = events
                    .iter()
                    .any(|event| matches!(event, AgentEvent::Exited { .. }));
                for event in events {
                    if events_tx.send(event).is_err() {
                        if forwarding_tap.is_none() {
                            return;
                        }
                    }
                }
                if exited {
                    break;
                }
            }
        });

        Ok((Box::new(PiAgent { session, tap }), events_rx))
    }
}

struct PiAgent {
    session: PiSession,
    tap: Option<Arc<dyn AgentTap>>,
}

#[async_trait]
impl Agent for PiAgent {
    async fn send(&self, text: &str) -> Result<(), AgentError> {
        self.send_command(json!({
            "type": "prompt",
            "message": text,
            "streamingBehavior": "followUp",
        }))
        .await
    }

    async fn abort(&self) -> Result<(), AgentError> {
        let _ = self.send_command(json!({"type": "clear_queue"})).await;
        self.send_command(json!({"type": "abort"})).await
    }

    async fn models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        let data = self
            .send_value(json!({"type": "get_available_models"}))
            .await?
            .ok_or_else(|| AgentError::Other("The engine returned no model list".to_string()))?;
        let models = data
            .get("models")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                AgentError::Other("The engine returned an invalid model list".to_string())
            })?;

        Ok(models
            .iter()
            .filter_map(|model| {
                let provider = model.get("provider").and_then(Value::as_str)?;
                let id = model.get("id").and_then(Value::as_str)?;
                let name = model.get("name").and_then(Value::as_str).unwrap_or(id);
                Some(ModelInfo {
                    provider: provider.to_string(),
                    id: id.to_string(),
                    name: name.to_string(),
                })
            })
            .collect())
    }

    async fn set_model(&self, provider: &str, id: &str) -> Result<(), AgentError> {
        self.send_command(json!({
            "type": "set_model",
            "provider": provider,
            "modelId": id,
        }))
        .await
    }

    async fn set_thinking(&self, level: &str) -> Result<(), AgentError> {
        self.send_command(json!({
            "type": "set_thinking_level",
            "level": level,
        }))
        .await
    }

    async fn stop(self: Box<Self>, grace: Duration) -> Option<i32> {
        self.session.stop(grace).await.ok().flatten()
    }
}

impl PiAgent {
    async fn send_value(&self, command: Value) -> Result<Option<Value>, AgentError> {
        if let Some(tap) = &self.tap {
            tap.record(TapKind::ToEngine, &command.to_string());
        }
        self.session
            .send(command, RESPONSE_TIMEOUT)
            .await
            .map_err(map_error)
    }

    async fn send_command(&self, command: Value) -> Result<(), AgentError> {
        self.send_value(command).await.map(|_| ())
    }
}

fn map_error(error: PiError) -> AgentError {
    match error {
        PiError::InvalidSpec(message) => AgentError::Invalid(message),
        PiError::StartFailed(message) => AgentError::StartFailed(message),
        PiError::CommandRejected(message) => AgentError::Rejected(message),
        PiError::Timeout => AgentError::Timeout,
        PiError::SessionEnded => AgentError::Ended,
        PiError::Io(message) => AgentError::Other(message),
    }
}
