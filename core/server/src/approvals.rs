//! Global human-in-the-loop approval gate.
//!
//! Policy is engine-neutral: it uses the `Approval*` types from `aic_agent` so
//! replacing Pi with another engine keeps this module intact.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use aic_agent::{ApprovalDecision, ApprovalMode, ApprovalRequest, ApprovalRisk};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

/// One pending approval request exposed over HTTP and shown in the UI tray.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingApproval {
    pub id: u64,
    pub project: String,
    pub card: String,
    pub action: String,
    pub pattern: String,
    pub risk: ApprovalRisk,
    pub preview: Option<String>,
    pub created_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_no: Option<u64>,
}

struct WaitingApproval {
    info: PendingApproval,
    sender: oneshot::Sender<ApprovalDecision>,
}

struct GateState {
    mode: ApprovalMode,
    next_id: u64,
    pending: HashMap<u64, WaitingApproval>,
    /// Patterns approved with `allow_similar` for the current server session.
    allowed_patterns: HashSet<String>,
}

/// Evaluates whether an action needs human confirmation and manages pending requests.
#[derive(Clone)]
pub struct ApprovalGate {
    state: Arc<Mutex<GateState>>,
}

impl Default for ApprovalGate {
    fn default() -> Self {
        Self::new(ApprovalMode::Assisted)
    }
}

impl ApprovalGate {
    pub fn new(mode: ApprovalMode) -> Self {
        Self {
            state: Arc::new(Mutex::new(GateState {
                mode,
                next_id: 1,
                pending: HashMap::new(),
                allowed_patterns: HashSet::new(),
            })),
        }
    }

    pub fn mode(&self) -> ApprovalMode {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .mode
    }

    pub fn set_mode(&self, mode: ApprovalMode) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.mode = mode;
    }

    /// Lists all pending approvals in creation order.
    pub fn list_pending(&self) -> Vec<PendingApproval> {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let mut items: Vec<PendingApproval> = state
            .pending
            .values()
            .map(|entry| entry.info.clone())
            .collect();
        items.sort_by_key(|item| item.id);
        items
    }

    /// Checks policy and either resolves immediately or waits for `decide`.
    pub async fn request(&self, req: ApprovalRequest) -> ApprovalDecision {
        let rx = {
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            let auto_allow = match state.mode {
                ApprovalMode::Auto => true,
                ApprovalMode::Assisted => {
                    req.risk == ApprovalRisk::Low || state.allowed_patterns.contains(&req.pattern)
                }
                ApprovalMode::Manual => state.allowed_patterns.contains(&req.pattern),
            };
            if auto_allow {
                return ApprovalDecision::Allow;
            }
            let id = state.next_id;
            state.next_id = state.next_id.saturating_add(1);
            let (tx, rx) = oneshot::channel();
            state.pending.insert(
                id,
                WaitingApproval {
                    info: PendingApproval {
                        id,
                        project: req.project,
                        card: req.card,
                        action: req.action,
                        pattern: req.pattern,
                        risk: req.risk,
                        preview: req.preview,
                        created_ms: now_ms(),
                        task_id: None,
                        attempt_no: None,
                    },
                    sender: tx,
                },
            );
            rx
        };
        rx.await.unwrap_or(ApprovalDecision::Reject {
            reason: Some("approval channel closed".to_string()),
        })
    }

    /// Queues a request without waiting and returns its ID (useful for tests/HTTP tooling).
    pub fn enqueue(&self, req: ApprovalRequest) -> (u64, oneshot::Receiver<ApprovalDecision>) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let id = state.next_id;
        state.next_id = state.next_id.saturating_add(1);
        let (tx, rx) = oneshot::channel();
        state.pending.insert(
            id,
            WaitingApproval {
                info: PendingApproval {
                    id,
                    project: req.project,
                    card: req.card,
                    action: req.action,
                    pattern: req.pattern,
                    risk: req.risk,
                    preview: req.preview,
                    created_ms: now_ms(),
                    task_id: None,
                    attempt_no: None,
                },
                sender: tx,
            },
        );
        (id, rx)
    }

    /// Queues a runner request and binds it to one immutable task attempt.
    pub fn enqueue_runner(
        &self,
        req: ApprovalRequest,
        task_id: String,
        attempt_no: u64,
    ) -> (u64, oneshot::Receiver<ApprovalDecision>) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let auto_allow = match state.mode {
            ApprovalMode::Auto => true,
            ApprovalMode::Assisted => {
                req.risk == ApprovalRisk::Low || state.allowed_patterns.contains(&req.pattern)
            }
            ApprovalMode::Manual => state.allowed_patterns.contains(&req.pattern),
        };
        if auto_allow {
            let (tx, rx) = oneshot::channel();
            let _ = tx.send(ApprovalDecision::Allow);
            return (0, rx);
        }
        let id = state.next_id;
        state.next_id = state.next_id.saturating_add(1);
        let (tx, rx) = oneshot::channel();
        state.pending.insert(
            id,
            WaitingApproval {
                info: PendingApproval {
                    id,
                    project: req.project,
                    card: req.card,
                    action: req.action,
                    pattern: req.pattern,
                    risk: req.risk,
                    preview: req.preview,
                    created_ms: now_ms(),
                    task_id: Some(task_id),
                    attempt_no: Some(attempt_no),
                },
                sender: tx,
            },
        );
        (id, rx)
    }

    /// Resolves a pending request by ID. Returns `None` when the ID does not exist.
    pub fn decide(&self, id: u64, decision: ApprovalDecision) -> Option<PendingApproval> {
        let entry = {
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            let entry = state.pending.remove(&id)?;
            if matches!(decision, ApprovalDecision::AllowSimilar) {
                state.allowed_patterns.insert(entry.info.pattern.clone());
            }
            entry
        };
        let _ = entry.sender.send(decision);
        Some(entry.info)
    }

    /// Resolves every pending approval for a card as `Reject` so stopping/resetting never hangs.
    pub fn cancel_for_card(&self, project: &str, card: &str) -> usize {
        let cancelled: Vec<WaitingApproval> = {
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            let ids: Vec<u64> = state
                .pending
                .iter()
                .filter(|(_, entry)| entry.info.project == project && entry.info.card == card)
                .map(|(id, _)| *id)
                .collect();
            ids.into_iter()
                .filter_map(|id| state.pending.remove(&id))
                .collect()
        };
        let count = cancelled.len();
        for entry in cancelled {
            let _ = entry.sender.send(ApprovalDecision::Reject {
                reason: Some("card stopped or reset".to_string()),
            });
        }
        count
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
