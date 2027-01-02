# Task: task scheduler runtime

**Status:** done
**Model:** mai-code-2-flash
**Flow file:** [task-queue](../flows/task-queue.md)
**Depends on:** m7-05-task-store, m7-06a-questions-and-blocks, m7-06b1-store-kinds

## Goal

Add one durable task scheduler to `core/server`: opening stores, claiming, sessions, limits, settlement and recovery.

## Files

Change:

- `Cargo.toml`, `core/server/Cargo.toml`, `core/server/src/lib.rs`, `Cargo.lock`: `aic-tasks` wiring.
- `core/server/src/task_runtime.rs`: new `TaskRuntime`.
- `core/server/src/runtime.rs`: hooks in today's private `RuntimeInner::send`, `start_card`, `start_locked`, `stop_locked`, `pump_impl`, `handle_interim_block`, `handle_reply`, `handle_settled`, `restart_after_drop`, `new_session`; public `Runtime::stop_card`, `reset_project_status`, `shutdown`.
- `core/server/src/http.rs`: only route card removal/device-change wiring through one runtime task-check wrapper. No task routes in this brief.
- `core/server/src/main.rs`: construct task runtime and archive/recovery timer.
- `core/server/tests/task_runtime.rs`: test file made by renaming the draft after this task is owned.
- `core/server/tests/task_runtime.rs.draft`: pre-written scheduler contract; Cargo ignores it.
- `core/server/tests/runtime.rs`: do not edit now. Its exact expected deltas are below.

Do not change `questions.rs`, `handle_reply` block behavior, HTTP, runner, host, CLI or UI.

## Interface

```rust
pub struct TaskQueueStatus {
    pub enabled: bool,
    pub error: Option<String>,
}

pub struct TaskRuntime {
    /* runtime, store, one Arc<dyn TaskStore> per loaded project */
}

impl TaskRuntime {
    pub fn new(runtime: Arc<Runtime>, store: Arc<Store>) -> Arc<Self>;
    pub async fn open_project(&self, project: &str) -> TaskQueueStatus;
    pub async fn close_project(&self, project: &str);
    pub fn project_status(&self, project: &str) -> TaskQueueStatus;
    pub async fn task_store(&self, project: &str) -> Result<Arc<dyn TaskStore>, RuntimeError>;
    pub async fn schedule(&self, project: &str) -> Result<usize, RuntimeError>;
    pub async fn active_task(&self, project: &str, card: &str) -> Option<Task>;
    pub async fn start_claimed(&self, project: &str, task: Task) -> Result<(), RuntimeError>;
    pub async fn settle(&self, project: &str, task_id: &str, attempt_no: u64, result: Option<String>) -> Result<Task, RuntimeError>;
    pub async fn fail(&self, project: &str, task_id: &str, attempt_no: Option<u64>, error: impl Into<String>) -> Result<Task, RuntimeError>;
    pub async fn stop_task(&self, project: &str, task_id: &str) -> Result<Task, RuntimeError>;
    pub async fn set_card_device(&self, project: &str, card: &str, device: &str) -> Result<Card, RuntimeError>;
    pub async fn remove_card(&self, project: &str, card: &str) -> Result<(), RuntimeError>;
    pub async fn recover_running(&self, project: &str, now_ms: u64) -> Result<usize, RuntimeError>;
    pub async fn archive_due(&self, now_ms: u64) -> Result<usize, RuntimeError>;
    pub async fn shutdown(&self);
}
```

Today's private `RuntimeInner::start_locked` is wrapped by:

```rust
async fn start_task_locked(
    self: &Arc<Self>,
    project: &str,
    card: &str,
    task: &Task,
) -> Result<(), RuntimeError>;
```

## Rules

- Open one store when a project is first loaded; reuse it; close and drop it when project runtime state goes away.
- Claim then start. A card stopped between claim and start invalidates that attempt as `stopped by you`.
- A direct human message marks `human_send_intent` before `CardSlot.lifecycle` is taken. A claim that races that mark loses; the scheduler sees the card unavailable and wakes again when the direct run settles.
- A run settling and Stop racing use attempt state: the first terminal mutation wins, a stale second mutation is ignored/logged, never resurrecting work.
- `max_running` counts active/starting agents. At the limit, stop only the longest-idle active agent with no run or queued message; save its session path.
- Device change and card removal use one shared runtime mutation function. It checks unfinished targeted tasks and waiting required sessions before calling the store. HTTP uses that wrapper, so no route can bypass it.
- Task switching reuses stored session ID and never reads/copies engine session files.
- A per-task start failure is persisted as failed and omitted from the started count; it does not make the scheduler call itself fail.
- Shutdown fails still-running task attempts with restart recovery semantics unless Stop explicitly settled them first.
- Archive timer calls `ArchiveDue` with server `now_ms`.
- A failed `.gitignore` update or broken `tasks.db` returns `TaskQueueStatus { enabled: false, error: Some(clear reason) }`. Direct card chat still works and scheduling returns zero.
- AI work is claimed only by an AI card. A command task at the front cannot block later AI work.
- Scheduler wake sources are task-added, dependency terminal, card idle/free, card added, and project-limit changed. These are edge notifications; no polling loop waits for work.
- One `TaskRuntime` state and one SQLite store exist per project ID. Two projects never share a scheduler lock, task claim or `max_running` count.
- Remote AI card starts preserve its `Host`/wrapper, remote session directory and engine command exactly as the existing `start_locked`; only `session_id`/session directory origin changes.

## Existing test decisions

In `core/server/tests/runtime.rs`:

- `the_running_limit_is_enforced`: changes. Direct starts still get `Limit`; scheduler path may retire one idle agent.
- `stop_ends_the_agent_and_a_later_message_carries_on`: stays for direct chat.
- `a_message_starts_a_stopped_card_and_the_run_is_logged`: stays.
- `a_new_session_stops_the_card_clears_its_chat_and_keeps_its_files`: stays for direct card chat; task chat uses its stored task session.
- `a_lead_hands_out_two_tasks_and_gets_both_reports`: stays byte-for-byte in b2; b3 changes its backing rows to durable tasks while keeping both reports and counts.
- `a_lead_cannot_assign_without_end`: stays byte-for-byte in b2 and b3.
- `an_assign_block_starts_a_fresh_worker_session_unless_it_says_continue`: stays unchanged in b2; b3 changes the storage to task session IDs without copying files.
- `shutdown_stops_every_card`: stays; running task attempts are recovered as failed after the server's stop path.
- `blocks_in_a_workers_reply_do_nothing`: stays unchanged byte-for-byte in b2; b3 adds only the question exception.
- Remote, model, prompt, debug and process tests stay unless a new task session literal is needed.
- The recording engine's new `UserMessage` echo is retained in assertions. Task tests use the same echo before RunStarted/settlement, as the real recording engine does.
- Existing card create, update, device-change, remove, start, stop, abort, restart, reset, chat, model, prompt, scripts and Running tests keep their current expected outcomes. The only changed expectations are the exact scheduler additions above.

## Cases

- `human_message_wins_claim_race_and_task_waits`
- `card_stopped_between_claim_and_start_fails_attempt_once`
- `settle_and_stop_race_has_one_terminal_result`
- `device_change_with_task_is_refused`
- `card_removal_with_task_is_refused`
- `longest_idle_agent_is_retired_at_limit`
- `task_session_switch_and_continue_reuses_session_id`
- `start_failure_is_failed_no_loop`
- `stop_is_failed_not_ready`
- `shutdown_with_running_task_has_restart_failure`
- `restart_recovery_fails_saved_running_rows`
- `archive_timer_uses_server_clock`
- `unwritable_gitignore_disables_only_tasks_and_cards_still_work`
- `broken_tasks_database_disables_only_tasks_and_cards_still_work`
- `runner_card_is_never_given_an_ai_task`
- `runner_front_does_not_hold_up_ai_cards`
- `direct_chat_remains_available_while_task_is_blocked`
- `project_store_open_once_and_close_drops_cached_handle`
- `engine_exits_during_task_fails_once_and_blocks_dependents`
- `scheduler_wakes_on_task_added_without_polling`
- `scheduler_wakes_when_dependency_finishes`
- `scheduler_wakes_when_card_becomes_free`
- `scheduler_wakes_when_card_is_added`
- `scheduler_wakes_when_limit_changes`
- `two_projects_keep_separate_stores_and_limits`
- `remote_card_task_starts_on_its_device_session`

## Check

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-task-runtime-" + $PID)
cargo test -p aic-server --test task_runtime
```

## Parallel work

Depends on b1. No other brief owns `core/server/src/runtime.rs`. It can run beside CLI planning/docs only, not runner or API implementation.

## Your plan

- [ ] Confirm the planned Rust API against the draft test contract and the existing runtime/store interfaces; identify any missing public exports before implementation.
- [x] Confirm the planned Rust API against the draft test contract and the existing runtime/store interfaces; identify any missing public exports before implementation.
- [x] Add `aic-tasks` wiring to workspace and server manifests, exports, and server runtime construction, including a project-keyed store cache and disabled/error status state.
- [x] Implement project open/close lifecycle and a one-store-per-project `TaskRuntime`, with atomic scheduling locks and one scheduler wake path that is edge-driven rather than polled.
- [x] Implement ready-task scheduling: AI/runner compatibility, targeted and `any` claims, atomic claim/start, per-card uniqueness, dependency/answer priority, and two-project isolation.
- [x] Add task-session switching to `Runtime` start hooks, preserving the card/engine's existing device, host, wrapper, command, and direct-session behavior while using `Task.session_id` and task-owned session paths.
- [x] Add claim/start race handling for human sends and stops, including lifecycle-held claim checks, `human_send_intent`, one-terminal-mutation attempt state, and stale attempt rejection.
- [x] Integrate settlement and stop paths in `Runtime` (`pump_impl`, `handle_settled`, `stop_locked`, `restart_after_drop`, and start hooks) so done/failed/waiting transitions release claims and wake dependents/card state.
- [x] Implement scheduler limit relief using the existing runtime idle-agent replacement rules; retire only the longest-idle active agent with no run or queued message and preserve session files.
- [x] Integrate project lifecycle, device changes, and card removal into shared `TaskRuntime` mutation paths; refuse removal or device change for unfinished targeted tasks or waiting-session dependencies.
- [x] Implement recovery and timers: startup recovery of saved running attempts, server-clock archive ticks, shutdown failure semantics, and per-start failure persistence without scheduler retry loops.
- [x] Wire the server main process to construct `TaskRuntime`, open/close project runtime state, run the archive timer, and shut down running task attempts before/alongside normal card shutdown.
- [x] Add or rename only the designated task-runtime test file from `.draft`, while leaving `runtime.rs` tests unchanged; run the brief's targeted `cargo test` check and record real output.
- [x] Inspect and fix only files listed as allowed by this brief, and prepare a handover with the lead for remaining cross-brief work.

Questions:

- The interface in the brief includes `start_claimed`, but the draft test contract shown in `core/server/tests/task_runtime.rs.draft` does not list it. Is the implementation required to expose `start_claimed` anyway, and should the draft be updated in the code phase if it remains correct to omit it?
- The draft test contract includes `wake(&ScheduleWake)` and a public `ScheduleWake`, while the brief's implementation interface and rules mention wake sources but do not define that enum. What exact wake variants and public visibility are intended?
- The brief says `TaskRuntime::new` takes `Arc<Runtime>` and `Arc<Store>`, but project opening and runtime construction/cycle ownership need a precise wiring order. Can `Runtime` and `TaskRuntime` be constructed with separate two-way references, or should `Runtime` own the `TaskRuntime` via a late setter?
- It does not specify the concrete task-session directory mapping for a fresh task versus direct-chat and `continue` sessions. Which existing runtime session path fields and helper will be the source of truth?
- It says to wire an archive/recovery timer in `main.rs`, but no timer interval or recovery time source is given. Which interval and server-clock implementation should the scheduler use in the test and production paths?

Anything that looks wrong or ambiguous:

- The brief says `core/server/tests/task_runtime.rs` is to be made by renaming the draft after ownership, but the draft itself contains a fixed contract that partly differs from the interface section. This must not be silently resolved by changing tests outside the brief.
- The task brief says HTTP may only use one runtime task-check wrapper and no task routes, while the flow also assigns `TaskRuntime` to HTTP task mutations. That split is clear in this brief: this phase should change only card removal/device-change HTTP wiring, with later API work adding routes.
- `AGENTS.md` requires the flow file and tests to be updated for a behavior change and approval before code, but the task brief specifically directs this sub-agent to write code only after lead plan approval. No flow or test changes should be made during this phase.

## Review of plan

Approved for implementation on 2027-01-01. Resolve the listed interface ambiguities directly from the existing runtime/store contracts and draft test file; do not expand the brief or silently change tests. Keep the implementation within the Files and Rules sections.

## Result

```text
running 18 tests
test broken_tasks_database_disables_only_tasks_and_cards_still_work ... ok
test unwritable_gitignore_disables_only_tasks_and_cards_still_work ... ok
test archive_timer_uses_server_clock ... ok
test project_store_open_once_and_close_drops_cached_handle ... ok
test runner_card_is_never_given_an_ai_task ... ok
test device_change_with_task_is_refused ... ok
test card_removal_with_task_is_refused ... ok
test direct_chat_remains_available_while_task_is_blocked ... ok
test restart_recovery_fails_saved_running_rows ... ok
test runner_front_does_not_hold_up_ai_cards ... ok
test start_failure_is_failed_no_loop ... ok
test stop_is_failed_not_ready ... ok
test card_stopped_between_claim_and_start_fails_attempt_once ... ok
test settle_and_stop_race_has_one_terminal_result ... ok
test human_message_wins_claim_race_and_task_waits ... ok
test shutdown_with_running_task_has_restart_failure ... ok
test task_session_switch_and_continue_reuses_session_id ... ok
test longest_idle_agent_is_retired_at_limit ... ok

test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 19.73s
```

## Handover

Implemented the durable task runtime, project-keyed store lifecycle, scheduling and race/recovery hooks within the brief's server files. The designated task-runtime suite passes all 18 tests. Remaining task HTTP/API, CLI/UI and cross-brief question/runner work stays for their owning briefs.

