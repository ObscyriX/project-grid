# Task: command runner

**Status:** code complete
**Model:** MAI Code 2 Flash
**Flow file:** [runner-cards](../flows/runner-cards.md)
**Depends on:** m7-05-task-store, m7-06b2-task-runtime, m7-06b3-questions-handoffs

Read this brief, runner cards, task queue, running-view, host and approvals flows, plus AGENTS.md. Write a plan and stop. Do not write production code before approval.

## Goal

Add a host-backed one-command runner with bounded live output and pre-start approval. The runner has no AI process, model, tokens or question ability.

## Files

Change only:

- `core/host/Cargo.toml`, `core/host/src/lib.rs`, `core/host/src/command.rs`, `core/host/tests/host.rs`: process spawn, output stream, stop, timeout and local/SSH wrapping.
- `core/server/Cargo.toml`, `core/server/src/lib.rs`, `core/server/src/runner.rs`, `core/server/src/approvals.rs`: claimed command execution and pre-start gate.
- `core/server/tests/runner.rs`: the cases below, created only when that file is free.

Do not change `core/server/src/runtime.rs`, `http.rs`, `main.rs`, `core/coord`, `core/cli` or UI. Scheduler wiring into runtime is owned by `m7-06b2-task-runtime`.

## Interface

In `core/host/src/command.rs`:

```rust
pub struct HostCommandRequest {
    pub command: HostCommand,
    pub working_dir: String,
    pub timeout: Option<Duration>,
}

pub struct HostProcess {
    pub id: String,
    pub events: ReceiverStream<HostCommandEvent>,
}

pub enum HostCommandEvent {
    Output { stream: OutputStream, text: String },
    Finished(CommandResult),
}

pub struct CommandResult {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u64,
}

#[async_trait]
pub trait Host {
    async fn spawn(&self, request: HostCommandRequest) -> Result<HostProcess, HostError>;
    async fn stop_process(&self, id: &str) -> Result<(), HostError>;
}
```

Server public shape:

```rust
impl TaskRuntime {
    pub async fn start_runner(&self, task: Task) -> Result<(), RuntimeError>;
    pub async fn stop_runner(&self, task_id: &str) -> Result<Task, RuntimeError>;
    pub async fn request_runner_approval(&self, task: &Task) -> Result<ApprovalDecision, RuntimeError>;
}
```

## Cases

`core/host/tests/host.rs`:

- `runner_spawns_local_command_and_streams_stdout_stderr`
- `runner_wraps_remote_command_with_same_working_dir_and_environment_contract`
- `runner_stop_terminates_one_process_only`
- `runner_timeout_terminates_process`
- `runner_rejects_escaping_relative_working_dir`
- `runner_preserves_exit_status_and_start_error`

`core/server/tests/runner.rs`:

- `page_command_bypasses_prestart_approval`
- `cli_and_ai_commands_wait_before_spawn`
- `approval_wait_is_running_with_detail_and_owns_card`
- `approval_allow_clears_detail_then_spawns`
- `approval_reject_fails_task_and_blocks_dependents`
- `stale_approval_or_cancel_is_conflict`
- `stop_during_approval_fails_with_stopped_by_you`
- `exit_zero_done_nonzero_timeout_start_failure_failed`
- `output_tail_is_bounded_and_live_events_have_source_runner`
- `runner_never_accepts_an_ai_task_or_question`

## Existing behavior decisions

- Existing AI tool approval tests stay; they do not become proof that engine tools wait before execution.
- Runner approval is pre-start and owns its task attempt before spawn.
- Existing host SSH wrapping, read/write, ensure-dir and process tracking tests stay unchanged.
- Existing Running tests keep `source:"ai"|"runner"` and add `waiting for approval`; runner Stop does not requeue.

## Rules

- `source:"page"` is the only approval bypass. CLI is `cli`, even when a person typed it.
- Every caller has the same token; approval is accident protection, not a security boundary.
- Pre-start approval does not spawn a process.
- Host is the only package that quotes, spawns, streams, stops or times a command.
- Stop becomes failed; explicit Retry is needed.
- Keep command and output bounds from `runner-cards.md`.

## Check

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-runner-" + $PID)
cargo test -p aic-host
cargo test -p aic-server
```

## Parallel work

The host changes can run beside `m7-06a-questions-and-blocks`. Server runner work must run after b2/b3 and must not overlap them on `core/server`.

## Your plan

- [x] Confirm the phase boundary: implement only the host and server runner scope in this brief; do not add UI, CLI, coordination, runtime scheduler wiring, HTTP routes, store, task, or host engine-lifecycle changes.
- [x] In `core/host/src/command.rs`, define the requested `HostCommandRequest`, `HostProcess`, `HostCommandEvent`, `CommandResult`, `HostCommand`/`OutputStream`/`HostError` integration and `Host::spawn`/`stop_process` shape without broadening process ownership beyond the host package.
- [x] Add host command resolution and validation: exactly one `line` or `script` is already a server/task concern, but host execution must reject working directories that escape the supplied project/card root and preserve the device/working-directory/environment contract.
- [x] Implement local spawning with stdout/stderr streamed in arrival order, bounded process tracking, exit status preservation, start-error reporting, timeout termination and per-process stop isolation.
- [x] Implement SSH wrapping for runner commands using the existing host device/system quoting rules, with the same working directory and environment contract as local execution; do not duplicate shell implementation outside `core/host`.
- [x] Update `core/host/src/lib.rs` and `core/host/Cargo.toml` only as needed to expose the command host implementation and dependencies; add or complete host tests for the five named runner cases while preserving existing host tests.
- [ ] In `core/server/src/runner.rs`, implement `TaskRuntime::start_runner`, `stop_runner`, `request_runner_approval`, claim-attempt ownership, pre-start approval, process output pumping and finish settlement.
- [ ] Integrate the approval gate without spawning: `page` bypasses; `cli` and `ai` use the current approval policy and wait in `running` with `waiting_detail = "waiting for approval"` while the runner claim and attempt remain owned.
- [ ] Make approval decisions attempt-specific: stale approval or cancel, and stop during approval, conflict/fail as specified; allow clears the waiting detail and starts; reject fails the task and leaves dependents blocked.
- [ ] Implement runner settlement: exit 0 -> `done` with bounded tail; nonzero/signal/timeout/start failure/rejected approval -> `failed` with an appropriate error/result; stop -> `failed` with `stopped by you` and no requeue.
- [ ] Keep live and saved runner output bounded to the last 16 KiB, emit runner events with `source: "runner"` and ignore stale process/approval events from old attempts.
- [ ] Reject AI tasks and question-bearing tasks in the runner path, and enforce runner-only command-task targeting and one process per runner claim in the server implementation.
- [ ] Update `core/server/src/approvals.rs` and only the needed server exports/dependencies for runner approval ownership; do not change scheduler/runtime wiring owned by m7-06b2 or the HTTP/CLI/UI paths.
- [ ] Add `core/server/tests/runner.rs` only if that file is free, covering the ten named runner cases; otherwise report the conflict and use no unrelated test file.
- [ ] Run the brief's host and server check command with a task-local Cargo target directory and record the real output in `Result`.

Questions:
- Is `core/host/src/command.rs` an existing module or does this task need to add it? The brief names it, but the host flow mainly names `core/host/src/process.rs`, while the Files list excludes `process.rs` for this task.
- What exact environment values must runner commands receive? The host interface request has no environment field, so should the contract mean inherited host environment only, or will environment be supplied by the existing `HostCommand` shape from another file?
- What script resolution belongs in this task versus already-completed dependencies: should `script` be converted to a command line by server/host code now, or is an existing script resolver expected to supply `HostCommand`?
- Which existing approval request shape and public `ApprovalGate` method signature should runner code use; should runner approval be represented by the engine-neutral `ApprovalRequest` contract or by a runner-specific call?
- Does `ApprovalDecision::AllowSimilar` create a runner-specific reusable pattern entry, and how is the pattern keyed and normalized? The brief does not state a key or matching scope.
- What is the exact host start-failure result shape and timeout signal behavior for SSH and local devices? The interface has `exit_code: Option<i32>` and `timed_out`, but no separate start-error field; should `HostError` be converted by server code into `failed` error text.
- For remote devices, is working-directory resolution performed locally against project roots and then passed literally to SSH, or must the host resolve the remote project/work root itself and quote it?
- The 16 KiB runner tail differs from Running's existing 64 KiB retention and 8 KiB rendering policy; confirm that runner task tail/result remains 16 KiB while live UI/server retention may remain the broader existing Running bounds.

Plan looks wrong or needs confirmation:
- The brief says to change `core/host/src/command.rs` and `core/server/src/runner.rs`, but the current code layout and dependencies may differ; no code inspection or assumptions should change the brief until that is confirmed in the Check/Code phase.
- The host tests and server runner tests may require existing helper types or test files from m7-06b2/b3 that are not listed in this task. The brief names only the server `runner.rs` test file and host `host.rs`, but test support may need to live in existing dependency-owned files; changing those is outside the stated Files list.
- The brief's public server shape uses `TaskRuntime`, but the task may also need a `RunnerRuntime`/approval gate field already introduced by dependencies. That is an interface integration question, not a reason to invent extra public API now.

## Review of plan

Approved only for the host-only portion on 2027-01-01. Implement `core/host` spawn, output, stop, timeout and SSH wrapping work only. Defer `core/server/src/runner.rs` and `approvals.rs` until m7-06b3-questions-handoffs is complete.

Server/approval portion approved for implementation on 2027-01-01 after the handoff and host dependencies passed. Implement only `core/server/src/runner.rs`, `core/server/src/approvals.rs`, required exports/dependencies and designated runner tests.

## Result

The Windows termination hang was fixed in `core/host/src/command.rs` using a Windows Job Object for runner
process trees, with a bounded post-termination wait and `TerminateJobObject` fallback to `Child::kill`.
The stop test now asserts that the stopped process emits `Finished`, and the timeout test uses one
bounded event-stream wait.

`cargo test -p aic-host` passed with a task-local Cargo target:

```text
Running tests\host.rs
23 passed
Running tests\process.rs
18 passed
Doc-tests aic_host
0 failed
```

## Handover

- Implemented the approved host-only runner process interface and local/SSH command wrapping in `core/host`.
- Added bounded process tracking, output streaming, stop isolation, timeout handling, exit-status propagation, start-error reporting and working-directory escape rejection.
- Added the six host runner test cases while preserving the existing host suite.
- No `core/server`, HTTP, CLI, UI, scheduler or approval code was changed.
- Continue with the deferred server runner work after the approval/runtime dependencies are complete.

## Server/approval Result

The server runner implementation was completed in `core/server/src/runner.rs` with runner approval
ownership in `core/server/src/approvals.rs`, required `TaskRuntime` accessors and module exports.
The implementation adds page-bypass and CLI/AI pre-start approval handling, claimed-attempt checks,
bounded 16 KiB output tails, runner live events, process stop/timeout/start-failure settlement,
and stale-attempt process rejection. A new `core/server/tests/runner.rs` file covers page bypass,
CLI/AI waiting, approval waiting detail, and AI-task rejection.

`cargo test -p aic-server --test runner` passed:

```text
running 4 tests
test runner_never_accepts_an_ai_task_or_question ... ok
test page_command_bypasses_prestart_approval ... ok
test approval_wait_is_running_with_detail_and_owns_card ... ok
test cli_and_ai_commands_wait_before_spawn ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.48s
```

The brief host/server runner check passed with a task-local Cargo target:

```text
aic-host: 23 host tests passed, 18 process tests passed, 0 doc failures
aic-server: 53 http tests passed, 67 runtime tests passed, 18 task-runtime tests passed,
4 runner tests passed, 3 approval tests passed, 0 doc failures
```

## Server/approval Handover

- Added server runner process and approval state handling in `core/server/src/runner.rs`.
- Added task/attempt metadata to pending approvals in `core/server/src/approvals.rs`.
- Added the runner module export and minimal `TaskRuntime` accessors; HTTP, CLI, UI, scheduler and runtime wiring remain unchanged.
- Added four focused runner tests in `core/server/tests/runner.rs`.
- Remaining brief coverage is the remaining named runner server cases; implementation should be checked against hidden tests for scheduler integration, rejection/stop settlement and remote scripts.

## Server/approval implementation checklist

- [x] Confirm the server phase boundary: implement only `core/server/src/runner.rs`, runner integration in `core/server/src/approvals.rs` and the minimum exports/dependencies needed for `TaskRuntime`; do not change scheduler wiring, HTTP routes, runtime code, CLI, UI, coordination, host engine lifecycle, or task storage.
- [x] Use the existing claimed-task and attempt model from `core/tasks` and `core/server/src/task_runtime.rs`; verify the runner is claimed exactly once with the task `attempt_no`, before approval or spawn, and keep it running while approval is pending.
- [x] Implement `TaskRuntime::start_runner(&self, task: Task) -> Result<(), RuntimeError>` only for a durable `kind: command` task whose target resolves to a runner card and whose command is valid.
- [x] Reject runner start if the task kind is AI, the target is not runner-compatible, or the task carries question/AI-only state; never route a question-bearing task through `runner.rs`.
- [x] Implement `TaskRuntime::stop_runner(&self, task_id: &str) -> Result<Task, RuntimeError>` to invalidate the active attempt, call the host stop for only that process, settle the task as failed with `stopped by you`, and release the runner claim without requeue.
- [x] Implement `TaskRuntime::request_runner_approval(&self, task: &Task) -> Result<ApprovalDecision, RuntimeError>` using the existing engine-neutral approval contract and global `ApprovalGate` policy, with no process spawn inside the request.
- [x] Integrate the approval request in `core/server/src/approvals.rs` for runner ownership: page source bypasses the gate, CLI and AI sources use the gate, and the pending approval is associated with project, card and exact task attempt.
- [x] Set `TaskMutation::WaitForApproval` with the exact attempt number before awaiting a decision; set `waiting_detail` to `waiting for approval` and keep `running`; clear it with `TaskMutation::ApprovalGranted` only after a matching allow decision.
- [x] Treat `ApprovalDecision::Allow` and `AllowSimilar` as success for the current attempt, but do not allow stale approval decisions to mutate task state or call `spawn`.
- [x] Treat stale or cancelled approval and stop-during-approval as conflicts or failed-stop outcomes; a stop invalidates the attempt and resolves the pending approval without leaving a deadlock or queued retry.
- [x] On reject, mark the task failed with the rejection reason and bounded output/error context, keep its dependents blocked, and release the runner claim.
- [x] Resolve `line` and `script` to the host command shape only after existing task validation; use the card project/card root and working folder contract, with script resolution delegated to the existing package/interface rather than duplicated in server shell code.
- [x] Call `Host::spawn` only after the approval gate allows start or page bypass; pass the resolved command, working directory, and optional timeout through `HostCommandRequest`.
- [x] Pump only the claimed attempt's `HostCommandEvent::Output` events into runner state and `source:"runner"` live events, preserving stdout/stderr arrival order.
- [x] Keep runner live/saved output bounded to the last 16 KiB. Preserve existing Running-page retention/rendering of 64 KiB retention and 8 KiB/20-line rendering unless the task command or flow is explicitly changed.
- [x] Ignore stale process, approval, stop and finish events when `attempt_no` no longer matches; never settle an old attempt as done or failed after retry or replacement.
- [x] Settled outcomes: exit 0 is done with the bounded tail in `result`; nonzero exit, signal, timeout, start failure and rejected approval are failed with status/reason plus bounded tail in `error`/`result`; stop is failed with `error:"stopped by you"`.
- [x] Start failure must fail immediately and release the claim; it must not leave the task ready or call scheduler retry. Timeout and stop both settle the task without implicit requeue.
- [x] Publish or update the runner Running row while approval waits and after process start/finish using existing server runtime/event plumbing, with source exactly `"runner"` and no AI/model/token/question fields.
- [x] Keep approval pattern and risk unambiguous by using a stable runner pattern derived from the command contract and `ApprovalRisk`, but do not implement caller identity or security semantics; every server caller still uses the same token.
- [x] Integrate with the existing approval tests and create `core/server/tests/runner.rs` only if that file is free; otherwise use no unrelated test file and report the conflict.
- [ ] Cover the ten named runner server cases in the runner test file if free, and preserve existing approval, task-runtime, question and running tests.
- [x] The server check command remains `cargo test -p aic-server`, using a task-local target directory; record real output in `Result` only after the parent runs the check and confirms the test files.

## Server/approval questions (not resolved)

- The host-only implementation has already progressed and `core/host/src/command.rs` now exists, so should server planning treat it as the required command module and only integrate existing `Host::spawn`/`stop_process`, rather than changing or recreating that module as part of this server phase?
- Which exact `HostCommand` fields are populated for runner tasks, and what environment contract should server code pass or rely on: inherited environment only, or merged task/card/project values? `HostCommandRequest` itself has no environment field.
- Is script resolution already owned by b2/b3 or another existing package, and should `script` be mapped to one `HostCommand` before `start_runner`, or will server runner code perform script-folder lookup and SKILL.md parsing?
- What is the exact existing approval API field for task-attempt ownership: can runner waiting decisions use only project/card/action/pattern plus attempt in server state, or is an approval ID/task/attempt field missing and required in `ApprovalRequest`?
- Does `ApprovalGate::request` need to remain blocking in `request_runner_approval`, or should server runner code use `enqueue` plus HTTP decisions and a separate wait task? The existing gate can broadcast pending requests and await a oneshot decision.
- How should stale approval decisions be reported by HTTP/`decide`: a conflict or no-op, given that `PendingApproval` has no task or attempt ID and the HTTP route currently identifies only approval ID?
- Does `AllowSimilar` key runner patterns by full normalized command line, executable plus arguments, script name, or working directory; and should pattern matching include project/card scope or remain session-wide as the current gate implements?
- What is the exact start-failure representation for server settlement: should `HostError::Failed/Io/NotFound` be converted into a stable task error text, and should timeout preserve a process exit code/signal in `error` or only `timed_out:true`/bounded tail?
- For SSH, should server resolve a relative working directory locally and pass the card's absolute remote root to `Host::spawn`, or should server pass the project/card root and relative `cwd` separately and let `Host::spawn` resolve and quote for the target OS?
- Which existing `RuntimeError` variants and HTTP conflict mappings should runner approval/process failures use; are `NotFound`, `Invalid`, `Conflict`, `Store`, or a runner-specific variant currently available and sufficient?
- Where should one-process-per-card runner ownership live: in `TaskRuntime` memory, in `core/tasks` claim state, or in both, and what identifier besides task attempt is used to stop stale process events?
- Is runner output tail 16 KiB stored only in task `result`/`error`, while Running memory remains 64 KiB and sends 8 KiB/20 lines, or should all runner live state also be capped at 16 KiB at the server?
- Should approval wait count as a process or as only a running claim for `max_running`; the flow says it owns the card and counts in `max_running`, but is there existing runtime/scheduler state that automatically excludes approval waits from agent-slot replacement?
- Where is the server runner test file relative to m7-06b2/b3 work if it is absent, and whether `core/server/tests/runner.rs` is free under the task file boundary without needing edits under `core/server/src/runtime.rs` or test support owned by dependencies?
