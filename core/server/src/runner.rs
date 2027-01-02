use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aic_agent::{ApprovalDecision, ApprovalRequest, ApprovalRisk};
use aic_host::{
    Host, HostCommand, HostCommandEvent, HostCommandRequest, HostError, HostProcess, LocalHost, Os,
    OutputStream, SshHost, SshTarget,
};
use aic_store::{CardKind, Store};
use aic_tasks::{
    AttemptFailure, AttemptResult, Task, TaskKind, TaskMutation, TaskQuery, TaskStore,
};
use futures_util::StreamExt;
use serde_json::json;

use crate::runtime::RuntimeError;
use crate::task_runtime::TaskRuntime;

const RUNNER_TAIL_BYTES: usize = 16 * 1024;
const STOPPED: &str = "stopped by you";

struct ActiveRunner {
    card: String,
    attempt_no: u64,
    process_id: Option<String>,
    host: Option<Arc<dyn Host>>,
    stopped: bool,
}

fn runners() -> &'static Mutex<HashMap<(String, String), ActiveRunner>> {
    static RUNNERS: std::sync::OnceLock<Mutex<HashMap<(String, String), ActiveRunner>>> =
        std::sync::OnceLock::new();
    RUNNERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn tail_append(tail: &mut Vec<u8>, text: &str) {
    tail.extend_from_slice(text.as_bytes());
    if tail.len() > RUNNER_TAIL_BYTES {
        let start = tail.len() - RUNNER_TAIL_BYTES;
        tail.drain(..start);
    }
}

impl TaskRuntime {
    pub async fn start_runner(&self, task: Task) -> Result<(), RuntimeError> {
        if task.kind != TaskKind::Command {
            return Err(RuntimeError::Invalid(
                "AI tasks cannot run in a runner".to_string(),
            ));
        }
        if task.details.contains("aic-question") || task.details.contains("aic_question") {
            return Err(RuntimeError::Invalid(
                "question-bearing tasks cannot run in a runner".to_string(),
            ));
        }
        let command = task
            .command
            .clone()
            .ok_or_else(|| RuntimeError::Invalid("runner task has no command".to_string()))?;
        if command.line.is_some() == command.script.is_some() {
            return Err(RuntimeError::Invalid(
                "runner commands require exactly one of line or script".to_string(),
            ));
        }
        if command.timeout_seconds == Some(0) {
            return Err(RuntimeError::Invalid(
                "runner timeout must be positive".to_string(),
            ));
        }

        let (project, card_id) = find_project_and_card(self, &task).await?;
        let project_data = self
            .store_ref()
            .load_project(&project)
            .map_err(|error| RuntimeError::Store(error.to_string()))?;
        let card = project_data
            .cards
            .iter()
            .find(|candidate| candidate.id == card_id)
            .cloned()
            .ok_or_else(|| RuntimeError::NotFound(card_id.clone()))?;
        if card.kind != CardKind::Runner {
            return Err(RuntimeError::Invalid(format!(
                "card {} is not a runner",
                card.id
            )));
        }

        {
            let mut map = runners().lock().unwrap_or_else(|error| error.into_inner());
            if map
                .keys()
                .any(|(existing_project, _)| existing_project == &project)
                && map
                    .values()
                    .any(|entry| entry.card == card.id && entry.attempt_no > 0)
            {
                return Err(RuntimeError::Limit(format!(
                    "runner card {} already has one running task",
                    card.id
                )));
            }
            map.insert(
                (project.clone(), task.id.clone()),
                ActiveRunner {
                    card: card.id.clone(),
                    attempt_no: task.attempt_no,
                    process_id: None,
                    host: None,
                    stopped: false,
                },
            );
        }

        let store = self.task_store(&project).await?;
        if task.source != aic_tasks::TaskSource::Page {
            if let Err(error) = store.apply(TaskMutation::WaitForApproval {
                task_id: task.id.clone(),
                attempt_no: task.attempt_no,
            }) {
                runners()
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .remove(&(project.clone(), task.id.clone()));
                return Err(RuntimeError::Store(format!("{error:?}")));
            }
            self.runtime_ref().publish_task_event(
                &project,
                &card.id,
                json!({
                    "type": "runner_waiting",
                    "source": "runner",
                    "task_id": task.id,
                    "waiting_detail": "waiting for approval"
                }),
            );
        }

        let approval = if task.source == aic_tasks::TaskSource::Page {
            ApprovalDecision::Allow
        } else {
            self.request_runner_approval(&task).await?
        };

        if !runner_attempt_is_current(&project, &task.id, task.attempt_no) {
            return Err(RuntimeError::Invalid(
                "runner approval belongs to a stale task attempt".to_string(),
            ));
        }

        match approval {
            ApprovalDecision::Reject { reason } => {
                let error = reason
                    .filter(|text| !text.trim().is_empty())
                    .unwrap_or_else(|| "approval rejected".to_string());
                let _ = store.apply(TaskMutation::FailAttempt(AttemptFailure {
                    task_id: task.id.clone(),
                    attempt_no: Some(task.attempt_no),
                    error: error.clone(),
                }));
                runners()
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .remove(&(project.clone(), task.id.clone()));
                self.runtime_ref().publish_task_event(
                    &project,
                    &card.id,
                    json!({
                        "type": "runner_finished",
                        "source": "runner",
                        "task_id": task.id,
                        "exit_code": null,
                        "timed_out": false,
                        "stopped": false,
                        "duration_ms": 0,
                        "output_tail": ""
                    }),
                );
                return Ok(());
            }
            ApprovalDecision::Allow | ApprovalDecision::AllowSimilar => {}
        }

        if task.source != aic_tasks::TaskSource::Page {
            if let Err(error) = store.apply(TaskMutation::ApprovalGranted {
                task_id: task.id.clone(),
                attempt_no: task.attempt_no,
            }) {
                runners()
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .remove(&(project.clone(), task.id.clone()));
                return Err(RuntimeError::Store(format!("{error:?}")));
            }
        }

        let host = resolve_runner_host(self.store_ref(), &project_data, &card).await?;
        let root = resolve_runner_root(&host, self.store_ref(), &project, &card).await?;
        let host_command = resolve_host_command(
            &host,
            self.store_ref(),
            &command,
            &card,
            &root,
            &project,
            &project_data,
        )
        .await?;
        let timeout = command.timeout_seconds.map(Duration::from_secs);
        let process = host
            .spawn(HostCommandRequest {
                command: host_command,
                working_dir: root,
                timeout,
            })
            .await;

        let process = match process {
            Ok(process) => process,
            Err(error) => {
                let text = host_start_error(error);
                let _ = store.apply(TaskMutation::FailAttempt(AttemptFailure {
                    task_id: task.id.clone(),
                    attempt_no: Some(task.attempt_no),
                    error: text.clone(),
                }));
                runners()
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .remove(&(project.clone(), task.id.clone()));
                return Ok(());
            }
        };

        let process_id = process.id.clone();
        if let Ok(mut map) = runners().lock() {
            if let Some(active) = map.get_mut(&(project.clone(), task.id.clone())) {
                active.process_id = Some(process_id.clone());
                active.host = Some(host);
            }
        }

        let runtime = self.runtime_ref().clone();
        let store = store.clone();
        tokio::spawn(pump_runner_process(
            runtime,
            store,
            project,
            card.id,
            task.id,
            task.attempt_no,
            process,
        ));
        Ok(())
    }

    pub async fn stop_runner(&self, task_id: &str) -> Result<Task, RuntimeError> {
        let (project, task) = find_project_and_task(self, task_id).await?;
        let (host, process_id) = runners()
            .lock()
            .ok()
            .and_then(|map| {
                map.get(&(project.clone(), task_id.to_string()))
                    .and_then(|entry| Some((entry.host.clone(), entry.process_id.clone())))
            })
            .unwrap_or((None, None));
        if let Ok(mut map) = runners().lock() {
            if let Some(entry) = map.get_mut(&(project.clone(), task_id.to_string())) {
                entry.stopped = true;
            }
            map.remove(&(project.clone(), task_id.to_string()));
        }
        if let (Some(host), Some(process_id)) = (host, process_id) {
            let _ = host.stop_process(&process_id).await;
        }

        self.runtime_ref()
            .approvals()
            .cancel_for_card(&project, task.card_id.as_deref().unwrap_or_default());

        let store = self.task_store(&project).await?;
        let stopped = store.apply(TaskMutation::FailAttempt(AttemptFailure {
            task_id: task_id.to_string(),
            attempt_no: Some(task.attempt_no),
            error: STOPPED.to_string(),
        }));
        let result = match stopped {
            Ok(aic_tasks::TaskEvent::TasksChanged { tasks }) => tasks
                .into_iter()
                .find(|saved| saved.id == task_id)
                .ok_or_else(|| RuntimeError::NotFound(task_id.to_string())),
            Ok(_) => Err(RuntimeError::Store(
                "unexpected task mutation result".to_string(),
            )),
            Err(error) => Err(RuntimeError::Store(format!("{error:?}"))),
        }?;

        self.runtime_ref().publish_task_event(
            &project,
            task.card_id.as_deref().unwrap_or("runner"),
            json!({
                "type": "runner_finished",
                "source": "runner",
                "task_id": task_id,
                "exit_code": null,
                "timed_out": false,
                "stopped": true,
                "duration_ms": 0,
                "output_tail": ""
            }),
        );
        Ok(result)
    }

    pub async fn request_runner_approval(
        &self,
        task: &Task,
    ) -> Result<ApprovalDecision, RuntimeError> {
        if task.source == aic_tasks::TaskSource::Page {
            return Ok(ApprovalDecision::Allow);
        }
        let (project, card) = find_project_and_card(self, task).await?;
        let line_or_script = task.command.as_ref().and_then(|command| {
            command.line.clone().or_else(|| {
                command
                    .script
                    .as_ref()
                    .map(|script| format!("script:{script}"))
            })
        });
        let pattern = line_or_script
            .clone()
            .unwrap_or_else(|| "runner:unknown".to_string());
        let preview = line_or_script;
        let gate = self.runtime_ref().approvals();
        let (_, rx) = gate.enqueue_runner(
            ApprovalRequest {
                project,
                card,
                action: "run a command task".to_string(),
                pattern,
                risk: ApprovalRisk::High,
                preview,
            },
            task.id.clone(),
            task.attempt_no,
        );
        Ok(rx.await.unwrap_or(ApprovalDecision::Reject {
            reason: Some("approval channel closed".to_string()),
        }))
    }
}

async fn pump_runner_process(
    runtime: Arc<crate::runtime::Runtime>,
    store: Arc<dyn TaskStore>,
    project: String,
    card: String,
    task_id: String,
    attempt_no: u64,
    mut process: HostProcess,
) {
    let mut tail = Vec::new();
    let mut finished = None;

    while let Some(event) = process.events.next().await {
        if !runner_attempt_is_current(&project, &task_id, attempt_no) {
            continue;
        }
        match event {
            HostCommandEvent::Output { stream, text } => {
                tail_append(&mut tail, &text);
                runtime.publish_task_event(
                    &project,
                    &card,
                    json!({
                        "type": "runner_output",
                        "source": "runner",
                        "task_id": task_id,
                        "stream": match stream {
                            OutputStream::Stdout => "stdout",
                            OutputStream::Stderr => "stderr",
                        },
                        "text": text
                    }),
                );
            }
            HostCommandEvent::Finished(result) => {
                finished = Some(result);
                break;
            }
        }
    }

    let Some(result) = finished else {
        return;
    };
    if !runner_attempt_is_current(&project, &task_id, attempt_no) {
        return;
    }
    let stopped = runner_was_stopped(&project, &task_id);
    let tail_text = String::from_utf8_lossy(&tail).into_owned();
    if stopped {
        return;
    }
    let success = result.exit_code == Some(0) && !result.timed_out;
    if success {
        let _ = store.apply(TaskMutation::FinishAttempt(AttemptResult {
            task_id: task_id.clone(),
            attempt_no,
            result: Some(tail_text.clone()),
        }));
    } else {
        let status = if result.timed_out {
            "command timed out".to_string()
        } else if let Some(code) = result.exit_code {
            format!("command exited with status {code}")
        } else {
            "command failed".to_string()
        };
        let _ = store.apply(TaskMutation::FailAttempt(AttemptFailure {
            task_id: task_id.clone(),
            attempt_no: Some(attempt_no),
            error: if tail_text.is_empty() {
                status
            } else {
                format!("{status}\n{}", tail_text)
            },
        }));
    }

    runners()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(&(project.clone(), task_id.clone()));
    runtime.publish_task_event(
        &project,
        &card,
        json!({
            "type": "runner_finished",
            "source": "runner",
            "task_id": task_id,
            "exit_code": result.exit_code,
            "timed_out": result.timed_out,
            "stopped": false,
            "duration_ms": result.duration_ms,
            "output_tail": tail_text
        }),
    );
}

fn runner_attempt_is_current(project: &str, task_id: &str, attempt_no: u64) -> bool {
    runners()
        .lock()
        .map(|map| {
            map.get(&(project.to_string(), task_id.to_string()))
                .is_some_and(|entry| entry.attempt_no == attempt_no)
        })
        .unwrap_or(false)
}

fn runner_was_stopped(project: &str, task_id: &str) -> bool {
    runners()
        .lock()
        .map(|map| {
            map.get(&(project.to_string(), task_id.to_string()))
                .is_some_and(|entry| entry.stopped)
        })
        .unwrap_or(false)
}

async fn find_project_and_card(
    runtime: &TaskRuntime,
    task: &Task,
) -> Result<(String, String), RuntimeError> {
    for project in runtime.open_projects() {
        let store = match runtime.task_store(&project).await {
            Ok(store) => store,
            Err(_) => continue,
        };
        if let Ok(aic_tasks::TaskPage::Task(saved)) = store.query(TaskQuery::Task {
            id: task.id.clone(),
        }) {
            if saved.attempt_no == task.attempt_no {
                let card = saved
                    .card_id
                    .clone()
                    .or(saved.target.clone())
                    .ok_or_else(|| {
                        RuntimeError::Invalid("runner task has no target card".to_string())
                    })?;
                return Ok((project, card));
            }
        }
    }
    let card = task
        .card_id
        .clone()
        .or(task.target.clone())
        .ok_or_else(|| RuntimeError::Invalid("runner task has no target card".to_string()))?;
    Err(RuntimeError::NotFound(format!(
        "task {} in runner card {}",
        task.id, card
    )))
}

async fn find_project_and_task(
    runtime: &TaskRuntime,
    task_id: &str,
) -> Result<(String, Task), RuntimeError> {
    for project in runtime.open_projects() {
        if let Ok(store) = runtime.task_store(&project).await {
            if let Ok(aic_tasks::TaskPage::Task(task)) = store.query(TaskQuery::Task {
                id: task_id.to_string(),
            }) {
                return Ok((project, task));
            }
        }
    }
    Err(RuntimeError::NotFound(task_id.to_string()))
}

async fn resolve_runner_host(
    _store: &Arc<Store>,
    project: &aic_store::Project,
    card: &aic_store::Card,
) -> Result<Arc<dyn Host>, RuntimeError> {
    if card.device == "local" {
        return Ok(Arc::new(LocalHost));
    }
    let device = project
        .devices
        .iter()
        .find(|saved| saved.id == card.device)
        .ok_or_else(|| RuntimeError::NotFound(format!("device {}", card.device)))?;
    let os = Os::parse(&device.os).map_err(|error| RuntimeError::NotFound(error.to_string()))?;
    Ok(Arc::new(SshHost {
        target: SshTarget {
            host: device.host.clone(),
            os,
        },
    }))
}

async fn resolve_runner_root(
    host: &Arc<dyn Host>,
    store: &Arc<Store>,
    project: &str,
    card: &aic_store::Card,
) -> Result<String, RuntimeError> {
    if card.device == "local" {
        let project_data = store
            .load_project(project)
            .map_err(|error| RuntimeError::Store(error.to_string()))?;
        let root = card
            .working_dir
            .clone()
            .or(project_data.working_dir)
            .unwrap_or_else(|| store.project_dir(project).join("work"));
        return Ok(root.to_string_lossy().into_owned());
    }
    let home = host
        .home()
        .await
        .map_err(|error| RuntimeError::Agent(error.to_string()))?;
    let project_data = store
        .load_project(project)
        .map_err(|error| RuntimeError::Store(error.to_string()))?;
    let remote_project = host.join(&home, &[".aic", "projects", project]);
    let root = card
        .working_dir
        .clone()
        .or(project_data.working_dir)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| host.join(&remote_project, &["work"]));
    Ok(root)
}

async fn resolve_host_command(
    host: &Arc<dyn Host>,
    store: &Arc<Store>,
    task_command: &aic_tasks::TaskCommand,
    card: &aic_store::Card,
    _root: &str,
    project: &str,
    project_data: &aic_store::Project,
) -> Result<HostCommand, RuntimeError> {
    let cwd = task_command.working_dir.as_deref();
    let command = if let Some(line) = task_command.line.as_ref() {
        match card.device {
            _ if card.device == "local" => {
                if cfg!(windows) {
                    HostCommand {
                        program: "cmd".to_string(),
                        args: vec!["/D".into(), "/S".into(), "/C".into(), line.clone()],
                        cwd: cwd.map(ToString::to_string),
                        env: Vec::new(),
                    }
                } else {
                    HostCommand {
                        program: "sh".to_string(),
                        args: vec!["-c".into(), line.clone()],
                        cwd: cwd.map(ToString::to_string),
                        env: Vec::new(),
                    }
                }
            }
            _ => {
                let os = project_data
                    .devices
                    .iter()
                    .find(|device| device.id == card.device)
                    .and_then(|device| Os::parse(&device.os).ok())
                    .unwrap_or(Os::Linux);
                if os == Os::Windows {
                    HostCommand {
                        program: "cmd".to_string(),
                        args: vec!["/D".into(), "/S".into(), "/C".into(), line.clone()],
                        cwd: cwd.map(ToString::to_string),
                        env: Vec::new(),
                    }
                } else {
                    HostCommand {
                        program: "sh".to_string(),
                        args: vec!["-c".into(), line.clone()],
                        cwd: cwd.map(ToString::to_string),
                        env: Vec::new(),
                    }
                }
            }
        }
    } else if let Some(script) = task_command.script.as_ref() {
        if card.device == "local" {
            let scripts = store
                .list_scripts(project, &card.id)
                .map_err(|error| RuntimeError::Invalid(error.to_string()))?;
            let saved = scripts
                .into_iter()
                .find(|saved| saved.name.eq_ignore_ascii_case(script))
                .ok_or_else(|| {
                    RuntimeError::Invalid(format!("unknown saved runner script '{}'", script))
                })?;
            let cwd = saved.path.to_string_lossy().into_owned();
            if cfg!(windows) {
                HostCommand {
                    program: "cmd".to_string(),
                    args: vec!["/D".into(), "/S".into(), "/C".into(), "SKILL.md".into()],
                    cwd: Some(cwd),
                    env: Vec::new(),
                }
            } else {
                HostCommand {
                    program: "sh".to_string(),
                    args: vec!["SKILL.md".into()],
                    cwd: Some(cwd),
                    env: Vec::new(),
                }
            }
        } else {
            return Err(RuntimeError::Invalid(format!(
                "saved runner script '{}' requires remote script resolution",
                script
            )));
        }
    } else {
        return Err(RuntimeError::Invalid(
            "runner task has no command".to_string(),
        ));
    };
    let _ = host;
    Ok(command)
}

fn host_start_error(error: HostError) -> String {
    match error {
        HostError::Unsafe(text) => format!("cannot start command safely: {text}"),
        HostError::Failed(text) => text,
        HostError::Io(text) => text,
    }
}
