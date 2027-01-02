# Task: m7-03a-process-tracking

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [running-view](../flows/running-view.md)
**Depends on:** nothing

Read this brief, the flow file and [AGENTS.md](../../AGENTS.md). This task can start now. The process test already exists and is part of the contract; do not change it.

## Goal

Add one engine-neutral process lifecycle interface and its device-owned implementation. The host can attach Windows and Linux engine launches, classify only command-originating leftovers as Background, and stop a complete Background tree with start-time checks.

## Background

`core/agent` is the engine-neutral boundary. `core/host` is the only package allowed to know Windows Job Objects, Linux process groups, process creation times or process termination.

`core/host/tests/process.rs` uses a real copy of its own test executable. It proves the Windows, Linux, wrapper, shell-window and cleanup behaviour without a stand-in package.

## Files

Create or change only:

- `Cargo.lock`: dependency and feature updates made by Cargo.
- `core/agent/Cargo.toml`: enable tokio's `process` feature; add no dependency.
- `core/agent/src/process.rs`: neutral ownership, identity, attachment and lifecycle types.
- `core/agent/src/lib.rs`: only a `mod process;` and `pub use process::{...};` addition. Do not edit `AgentSpec` or `AgentEvent`.
- `core/host/Cargo.toml`: add `aic-agent`, and target-Windows `windows-sys = 0.61.2` with only the required features. Add no other dependency.
- `core/host/src/process.rs`: Job/process-group tracking, snapshots, classification, safe stopping and Drop-owned handles.
- `core/host/src/lib.rs`: only `mod process;` and `pub use process::{...};` additions.

Do not touch:

- Any test file or flow file.
- `core/pi/`, `core/server/`, `ui/`, `README.md`, `skills/`, `context/plan.md`.
- `AgentSpec`, `AgentEvent`, Pi session launch, HTTP routes or UI wiring.
- `Cargo.toml` at the workspace root.
- Any unrelated host quoting, SSH, file or folder behavior.

## Interface

Add this exact public surface to `core/agent/src/process.rs`:

```rust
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
```

`PreparedProcess` may add constructors/downcast helpers, but its public field stays opaque to engine code. Re-export all of these from `aic-agent`.

`core/host/src/process.rs` exposes:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessKind { Engine, Background }

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcessError {
    #[error("process is gone")]
    Gone,
    #[error("process is not tracked")]
    Untracked,
    #[error("{remaining} matching processes could not be ended")]
    StillRunning { remaining: usize },
    #[error("{0}")]
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSnapshot {
    pub kind: ProcessKind,
    pub id: String,
    pub name: String,
    pub owner: AgentProcessOwner,
    pub members: Vec<AgentProcessIdentity>,
    pub tracking: bool,
}

pub struct SystemProcessTracker;

#[async_trait::async_trait]
pub trait ProcessRegistry: Send + Sync {
    fn command_started(&self, owner: &AgentProcessOwner, command_id: &str, at_ms: u64);
    fn command_finished(&self, owner: &AgentProcessOwner, command_id: &str, at_ms: u64);
    fn snapshot(&self) -> Result<Vec<ProcessSnapshot>, ProcessError>;
    async fn stop_background(&self, id: &str) -> Result<(), ProcessError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessStopAction { Stop, Gone, NotOurs }

pub fn process_stop_action(
    stored: AgentProcessIdentity,
    observed: Option<AgentProcessIdentity>,
) -> ProcessStopAction;
```

`SystemProcessTracker::new() -> Result<Self, ProcessError>` is public. The type implements both `AgentProcessLifecycle` and `ProcessRegistry`.
`name` is the top-most process's file name, with any path and `.exe` removed.

## Rules

- Never change a test or flow file. Stop and say so if one looks wrong.
- Format only changed files with `rustfmt <file>`; never run `cargo fmt`.
- Add no dependency beyond `aic-agent` and target-Windows `windows-sys 0.61.2`. Use only the Foundation, JobObjects, Threading and ToolHelp features needed.
- Keep the existing target-Unix `libc` dependency in `core/pi`; do not move it in this task.
- Never alter `AgentSpec` or `AgentEvent`; m7-03b integrates these neutral types later.
- On Windows, create a Job Object per engine and assign it immediately after `spawn`. Do not set `KILL_ON_JOB_CLOSE`. Do not use `CREATE_SUSPENDED`.
- On Unix, prepare the command with a new process group. m7-03b will remove the duplicate process-group and kill code from `core/pi`.
- A Background process starts inside a shell window, or has a tracked ancestor already classified as Background. The ancestor rule covers a worker started by a dev server after the shell window closes.
- One Background row is the top-most process plus all tracked descendants. Other helpers remain Engine members.
- For every snapshot row, `members[0]` is the top-most process; descendants follow in deterministic PID order. `child_count` is calculated later as `members.len() - 1`.
- Before Background stop, rescan the tracked root and descendants. `Gone` members count as stopped; `NotOurs` members are skipped and never touched. Stop every `Stop` member.
- `process_stop_action(stored, Some(observed))` is `Stop` only when both PID and start time match, `Gone` for `None`, and `NotOurs` for a PID whose start time differs.
- Stop returns `Ok` when no matching tracked process remains. It returns an error only when matching processes could not be ended; the error names how many remain.
- Every ordinary process stop accepts only an opaque registry ID. Never expose a route or method that accepts an arbitrary PID.
- Force engine stop terminates the complete Job/process group. Ordinary engine end and orderly stop do not terminate classified Background.
- An attachment failure returns a valid `EngineProcess` with `tracking:false` and a non-secret diagnostic. It never prevents the card from working later.
- `snapshot` is structural: it returns identities and classification, not CPU or memory.
- Unsafe code is allowed only in `core/host/src/process.rs`. Each block needs a short reason why it is sound.
- Every Windows/job/process handle is owned by a Drop type that closes it on every path.
- Tests may use only processes they started. Poll with a deadline; do not use a sleep as the proof. Always clean up on assertion failure.
- Never put the underlying engine product name in user-visible text. Do not touch `README.md` or `skills/`.

## Out of scope

- Integrating into `AgentSpec`, `AgentEvent`, Pi, runtime, HTTP, console shutdown or UI.
- Shell command history and output tails.
- CPU, memory and network sampling.
- Changing the old SSH/File/Host behavior.
- Moving `libc` from `core/pi`.

## Check

Run from PowerShell at the repo root:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP "grid-cargo-m7-03a"
cargo test -p aic-host -p aic-agent
```

Done means every test, including the real-process cases in `core/host/tests/process.rs`, reports `test result: ok` and no `FAILED` line.

## Your plan

<Sub-agent: list your own steps as a checklist, then your questions and anything in this brief that looks wrong. Write no code yet.>

- [x] Add the exact neutral API in `core/agent/src/process.rs`, re-export it from `core/agent/src/lib.rs`, and enable tokio's `process` feature. Keep `AgentSpec` and `AgentEvent` untouched.
- [x] Add only `aic-agent` and target-Windows `windows-sys 0.61.2` to `core/host/Cargo.toml`, using the Foundation, JobObjects, Threading and ToolHelp features. Let Cargo update `Cargo.lock`; do not edit the workspace root manifest.
- [x] Implement the registry state and OS-neutral behavior in `core/host/src/process.rs`: owner/identity records, live and completed command windows keyed by owner and command ID, one opaque ID per Background row, retained ancestry/classification, and deterministic snapshots (`members[0]` is the top-most live member, remaining members are sorted by PID).
  - A member is Background only when its normalized start is in one of that owner's inclusive shell windows, or when a retained parent identity for the same engine was already Background. A child started later by a Background process inherits that row; an engine helper outside the window and with no Background ancestor remains Engine. A missing parent no longer prevents a process whose own start was in the window from being classified, while its retained identity keeps later descendants connected without treating a PID-only hit as ancestry.
- [x] Implement Windows preparation and attachment in the same file. `prepare` calls `CreateJobObjectW` and returns an RAII-owned job handle in `PreparedProcess`; it sets no `KILL_ON_JOB_CLOSE` and uses no suspended start. Immediately after spawn, `attach` borrows the `tokio::process::Child`'s process handle, calls `AssignProcessToJobObject`, reads the root start with `OpenProcess` plus `GetProcessTimes`, and stores the moved job handle on success. Assignment failure produces the required non-fatal `tracking:false` result and closes the prepared handle.
  - A Grid process already inside a terminal/CI job is assigned to Grid's nested job on Windows versions that support job nesting. If the outer job prevents assignment or nesting, attachment fails safely rather than trying breakaway; no code assumes the outer job can be queried or changed. `QueryInformationJobObject` therefore lists only Grid's inner job members, while its outer job remains independent. `TerminateJobObject` targets only the retained inner job; closing it still cannot kill members because `KILL_ON_JOB_CLOSE` is absent.
- [x] Implement Windows enumeration with `QueryInformationJobObject(JobObjectBasicProcessIdList)` for the authoritative member PID list. For each member use `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` and `GetProcessTimes` to normalize the FILETIME (100 ns since 1601) to Unix milliseconds; use `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` and `Process32FirstW`/`Process32NextW` to obtain the parent's PID. Pair a parent PID with an observed or retained start identity and never classify ancestry from a PID alone.
  - The all-FFI raw handles immediately become `Owned`/Drop types. The job prepared in `attach` is either moved into registry state or closed on failure. The registry closes retained job handles when an engine has ended and no tracked member remains, after successful force stop, when a snapshot prunes the last member, or on tracker drop. Tool-help and per-process handles close at the end of their operation. The borrowed `Child` handle is never closed; Grid only closes a handle returned by an API it owns. The replacement-tracker test proves closing a job handle leaves its Background process alive but makes the old opaque ID unrecognized.
- [x] Classify with the stored millisecond boundary contract despite different native precision. Windows FILETIME and command `at_ms` values are converted to Unix milliseconds by flooring, and shell-window comparisons are inclusive at both ends. This avoids rejecting a child begun in the same coarse millisecond as `command_started`/`command_finished`; the unavoidable same-millisecond ambiguity after finish is bounded to that one tick. Linux `/proc` clocks will be normalized the same way. Parent links retain the more precise native identity internally when available so a later PID-reuse race is not treated as the old parent.
- [x] Add the amended stop decision exactly as the public pure function: `Some` with equal PID and `started_ms` is `Stop`, `None` is `Gone`, and a different start is `NotOurs`. In `stop_background`, rescan the stored row/root and its descendants, pin/open every live candidate first, and call `process_stop_action` using each pinned candidate's start. `Gone` counts as already stopped and `NotOurs` is skipped; neither contributes an error.
  - On Windows, each matching candidate is opened once with `OpenProcess`, its start is read with `GetProcessTimes` on that same handle, and `TerminateProcess` is called on that same handle. The handle remains owned through termination verification and is then closed; no PID is reopened or killed between identity verification and termination. `WaitForSingleObject`/another bounded poll on the pinned handle or a fresh identity scan verifies completion. Only matching processes that still cannot be ended go into `ProcessError::Failed`, with a remaining count and no PID; an ordinary unknown opaque row ID is `Untracked`.
  - After the first stop pass, rescan matching tracked descendants so a child discovered in the final boundary pass is also ended, and stop returning `Ok` only after no matching tracked identity remains. Reused IDs and exited members are omitted from that remaining count and never receive a termination call.
- [x] Implement the Linux side behind `#[cfg(unix)]`: use `CommandExt::process_group(0)` in `prepare`; scan `/proc` process IDs, parent IDs, group IDs and field-22 start ticks for group members plus descendants retained by the registry; convert start ticks using the kernel clock tick rate and boot epoch. Use an owned Linux pidfd for ordinary matching-process termination (identity is checked while that pidfd pins the process and the signal is sent through the pidfd), and the new process group for force stop. Keep all Linux knowledge in `core/host/src/process.rs` and add only the review-approved target-unix `libc` dependency to `core/host`.
  - If `pidfd_open` is unavailable, attachment/stop must return a non-secret untracked or failed diagnostic rather than falling back to an unsafe PID-only `kill`. A force stop may use a group kill only while the stored engine PID/start is verified and still pinned, because m7-03b will retain the existing whole-group behavior for its timeout path.
- [x] Keep the engine end/forced-stop distinction explicit. `engine_ended` must not terminate its job/group and must keep a surviving Background lineage until it has no live members; `force_stop_tree` terminates the complete tracked job/group, and forgets that engine only after the force operation has completed. `snapshot` prunes exited engine/Background records, but never rediscoveries from an opaque ID or raw PID supplied by a caller.
- [x] Expose the host types with only `mod process;`/re-export additions in `core/host/src/lib.rs`; preserve all current SSH/file/folder behavior. Format only the files changed by this brief (not `cargo fmt`), run the exact PowerShell check command, and paste its actual output into Result. Record changed files, guarantees/limitations, and the m7-03b handover in Handover.

Questions / issues found in the authored material:

- The brief and `running-view.md` have now been amended, but `core/host/tests/process.rs` still names `stale_descendant_prevents_partial_background_stop` and expects an already-exited leaf to make the stop fail and leave the root alive; it also has no `process_stop_action` unit test yet. I plan for the amended brief/flow contract (`Gone` succeeds and the matching root is stopped), but must stop at Code if the test remains inconsistent rather than editing it.
- `running-view.md`'s amended step 10 is consistent with the brief, but its HTTP test bullet still says an identity-mismatched stop gives 409. That should be corrected by the author for the later HTTP milestone; this task will not touch it.
- `running-view.md` still requires `libc` to move from `core/pi` to `core/host`, while both the brief and its out-of-scope list explicitly forbid moving it in this task. I will follow the brief's file/dependency contract and keep any Linux FFI local to `core/host/src/process.rs`. Please confirm that is the intended resolution.
- This machine is Windows, so the Unix `cfg` branch cannot be exercised by the required Windows-only build. I will keep the portable pure decision/classification pieces covered by the Windows run, use `rustfmt` to parse the complete file, and attempt a no-install Linux target `cargo check` only if that target is already present; the handover will state plainly that Linux was or was not compiled here rather than claim it passed.
- The name of the outer engine job and the supported Windows version are not otherwise specified. The safe policy above is nested-job success when the host permits it and `tracking:false` on assignment failure; please correct this in Review if CI/terminal jobs must be handled differently.

## Review of plan

Approved, with these answers and corrections.

1. The test file was amended at 19:30: `stop_succeeds_after_a_descendant_has_exited` and `process_stop_action_protects_reused_pids` replace the old case. Re-read it before you code.
2. `libc` does not move in this task. Do not declare your own copies of Linux system calls either: m7-03b moves `libc` to `core/host`. For now the unix branch may add `libc` (the version already in Cargo.lock) as a target-unix dependency of `core/host`; `core/pi` keeps its own until then. This widens the brief's dependency list by that one line.
3. Nested jobs: your policy is right. Assign when Windows allows it, otherwise `tracking:false`.
4. While a command is still running, its processes are not Background yet. They turn into Background when `command_finished` arrives or the engine ends. Scan at `command_started`, at `command_finished` and at `engine_ended`, so parent links are seen while the parents still exist.
5. Two commands of one card can overlap. A process is inside a window when it started in any of them, and it turns Background only when no window that contains its start is still open.
6. Keep finished windows only as long as a tracked process could still fall into them, so a card that runs for days does not grow without limit.
7. No blocking call while a lock is held that `snapshot` or the event stream also needs. `stop_background` waits for process exit without holding the registry lock.
8. Verification after a stop is bounded: five seconds, then report how many remain.
9. Linux: run `cargo check --target x86_64-unknown-linux-gnu` only if that target is already installed; install nothing. Say plainly in the handover that it was not compiled if so.
10. CARGO_TARGET_DIR must be an absolute path under $env:TEMP, never a folder inside the repository.

## Result

Final required check:

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.09s
     Running unittests src\lib.rs (C:\Users\shuklava\AppData\Local\Temp\grid-cargo-m7-03a\debug\deps\aic_agent-fa6fc22013fbcf78.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\contract.rs (C:\Users\shuklava\AppData\Local\Temp\grid-cargo-m7-03a\debug\deps\contract-7e50ea1a7ce00dfd.exe)

running 2 tests
test stub_engine_satisfies_contract ... ok
test approval_types_round_trip_json ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\lib.rs (C:\Users\shuklava\AppData\Local\Temp\grid-cargo-m7-03a\debug\deps\aic_host-56c5dd0690732c33.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\host.rs (C:\Users\shuklava\AppData\Local\Temp\grid-cargo-m7-03a\debug\deps\host-ae2f184c651c17b5.exe)

running 17 tests

test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s

     Running tests\process.rs (C:\Users\shuklava\AppData\Local\Temp\grid-cargo-m7-03a\debug\deps\process-e4b6a6d181c4d378.exe)

running 13 tests
test process_helper ... ok
test process_stop_action_protects_reused_pids ... ok
test engine_end_with_an_open_command_preserves_a_stoppable_background_row ... ok
test classifies_only_shell_window_process_as_background ... ok
test dropping_job_handle_does_not_stop_background_process ... ok
test unknown_background_id_cannot_stop_any_process ... ok
test forced_engine_stop_terminates_the_job_object ... ok
test late_descendant_of_background_process_stays_in_same_row ... ok
test orderly_engine_end_keeps_background_until_the_child_ends ... ok
test stopping_background_stops_its_entire_tracked_tree ... ok
test stop_succeeds_after_a_descendant_has_exited ... ok
test ending_one_engine_preserves_another_engines_rows ... ok
test concurrent_snapshots_keep_one_stoppable_background_id ... ok

test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.11s

   Doc-tests aic_agent

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests aic_host

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

The completed `process-e4b6a6d181c4d378.exe` binary was then run fifteen times:

```text
run 1 exit=0 test result: ok. 13 passed; 0 failed; finished in 3.48s
run 2 exit=0 test result: ok. 13 passed; 0 failed; finished in 3.67s
run 3 exit=0 test result: ok. 13 passed; 0 failed; finished in 4.11s
run 4 exit=0 test result: ok. 13 passed; 0 failed; finished in 4.49s
run 5 exit=0 test result: ok. 13 passed; 0 failed; finished in 4.32s
run 6 exit=0 test result: ok. 13 passed; 0 failed; finished in 4.36s
run 7 exit=0 test result: ok. 13 passed; 0 failed; finished in 4.25s
run 8 exit=0 test result: ok. 13 passed; 0 failed; finished in 4.12s
run 9 exit=0 test result: ok. 13 passed; 0 failed; finished in 4.40s
run 10 exit=0 test result: ok. 13 passed; 0 failed; finished in 4.15s
run 11 exit=0 test result: ok. 13 passed; 0 failed; finished in 4.26s
run 12 exit=0 test result: ok. 13 passed; 0 failed; finished in 3.84s
run 13 exit=0 test result: ok. 13 passed; 0 failed; finished in 4.47s
run 14 exit=0 test result: ok. 13 passed; 0 failed; finished in 3.81s
run 15 exit=0 test result: ok. 13 passed; 0 failed; finished in 3.79s
```

Final helper check: `No m7-03a process helper processes are running.`

## Handover

- Changed: `Cargo.lock`, `core/agent/Cargo.toml`, `core/agent/src/process.rs`, `core/agent/src/lib.rs`, `core/host/Cargo.toml`, `core/host/src/process.rs`, `core/host/src/lib.rs`, and this brief.
- Windows: one per-engine Job Object, immediate post-spawn assignment, nested-job success or non-fatal `tracking:false`, complete member/parent scans, start-time checked Background stops on pinned process handles, safe Job-handle Drop without `KILL_ON_JOB_CLOSE`, and whole-job force stop.
- Linux: implemented new process groups, `/proc` start/parent/group scans, pidfd-pinned ordinary termination, and whole-group force stop. Only `x86_64-pc-windows-msvc` was installed, so the Unix target was **not compiled on this machine**. `rustfmt --edition 2021` parsed the complete file.
- Attachment limitations remain the assignment race immediately after spawn, disallowed nested assignment, and breakaway/escaped processes described in the flow. No background job is recovered after registry drop/restart.
- Review fixes: one observation now classifies a leftover, scans no longer sleep or yield, per-engine read failures preserve known rows without failing the machine-wide snapshot, attach scans only its new engine, and a dedicated scan mutex serializes write-back while preserving assigned opaque IDs. Windows job PID buffers grow on `ERROR_MORE_DATA`, all identities are collected before parent resolution, stop uses only query/terminate/synchronize access and continues after inaccessible members. The Linux `/proc`, pidfd and stop paths apply the same partial-scan and parent-resolution behavior.
- m7-03b remains responsible for integrating the neutral lifecycle into `AgentSpec`, `AgentEvent`, Pi session launch/end/timeout behavior, and the server/runtime/UI layers; it can then remove the duplicate process-group and kill logic from `core/pi` and move the reviewed `libc` dependency there instead of retaining both copies.

Lead check, 2027-01-01 20:20: 13 process tests pass, 6 further runs in a row pass, no helper left running. Read for identity checks, handle ownership, serialised scans and partial failures. Checked on Windows only; the Linux branch has never been compiled.
