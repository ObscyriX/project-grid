use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use aic_agent::{
    AgentProcessIdentity, AgentProcessLifecycle, AgentProcessOwner, EngineProcess, PreparedProcess,
    ProcessAttachment,
};
use async_trait::async_trait;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessKind {
    Engine,
    Background,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcessError {
    #[error("process is gone")]
    Gone,
    #[error("process is not tracked")]
    Untracked,
    #[error("{0}")]
    Failed(String),
    #[error("{remaining} matching processes could not be ended")]
    StillRunning { remaining: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSnapshot {
    pub kind: ProcessKind,
    pub id: String,
    pub owner: AgentProcessOwner,
    pub members: Vec<AgentProcessIdentity>,
    pub tracking: bool,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessStopAction {
    Stop,
    Gone,
    NotOurs,
}

pub fn process_stop_action(
    stored: AgentProcessIdentity,
    observed: Option<AgentProcessIdentity>,
) -> ProcessStopAction {
    match observed {
        None => ProcessStopAction::Gone,
        Some(current) if current == stored => ProcessStopAction::Stop,
        Some(_) => ProcessStopAction::NotOurs,
    }
}

#[async_trait]
pub trait ProcessRegistry: Send + Sync {
    fn command_started(&self, owner: &AgentProcessOwner, command_id: &str, at_ms: u64);
    fn command_finished(&self, owner: &AgentProcessOwner, command_id: &str, at_ms: u64);
    fn snapshot(&self) -> Result<Vec<ProcessSnapshot>, ProcessError>;
    async fn stop_background(&self, id: &str) -> Result<(), ProcessError>;
}

pub struct SystemProcessTracker {
    state: Mutex<RegistryState>,
    scan: Mutex<()>,
}

impl std::fmt::Debug for SystemProcessTracker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SystemProcessTracker")
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
struct RegistryState {
    engines: HashMap<(u32, u64), EngineState>,
    windows: Vec<CommandWindow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ProcessKey {
    pid: u32,
    started_ms: u64,
}

impl From<AgentProcessIdentity> for ProcessKey {
    fn from(identity: AgentProcessIdentity) -> Self {
        Self {
            pid: identity.pid,
            started_ms: identity.started_ms,
        }
    }
}

#[derive(Debug, Clone)]
struct Node {
    identity: AgentProcessIdentity,
    parent: Option<ProcessKey>,
    live: bool,
    background: Option<String>,
    name: String,
}

#[derive(Debug, Clone)]
struct EngineState {
    engine: EngineProcess,
    resource: Option<NativeResource>,
    ended: bool,
    nodes: HashMap<ProcessKey, Node>,
}

#[derive(Debug, Clone)]
struct CommandWindow {
    owner: AgentProcessOwner,
    command_id: String,
    started_ms: u64,
    finished_ms: Option<u64>,
}

impl CommandWindow {
    fn contains(&self, at_ms: u64) -> bool {
        self.started_ms <= at_ms
            && self
                .finished_ms
                .map(|finished| at_ms <= finished)
                .unwrap_or(true)
    }
}

impl SystemProcessTracker {
    pub fn new() -> Result<Self, ProcessError> {
        Ok(Self {
            state: Mutex::new(RegistryState::default()),
            scan: Mutex::new(()),
        })
    }

    fn scan_all(&self) -> Result<(), ProcessError> {
        self.scan_selected(None)
    }

    fn scan_one(&self, key: (u32, u64)) -> Result<(), ProcessError> {
        self.scan_selected(Some(key))
    }

    fn scan_selected(&self, only: Option<(u32, u64)>) -> Result<(), ProcessError> {
        let _scan = self
            .scan
            .lock()
            .map_err(|_| ProcessError::Failed("process scan lock is poisoned".into()))?;
        let (engines, windows) = {
            let state = self.lock()?;
            let engines = state
                .engines
                .iter()
                .filter(|(key, _)| only.is_none_or(|wanted| wanted == **key))
                .map(|(_, engine)| engine.clone())
                .collect::<Vec<_>>();
            (engines, state.windows.clone())
        };
        let mut scans = Vec::new();
        for mut engine in engines {
            if engine.resource.is_none() || scan_engine(&mut engine, &windows).is_ok() {
                self.classify_engine(&mut engine, &windows);
                scans.push(engine);
            }
        }
        let mut state = self.lock()?;
        for scanned in scans {
            let key = (
                scanned.engine.identity.pid,
                scanned.engine.identity.started_ms,
            );
            if let Some(current) = state.engines.get_mut(&key) {
                merge_nodes(current, scanned.nodes);
            }
        }
        prune_windows(&mut state);
        Ok(())
    }

    fn classify_engine(&self, engine: &mut EngineState, windows: &[CommandWindow]) {
        let mut keys = engine.nodes.keys().cloned().collect::<Vec<_>>();
        keys.sort_by_key(|key| (key.started_ms, key.pid));

        for key in keys {
            let Some(node) = engine.nodes.get(&key).cloned() else {
                continue;
            };
            if !node.live {
                continue;
            }
            let parent_background = node
                .parent
                .as_ref()
                .and_then(|parent| engine.nodes.get(parent))
                .and_then(|parent| parent.background.clone());
            let directly_eligible = windows.iter().any(|window| {
                window.owner == engine.engine.owner
                    && window.finished_ms.is_some()
                    && window.contains(node.identity.started_ms)
            });
            let blocked = windows.iter().any(|window| {
                window.owner == engine.engine.owner
                    && window.finished_ms.is_none()
                    && window.contains(node.identity.started_ms)
            });
            let background = parent_background.or_else(|| {
                if directly_eligible && !blocked && node.identity != engine.engine.identity {
                    let root = ProcessKey::from(node.identity);
                    let existing = engine
                        .nodes
                        .values()
                        .filter(|candidate| {
                            candidate.background.is_some()
                                && is_descendant_of(&engine.nodes, candidate, &root)
                        })
                        .min_by_key(|candidate| {
                            (candidate.identity.started_ms, candidate.identity.pid)
                        })
                        .and_then(|candidate| candidate.background.clone());
                    Some(
                        node.background
                            .clone()
                            .or(existing)
                            .unwrap_or_else(|| self.new_background_id()),
                    )
                } else {
                    None
                }
            });
            if let Some(background) = background {
                engine
                    .nodes
                    .get_mut(&key)
                    .expect("node is present")
                    .background = Some(background);
            }
        }

        let mut descendants = engine.nodes.keys().cloned().collect::<Vec<_>>();
        descendants.sort_by_key(|key| (key.started_ms, key.pid));
        for key in descendants {
            let Some(node) = engine.nodes.get(&key).cloned() else {
                continue;
            };
            if !node.live || node.background.is_none() {
                continue;
            }
            let mut ancestor = node.parent.clone();
            let mut chain = Vec::new();
            while let Some(parent) = ancestor {
                chain.push(parent.clone());
                ancestor = engine
                    .nodes
                    .get(&parent)
                    .and_then(|node| node.parent.clone());
            }
            let Some(top) = chain.last().filter(|ancestor| {
                engine
                    .nodes
                    .get(*ancestor)
                    .is_some_and(|node| node.background.is_some())
            }) else {
                continue;
            };
            let canonical = engine
                .nodes
                .get(top)
                .and_then(|node| node.background.clone())
                .unwrap_or_else(|| node.background.clone().expect("node has background"));
            for member in chain.iter().rev().chain(std::iter::once(&key)) {
                if let Some(member) = engine.nodes.get_mut(member) {
                    if member.background.is_some() {
                        member.background = Some(canonical.clone());
                    }
                }
            }
        }
    }

    fn new_background_id(&self) -> String {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        format!("background-{}", NEXT.fetch_add(1, Ordering::Relaxed))
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, RegistryState>, ProcessError> {
        self.state
            .lock()
            .map_err(|_| ProcessError::Failed("process registry lock is poisoned".into()))
    }

    fn owner_engine_key(&self, engine: &EngineProcess) -> Result<(u32, u64), ProcessError> {
        let state = self.lock()?;
        let key = (engine.identity.pid, engine.identity.started_ms);
        if state
            .engines
            .get(&key)
            .is_some_and(|record| record.engine.owner == engine.owner)
        {
            Ok(key)
        } else {
            Err(ProcessError::Untracked)
        }
    }
}

#[async_trait]
impl AgentProcessLifecycle for SystemProcessTracker {
    fn prepare(&self, command: &mut tokio::process::Command) -> PreparedProcess {
        prepare_process(command)
    }

    fn attach(
        &self,
        child: &tokio::process::Child,
        prepared: PreparedProcess,
        owner: AgentProcessOwner,
    ) -> ProcessAttachment {
        let (identity, resource, error) = attach_process(child, prepared);
        let engine = EngineProcess {
            identity,
            owner: owner.clone(),
            tracking: resource.is_some() && error.is_none(),
        };
        let tracking_error = error;
        if identity.pid != 0 {
            let mut nodes = HashMap::new();
            nodes.insert(
                ProcessKey::from(identity),
                Node {
                    identity,
                    parent: None,
                    live: true,
                    background: None,
                    name: String::new(),
                },
            );
            let result = self.lock().map(|mut state| {
                state.engines.insert(
                    (identity.pid, identity.started_ms),
                    EngineState {
                        engine: engine.clone(),
                        resource,
                        ended: false,
                        nodes,
                    },
                );
            });
            if let Err(error) = result {
                return ProcessAttachment {
                    engine: EngineProcess {
                        tracking: false,
                        ..engine
                    },
                    tracking_error: Some(error.to_string()),
                };
            }
            let _ = self.scan_one((identity.pid, identity.started_ms));
        }
        ProcessAttachment {
            engine,
            tracking_error,
        }
    }

    fn engine_ended(&self, engine: &EngineProcess) {
        let now = now_unix_ms();
        let Ok(key) = self.owner_engine_key(engine) else {
            return;
        };
        if let Ok(mut state) = self.lock() {
            for window in &mut state.windows {
                if window.owner == engine.owner && window.finished_ms.is_none() {
                    window.finished_ms = Some(now.max(window.started_ms));
                }
            }
            if let Some(record) = state.engines.get_mut(&key) {
                record.ended = true;
            }
        }
        let _ = self.scan_all();
        if let Ok(mut state) = self.lock() {
            state.engines.retain(|_, record| {
                !record.ended
                    || record
                        .nodes
                        .values()
                        .any(|node| node.live && node.background.is_some())
            });
            prune_windows(&mut state);
        }
    }

    async fn force_stop_tree(&self, engine: &EngineProcess) -> Result<(), String> {
        let key = self
            .owner_engine_key(engine)
            .map_err(|error| error.to_string())?;
        let resource = {
            let state = self
                .lock()
                .map_err(|error: ProcessError| error.to_string())?;
            state
                .engines
                .get(&key)
                .map(|record| record.resource.clone())
        }
        .ok_or_else(|| ProcessError::Untracked.to_string())?;
        force_stop(resource.as_ref(), engine.identity).map_err(|error| error.to_string())?;
        let mut state = self
            .lock()
            .map_err(|error: ProcessError| error.to_string())?;
        state.engines.remove(&key);
        Ok(())
    }
}

#[async_trait]
impl ProcessRegistry for SystemProcessTracker {
    fn command_started(&self, owner: &AgentProcessOwner, command_id: &str, at_ms: u64) {
        if let Ok(mut state) = self.lock() {
            state.windows.push(CommandWindow {
                owner: owner.clone(),
                command_id: command_id.into(),
                started_ms: at_ms,
                finished_ms: None,
            });
        }
        let _ = self.scan_all();
    }

    fn command_finished(&self, owner: &AgentProcessOwner, command_id: &str, at_ms: u64) {
        if let Ok(mut state) = self.lock() {
            if let Some(window) = state.windows.iter_mut().find(|window| {
                window.owner == *owner
                    && window.command_id == command_id
                    && window.finished_ms.is_none()
            }) {
                window.finished_ms = Some(at_ms.max(window.started_ms));
            }
        }
        let _ = self.scan_all();
    }

    fn snapshot(&self) -> Result<Vec<ProcessSnapshot>, ProcessError> {
        self.scan_all()?;
        let state = self.lock()?;
        let mut snapshots = Vec::new();
        for engine in state.engines.values() {
            let mut engine_members = engine
                .nodes
                .values()
                .filter(|node| node.live && node.background.is_none())
                .map(|node| node.identity)
                .collect::<Vec<_>>();
            engine_members.sort_by_key(|identity| identity.pid);
            if let Some(root_index) = engine_members
                .iter()
                .position(|identity| *identity == engine.engine.identity)
            {
                let root = engine_members.remove(root_index);
                engine_members.insert(0, root);
            }
            if !engine_members.is_empty() {
                let name = engine_members
                    .first()
                    .and_then(|identity| engine.nodes.get(&ProcessKey::from(*identity)))
                    .map(|node| node.name.clone())
                    .unwrap_or_default();
                snapshots.push(ProcessSnapshot {
                    kind: ProcessKind::Engine,
                    id: format!(
                        "engine-{}-{}",
                        engine.engine.identity.pid, engine.engine.identity.started_ms
                    ),
                    owner: engine.engine.owner.clone(),
                    members: engine_members,
                    tracking: engine.engine.tracking,
                    name,
                });
            }

            let mut grouped = HashMap::<String, Vec<&Node>>::new();
            for node in engine.nodes.values() {
                if node.live {
                    if let Some(id) = &node.background {
                        grouped.entry(id.clone()).or_default().push(node);
                    }
                }
            }
            for (id, nodes) in grouped {
                let live_keys = nodes
                    .iter()
                    .map(|node| ProcessKey::from(node.identity))
                    .collect::<HashSet<_>>();
                let mut top = nodes
                    .iter()
                    .filter(|node| {
                        node.parent
                            .as_ref()
                            .is_none_or(|parent| !live_keys.contains(parent))
                    })
                    .map(|node| node.identity)
                    .collect::<Vec<_>>();
                top.sort_by_key(|identity| (identity.started_ms, identity.pid));
                let Some(top) = top.first().copied() else {
                    continue;
                };
                let mut members = nodes.iter().map(|node| node.identity).collect::<Vec<_>>();
                members.retain(|identity| *identity != top);
                members.retain(|identity| {
                    engine
                        .nodes
                        .get(&ProcessKey::from(*identity))
                        .is_none_or(|node| !node.name.eq_ignore_ascii_case("conhost"))
                });
                members.sort_by_key(|identity| identity.pid);
                members.insert(0, top);
                snapshots.push(ProcessSnapshot {
                    kind: ProcessKind::Background,
                    id,
                    owner: engine.engine.owner.clone(),
                    members,
                    tracking: true,
                    name: engine
                        .nodes
                        .get(&ProcessKey::from(top))
                        .map(|node| node.name.clone())
                        .unwrap_or_default(),
                });
            }
        }
        snapshots.sort_by(|left, right| {
            left.kind_order()
                .cmp(&right.kind_order())
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(snapshots)
    }

    async fn stop_background(&self, id: &str) -> Result<(), ProcessError> {
        self.scan_all()?;
        let (engine_key, stored) = {
            let state = self.lock()?;
            let mut found = None;
            for (key, engine) in &state.engines {
                let members = engine
                    .nodes
                    .values()
                    .filter(|node| node.live && node.background.as_deref() == Some(id))
                    .map(|node| node.identity)
                    .collect::<Vec<_>>();
                if !members.is_empty() {
                    found = Some((*key, members));
                    break;
                }
            }
            found.ok_or(ProcessError::Untracked)?
        };
        stop_identities(stored).await?;
        let _ = self.scan_all();
        let mut state = self.lock()?;
        if let Some(engine) = state.engines.get_mut(&engine_key) {
            let still_matching = engine
                .nodes
                .values()
                .any(|node| node.live && node.background.as_deref() == Some(id));
            if still_matching {
                let remaining = engine
                    .nodes
                    .values()
                    .filter(|node| node.live && node.background.as_deref() == Some(id))
                    .count();
                return Err(ProcessError::StillRunning { remaining });
            }
            if engine.ended && !engine.nodes.values().any(|node| node.live) {
                state.engines.remove(&engine_key);
            }
        }
        Ok(())
    }
}

impl ProcessSnapshot {
    fn kind_order(&self) -> u8 {
        match self.kind {
            ProcessKind::Engine => 0,
            ProcessKind::Background => 1,
        }
    }
}

fn prune_windows(state: &mut RegistryState) {
    let open_windows = state
        .windows
        .iter()
        .filter(|window| window.finished_ms.is_none())
        .cloned()
        .collect::<Vec<_>>();
    let pending_nodes = state
        .engines
        .values()
        .flat_map(|engine| {
            engine.nodes.values().filter_map(|node| {
                if node.live && node.background.is_none() {
                    Some((engine.engine.owner.clone(), node.identity.started_ms))
                } else {
                    None
                }
            })
        })
        .collect::<Vec<_>>();
    state.windows.retain(|closed| {
        closed.finished_ms.is_none()
            || open_windows.iter().any(|open| {
                open.owner == closed.owner
                    && open.started_ms <= closed.finished_ms.unwrap_or(closed.started_ms)
            })
            || pending_nodes
                .iter()
                .any(|(owner, started)| owner == &closed.owner && closed.contains(*started))
    });
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA, FILETIME, HANDLE,
        INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, JobObjectBasicProcessIdList, QueryInformationJobObject,
        TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, TerminateProcess, WaitForSingleObject,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };

    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> HANDLE;
    }

    #[derive(Debug)]
    struct OwnedHandle(HANDLE);

    // A Win32 handle is process-wide and its handle value may be used from another thread.
    unsafe impl Send for OwnedHandle {}
    // Job and process APIs do not mutate the handle value; access is serialized by registry usage.
    unsafe impl Sync for OwnedHandle {}

    impl OwnedHandle {
        fn new(handle: HANDLE) -> Option<Self> {
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                None
            } else {
                Some(Self(handle))
            }
        }

        fn get(&self) -> HANDLE {
            self.0
        }
    }

    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            // This handle is owned by this value and is never borrowed into another owner.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    #[derive(Debug)]
    struct PreparedWindows {
        job: Result<OwnedHandle, String>,
    }

    #[derive(Debug, Clone)]
    pub(super) struct NativeResource {
        job: std::sync::Arc<OwnedHandle>,
    }

    pub(super) fn prepare_process(_command: &mut tokio::process::Command) -> PreparedProcess {
        // A null security descriptor and name create one private, unnamed job.
        let raw = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        let job = OwnedHandle::new(raw)
            .ok_or_else(|| format!("could not create process job (error {})", win_error()));
        PreparedProcess(Box::new(PreparedWindows { job }))
    }

    pub(super) fn attach_process(
        child: &tokio::process::Child,
        prepared: PreparedProcess,
    ) -> (AgentProcessIdentity, Option<NativeResource>, Option<String>) {
        let pid = child.id().unwrap_or_default();
        let prepared = match prepared.0.downcast::<PreparedWindows>() {
            Ok(prepared) => prepared,
            Err(_) => {
                return (
                    AgentProcessIdentity {
                        pid,
                        started_ms: now_unix_ms(),
                    },
                    None,
                    Some("process preparation data was invalid".into()),
                );
            }
        };
        let Some(child_handle) = child.raw_handle() else {
            return (
                AgentProcessIdentity {
                    pid,
                    started_ms: now_unix_ms(),
                },
                None,
                Some("spawned process handle was unavailable".into()),
            );
        };
        let Some(identity) = identity_from_handle(pid, child_handle) else {
            return (
                AgentProcessIdentity {
                    pid,
                    started_ms: now_unix_ms(),
                },
                None,
                Some("could not verify spawned process identity".into()),
            );
        };
        let job = match prepared.job {
            Ok(job) => job,
            Err(error) => return (identity, None, Some(error)),
        };
        // The child handle is borrowed from tokio and is valid until attach returns.
        let assigned = unsafe { AssignProcessToJobObject(job.get(), child_handle) };
        if assigned == 0 {
            return (
                identity,
                None,
                Some(format!(
                    "could not assign process to tracking job (error {})",
                    win_error()
                )),
            );
        }
        (
            identity,
            Some(NativeResource {
                job: std::sync::Arc::new(job),
            }),
            None,
        )
    }

    pub(super) fn scan_engine(
        engine: &mut EngineState,
        _windows: &[CommandWindow],
    ) -> Result<(), ProcessError> {
        let resource = engine.resource.as_ref().ok_or(ProcessError::Untracked)?;
        let pids = job_pids(&resource.job)?;
        let processes = process_parents()?;
        let mut live = Vec::new();
        for pid in pids {
            let handle = match open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
                Ok(handle) => handle,
                Err(error) if error.gone => continue,
                Err(_) => {
                    for node in engine
                        .nodes
                        .values()
                        .filter(|node| node.identity.pid == pid)
                    {
                        live.push(ScannedNode {
                            identity: node.identity,
                            parent: None,
                            name: node.name.clone(),
                        });
                    }
                    continue;
                }
            };
            if let Some(identity) = identity_from_handle(pid, handle.get()) {
                live.push(ScannedNode {
                    identity,
                    parent: None,
                    name: processes
                        .get(&pid)
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default(),
                });
            } else {
                for node in engine
                    .nodes
                    .values()
                    .filter(|node| node.identity.pid == pid)
                {
                    live.push(ScannedNode {
                        identity: node.identity,
                        parent: node.parent.clone(),
                        name: node.name.clone(),
                    });
                }
            }
            drop(handle);
        }
        let resolved_parents = live
            .iter()
            .map(|node| {
                processes
                    .get(&node.identity.pid)
                    .map(|(parent, _)| *parent)
                    .and_then(|parent_pid| {
                        find_parent(&engine.nodes, &live, parent_pid, node.identity.started_ms)
                    })
            })
            .collect::<Vec<_>>();
        for (node, parent) in live.iter_mut().zip(resolved_parents) {
            node.parent = parent;
        }
        reconcile_nodes(engine, live);
        Ok(())
    }

    pub(super) fn force_stop(
        resource: Option<&NativeResource>,
        identity: AgentProcessIdentity,
    ) -> Result<(), ProcessError> {
        let Some(resource) = resource else {
            let Some(handle) = open_process(
                identity.pid,
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
            )
            .ok() else {
                return Ok(());
            };
            if process_stop_action(identity, identity_from_handle(identity.pid, handle.get()))
                != ProcessStopAction::Stop
            {
                return Ok(());
            }
            return if unsafe { TerminateProcess(handle.get(), 1) } != 0 {
                Ok(())
            } else {
                Err(ProcessError::Failed(
                    "could not terminate untracked process".into(),
                ))
            };
        };
        // The job handle remains owned by the Arc and refers to this engine's inner job only.
        let result = unsafe { TerminateJobObject(resource.job.get(), 1) };
        if result == 0 {
            Err(ProcessError::Failed(format!(
                "could not terminate process job (error {})",
                win_error()
            )))
        } else {
            Ok(())
        }
    }

    pub(super) async fn stop_identities(
        stored: Vec<AgentProcessIdentity>,
    ) -> Result<(), ProcessError> {
        let mut pinned = Vec::new();
        let mut unresolved = 0;
        for identity in stored {
            match pin_identity(identity) {
                Ok(Some(process)) => pinned.push(process),
                Ok(None) => {}
                Err(_) => unresolved += 1,
            }
        }
        for process in &pinned {
            // This terminate call acts only on the handle whose identity was just verified above.
            if unsafe { TerminateProcess(process.handle.get(), 1) } == 0
                && unsafe { WaitForSingleObject(process.handle.get(), 0) } != WAIT_OBJECT_0
            {
                continue;
            }
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if pinned.iter().all(|process| {
                // WaitForSingleObject(0) only probes this pinned handle and never reopens a PID.
                (unsafe { WaitForSingleObject(process.handle.get(), 0) }) == WAIT_OBJECT_0
            }) {
                if unresolved == 0 {
                    return Ok(());
                }
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let remaining = pinned
            .iter()
            .filter(|process| {
                (unsafe { WaitForSingleObject(process.handle.get(), 0) }) != WAIT_OBJECT_0
            })
            .count()
            + unresolved;
        if remaining == 0 {
            Ok(())
        } else {
            Err(ProcessError::StillRunning { remaining })
        }
    }

    fn pin_identity(stored: AgentProcessIdentity) -> Result<Option<PinnedProcess>, ProcessError> {
        let handle = match open_process(
            stored.pid,
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
        ) {
            Ok(handle) => handle,
            Err(error) if error.gone => return Ok(None),
            Err(error) => return Err(ProcessError::Failed(error.message)),
        };
        let observed = identity_from_handle(stored.pid, handle.get());
        if observed.is_none() && unsafe { WaitForSingleObject(handle.get(), 0) } != WAIT_OBJECT_0 {
            return Err(ProcessError::Failed(
                "could not verify tracked process identity".into(),
            ));
        }
        match process_stop_action(stored, observed) {
            ProcessStopAction::Stop => Ok(Some(PinnedProcess { handle })),
            ProcessStopAction::Gone | ProcessStopAction::NotOurs => Ok(None),
        }
    }

    struct OpenError {
        gone: bool,
        message: String,
    }

    fn open_process(pid: u32, access: u32) -> Result<OwnedHandle, OpenError> {
        // OpenProcess returns an owned handle, even if the process exits immediately after.
        let handle = unsafe { OpenProcess(access, 0, pid) };
        OwnedHandle::new(handle).ok_or_else(|| {
            let error = win_error();
            OpenError {
                gone: matches!(error, 87 | 1168),
                message: format!("could not open tracked process (error {error})"),
            }
        })
    }

    fn identity_from_handle(pid: u32, handle: HANDLE) -> Option<AgentProcessIdentity> {
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // The handle remains valid for the complete GetProcessTimes call.
        let result =
            unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
        if result == 0 {
            return None;
        }
        let ticks = ((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64;
        const FILETIME_UNIX_EPOCH: u64 = 116_444_736_000_000_000;
        let started_ms = ticks.checked_sub(FILETIME_UNIX_EPOCH).unwrap_or_default() / 10_000;
        Some(AgentProcessIdentity { pid, started_ms })
    }

    fn job_pids(job: &OwnedHandle) -> Result<Vec<u32>, ProcessError> {
        let mut capacity = 128;
        loop {
            let words = (8 + capacity * size_of::<usize>()).div_ceil(size_of::<usize>());
            let mut buffer = vec![0usize; words];
            let mut returned = 0;
            // The heap buffer starts with two u32 counters followed by process-sized PID entries.
            let result = unsafe {
                QueryInformationJobObject(
                    job.get(),
                    JobObjectBasicProcessIdList,
                    buffer.as_mut_ptr().cast::<c_void>(),
                    buffer.len().saturating_mul(size_of::<usize>()) as u32,
                    &mut returned,
                )
            };
            if result != 0 {
                let header = buffer.as_ptr().cast::<u32>();
                let listed = unsafe { *header.add(1) } as usize;
                let ids = unsafe { (header.add(2) as *const usize).add(0) };
                return Ok((0..listed)
                    .map(|index| u32::try_from(unsafe { *ids.add(index) }).ok())
                    .filter_map(|pid| pid)
                    .collect());
            }
            let error = win_error();
            if matches!(error, ERROR_MORE_DATA | ERROR_INSUFFICIENT_BUFFER) {
                let assigned = unsafe { *buffer.as_ptr().cast::<u32>() } as usize;
                let required = assigned.max(capacity.saturating_add(1));
                capacity = required.max(capacity.saturating_mul(2));
                continue;
            }
            return Err(ProcessError::Failed(format!(
                "could not read process job (error {error})"
            )));
        }
    }

    fn process_parents() -> Result<HashMap<u32, (u32, String)>, ProcessError> {
        // Tool-help owns this snapshot handle and closes it when this map is complete.
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        let snapshot = OwnedHandle::new(raw).ok_or_else(|| {
            ProcessError::Failed(format!(
                "could not read process parents (error {})",
                win_error()
            ))
        })?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if unsafe { Process32FirstW(snapshot.get(), &mut entry) } == 0 {
            return Err(ProcessError::Failed(format!(
                "could not read process parents (error {})",
                win_error()
            )));
        }
        let mut parents = HashMap::new();
        loop {
            let length = entry
                .szExeFile
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..length]);
            let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
            parents.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
            if unsafe { Process32NextW(snapshot.get(), &mut entry) } == 0 {
                break;
            }
        }
        Ok(parents)
    }

    fn win_error() -> u32 {
        // GetLastError is valid for the immediately preceding Win32 call.
        unsafe { GetLastError() }
    }

    pub(super) struct PinnedProcess {
        handle: OwnedHandle,
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::fs;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    #[derive(Debug)]
    struct PreparedUnix;

    #[derive(Debug, Clone)]
    pub(super) struct NativeResource {
        pgid: i32,
    }

    pub(super) fn prepare_process(command: &mut tokio::process::Command) -> PreparedProcess {
        use std::os::unix::process::CommandExt;
        command.as_std_mut().process_group(0);
        PreparedProcess(Box::new(PreparedUnix))
    }

    pub(super) fn attach_process(
        child: &tokio::process::Child,
        prepared: PreparedProcess,
    ) -> (AgentProcessIdentity, Option<NativeResource>, Option<String>) {
        let pid = child.id().unwrap_or_default();
        if prepared.0.downcast::<PreparedUnix>().is_err() {
            return (
                AgentProcessIdentity {
                    pid,
                    started_ms: now_unix_ms(),
                },
                None,
                Some("process preparation data was invalid".into()),
            );
        }
        let identity = match read_proc(pid) {
            Ok(process) => process.identity,
            Err(_) => {
                return (
                    AgentProcessIdentity {
                        pid,
                        started_ms: now_unix_ms(),
                    },
                    None,
                    Some("could not verify spawned process identity".into()),
                );
            }
        };
        (identity, Some(NativeResource { pgid: pid as i32 }), None)
    }

    pub(super) fn scan_engine(
        engine: &mut EngineState,
        _windows: &[CommandWindow],
    ) -> Result<(), ProcessError> {
        let directory =
            fs::read_dir("/proc").map_err(|error| ProcessError::Failed(error.to_string()))?;
        let mut available = Vec::new();
        let mut unreadable_known = Vec::new();
        for entry in directory {
            let Ok(entry) = entry else { continue };
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            match read_proc(pid) {
                Ok(process) => available.push(process),
                Err(_) => {
                    unreadable_known.extend(
                        engine
                            .nodes
                            .values()
                            .filter(|node| node.identity.pid == pid)
                            .map(|node| ScannedNode {
                                identity: node.identity,
                                parent: node.parent.clone(),
                                name: node.name.clone(),
                            }),
                    );
                }
            }
        }
        let mut included = HashSet::<ProcessKey>::new();
        for process in &available {
            if process.pgrp
                == engine
                    .resource
                    .as_ref()
                    .ok_or(ProcessError::Untracked)?
                    .pgid
                || engine
                    .nodes
                    .contains_key(&ProcessKey::from(process.identity))
            {
                included.insert(ProcessKey::from(process.identity));
            }
        }
        included.extend(
            unreadable_known
                .iter()
                .map(|node| ProcessKey::from(node.identity)),
        );
        loop {
            let mut changed = false;
            for process in &available {
                if included.contains(&ProcessKey::from(process.identity)) {
                    continue;
                }
                let parent = available
                    .iter()
                    .filter(|candidate| {
                        candidate.identity.pid == process.parent_pid
                            && candidate.identity.started_ms <= process.identity.started_ms
                    })
                    .max_by_key(|candidate| candidate.identity.started_ms);
                let inherited = parent.is_some_and(|candidate| {
                    included.contains(&ProcessKey::from(candidate.identity))
                }) || engine.nodes.values().any(|node| {
                    node.identity.pid == process.parent_pid
                        && node.identity.started_ms <= process.identity.started_ms
                        && included.contains(&ProcessKey::from(node.identity))
                });
                if inherited {
                    included.insert(ProcessKey::from(process.identity));
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let mut live = available
            .iter()
            .filter(|process| included.contains(&ProcessKey::from(process.identity)))
            .map(|process| ScannedNode {
                identity: process.identity,
                parent: None,
                name: process.name.clone(),
            })
            .collect::<Vec<_>>();
        live.extend(unreadable_known);
        let resolved_parents = live
            .iter()
            .map(|node| {
                available
                    .iter()
                    .find(|process| process.identity == node.identity)
                    .and_then(|process| {
                        find_parent(
                            &engine.nodes,
                            &live,
                            process.parent_pid,
                            process.identity.started_ms,
                        )
                    })
                    .or(node.parent.clone())
            })
            .collect::<Vec<_>>();
        for (node, parent) in live.iter_mut().zip(resolved_parents) {
            node.parent = parent;
        }
        reconcile_nodes(engine, live);
        Ok(())
    }

    pub(super) fn force_stop(
        resource: Option<&NativeResource>,
        identity: AgentProcessIdentity,
    ) -> Result<(), ProcessError> {
        let pidfd = open_pidfd(identity.pid)?;
        let observed = read_proc(identity.pid).map(|item| item.identity);
        if process_stop_action(identity, observed) != ProcessStopAction::Stop {
            return Err(ProcessError::Gone);
        }
        // The verified pidfd pins the process group leader while kill addresses its group.
        let pgid = resource
            .map(|resource| resource.pgid)
            .unwrap_or(identity.pid as i32);
        let result = unsafe { libc::kill(-pgid, libc::SIGKILL) };
        drop(pidfd);
        if result == 0 {
            Ok(())
        } else {
            Err(ProcessError::Failed(
                "could not terminate process group".into(),
            ))
        }
    }

    pub(super) async fn stop_identities(
        stored: Vec<AgentProcessIdentity>,
    ) -> Result<(), ProcessError> {
        let mut pinned = Vec::new();
        let mut unknown = Vec::new();
        let mut unresolved = 0;
        for identity in stored {
            match open_pidfd(identity.pid) {
                Ok(fd) => {
                    let observed = match read_proc(identity.pid) {
                        Ok(process) => Some(process.identity),
                        Err(_) => {
                            unknown.push(fd);
                            continue;
                        }
                    };
                    match process_stop_action(identity, observed) {
                        ProcessStopAction::Stop => pinned.push(fd),
                        ProcessStopAction::Gone | ProcessStopAction::NotOurs => {}
                    }
                }
                Err(ProcessError::Gone) => {}
                Err(_) => unresolved += 1,
            }
        }
        for fd in &pinned {
            // pidfd_send_signal acts on the process pinned by this fd, not a reusable PID.
            let result = unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    fd.as_raw_fd(),
                    libc::SIGKILL,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            };
            let _ = result;
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let mut pollfds = pinned
                .iter()
                .chain(unknown.iter())
                .map(|fd| libc::pollfd {
                    fd: fd.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                })
                .collect::<Vec<_>>();
            // poll examines only the pidfds that pin the verified processes.
            let _ = unsafe { libc::poll(pollfds.as_mut_ptr(), pollfds.len() as libc::nfds_t, 0) };
            if pollfds.iter().all(|item| item.revents != 0) {
                if unresolved == 0 {
                    return Ok(());
                }
                return Err(ProcessError::StillRunning {
                    remaining: unresolved,
                });
            }
            if Instant::now() >= deadline {
                let remaining =
                    pollfds.iter().filter(|item| item.revents == 0).count() + unresolved;
                return Err(ProcessError::StillRunning { remaining });
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    fn open_pidfd(pid: u32) -> Result<OwnedFd, ProcessError> {
        // pidfd_open pins the exact process selected by this PID for this stop operation.
        let result = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
        if result >= 0 {
            Ok(unsafe { OwnedFd::from_raw_fd(result as i32) })
        } else {
            let error = std::io::Error::last_os_error();
            if matches!(error.raw_os_error(), Some(libc::ESRCH)) {
                Err(ProcessError::Gone)
            } else {
                Err(ProcessError::Failed("could not pin tracked process".into()))
            }
        }
    }

    struct ProcProcess {
        identity: AgentProcessIdentity,
        parent_pid: u32,
        pgrp: i32,
        name: String,
    }

    fn read_proc(pid: u32) -> Result<ProcProcess, ProcessError> {
        let text =
            fs::read_to_string(format!("/proc/{pid}/stat")).map_err(|_| ProcessError::Gone)?;
        let close = text.rfind(')').ok_or(ProcessError::Gone)?;
        let fields = text[close + 2..].split_whitespace().collect::<Vec<_>>();
        if fields.len() <= 19 {
            return Err(ProcessError::Gone);
        }
        let parent_pid = fields[1].parse::<u32>().map_err(|_| ProcessError::Gone)?;
        let pgrp = fields[2].parse::<i32>().map_err(|_| ProcessError::Gone)?;
        let ticks = fields[19].parse::<u64>().map_err(|_| ProcessError::Gone)?;
        // sysconf reads the kernel clock-tick constant and does not touch tracked process state.
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if hz <= 0 {
            return Err(ProcessError::Failed(
                "could not determine process clock precision".into(),
            ));
        }
        let boot = fs::read_to_string("/proc/stat")
            .map_err(|_| ProcessError::Failed("could not read boot time".into()))?
            .lines()
            .find_map(|line| line.strip_prefix("btime "))
            .and_then(|line| line.parse::<u64>().ok())
            .ok_or_else(|| ProcessError::Failed("could not read boot time".into()))?;
        let started_ms = boot
            .saturating_mul(1000)
            .saturating_add(ticks.saturating_mul(1000) / hz as u64);
        Ok(ProcProcess {
            identity: AgentProcessIdentity { pid, started_ms },
            parent_pid,
            pgrp,
            name: fs::read_to_string(format!("/proc/{pid}/comm"))
                .unwrap_or_default()
                .trim()
                .to_string(),
        })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::*;

    #[derive(Debug, Clone)]
    pub(super) struct NativeResource;

    pub(super) fn prepare_process(_command: &mut tokio::process::Command) -> PreparedProcess {
        PreparedProcess(Box::new(()))
    }

    pub(super) fn attach_process(
        child: &tokio::process::Child,
        _prepared: PreparedProcess,
    ) -> (AgentProcessIdentity, Option<NativeResource>, Option<String>) {
        (
            AgentProcessIdentity {
                pid: child.id().unwrap_or_default(),
                started_ms: now_unix_ms(),
            },
            None,
            Some("process tracking is unsupported on this device".into()),
        )
    }

    pub(super) fn scan_engine(
        _engine: &mut EngineState,
        _windows: &[CommandWindow],
    ) -> Result<(), ProcessError> {
        Ok(())
    }

    pub(super) fn force_stop(
        _resource: Option<&NativeResource>,
        _identity: AgentProcessIdentity,
    ) -> Result<(), ProcessError> {
        Err(ProcessError::Untracked)
    }

    pub(super) async fn stop_identities(
        _stored: Vec<AgentProcessIdentity>,
    ) -> Result<(), ProcessError> {
        Err(ProcessError::Untracked)
    }
}

use platform::{
    attach_process, force_stop, prepare_process, scan_engine, stop_identities, NativeResource,
};

struct ScannedNode {
    identity: AgentProcessIdentity,
    parent: Option<ProcessKey>,
    name: String,
}

fn reconcile_nodes(engine: &mut EngineState, live: Vec<ScannedNode>) {
    let live_keys = live
        .iter()
        .map(|node| ProcessKey::from(node.identity))
        .collect::<HashSet<_>>();
    for node in engine.nodes.values_mut() {
        node.live = false;
    }
    for scanned in live {
        let key = ProcessKey::from(scanned.identity);
        engine
            .nodes
            .entry(key.clone())
            .and_modify(|node| {
                node.live = true;
                node.parent = scanned.parent.clone();
                if !scanned.name.is_empty() {
                    node.name = scanned.name.clone();
                }
            })
            .or_insert(Node {
                identity: scanned.identity,
                parent: scanned.parent,
                live: true,
                background: None,
                name: scanned.name,
            });
    }
    let background_groups = engine
        .nodes
        .values()
        .filter(|node| node.live)
        .filter_map(|node| node.background.clone())
        .collect::<HashSet<_>>();
    engine.nodes.retain(|key, node| {
        live_keys.contains(key)
            || node
                .background
                .as_ref()
                .is_some_and(|id| background_groups.contains(id))
    });
}

fn merge_nodes(current: &mut EngineState, scanned: HashMap<ProcessKey, Node>) {
    for node in current.nodes.values_mut() {
        node.live = false;
    }
    for (key, scanned_node) in scanned {
        let background = current
            .nodes
            .get(&key)
            .and_then(|node| node.background.clone())
            .or(scanned_node.background);
        current
            .nodes
            .entry(key)
            .and_modify(|node| {
                node.parent = scanned_node.parent.clone();
                node.live = scanned_node.live;
                node.background = background.clone();
            })
            .or_insert(Node {
                identity: scanned_node.identity,
                parent: scanned_node.parent,
                live: scanned_node.live,
                background,
                name: scanned_node.name,
            });
    }
    current
        .nodes
        .retain(|_, node| node.live || node.background.is_some());
}

fn is_descendant_of(nodes: &HashMap<ProcessKey, Node>, node: &Node, ancestor: &ProcessKey) -> bool {
    let mut parent = node.parent.as_ref();
    while let Some(key) = parent {
        if key == ancestor {
            return true;
        }
        parent = nodes.get(key).and_then(|node| node.parent.as_ref());
    }
    false
}

fn find_parent(
    retained: &HashMap<ProcessKey, Node>,
    current: &[ScannedNode],
    parent_pid: u32,
    child_started_ms: u64,
) -> Option<ProcessKey> {
    current
        .iter()
        .filter(|node| node.identity.pid == parent_pid)
        .map(|node| node.identity)
        .filter(|identity| identity.started_ms <= child_started_ms)
        .max_by_key(|identity| identity.started_ms)
        .map(ProcessKey::from)
        .or_else(|| {
            retained
                .values()
                .filter(|node| {
                    node.identity.pid == parent_pid && node.identity.started_ms <= child_started_ms
                })
                .map(|node| node.identity)
                .max_by_key(|identity| identity.started_ms)
                .map(ProcessKey::from)
        })
}
