# Task: m7-03b-running-core

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [running-view](../flows/running-view.md)
**Depends on:** `m7-01-prompts-core` and `m7-03a-process-tracking`

Read this brief, the flow, both completed dependencies and [AGENTS.md](../../AGENTS.md). The current base has no `replace_system_prompt`; `Card.kind` already exists and a runner card has no engine. Only AI cards are integrated by this task. Runner rows come in m7-06c; keep `source: "ai" | "runner"` ready without adding runner logic. Do not start until both dependencies pass their checks. This task supplies the API shape m7-04 consumes.

## Goal

Connect the device process lifecycle to every local engine, maintain bounded machine-wide shell history, serve the Running snapshot and opaque stop route, preserve wrapper-safe forced stop, and print surviving Background roots at shutdown.

## Background

The neutral lifecycle and host registry come from m7-03a. `core/server` is the only composition root, so it creates one `SystemProcessTracker` and passes trait objects down.

The engine package keeps concrete engine protocol knowledge. It receives only opaque `AgentProcessOwner` and `AgentProcessLifecycle` values and never sees Windows or Linux process APIs.

## Files

Change only:

- `core/agent/src/lib.rs`: add the two `AgentSpec` fields and one `AgentEvent` variant below.
- `core/pi/Cargo.toml`: remove the now-duplicate target-Unix `libc` dependency; `libc` already belongs to `core/host`.
- `core/pi/src/session.rs`: lifecycle prepare/attach/end, attach-failure event, orderly stop and host force-tree stop.
- `core/pi/src/engine.rs`: pass lifecycle values and translate session tracking failure.
- `core/pi/src/translate.rs`: if `EventKind::ProcessTrackingFailed` is used, map it without exposing concrete process details.
- `core/server/src/runtime.rs`: running shell/recent memory, command windows, tracking state, process registry snapshots and stop calls.
- `core/server/src/http.rs`: `/api/running`, opaque process-stop route and process metrics sampling.
- `core/server/src/main.rs`: create one tracker, inject it into runtime and print surviving Background roots at shutdown.

Do not touch:

- Any test file or flow file in this task.
- `core/agent/src/process.rs`, `core/host/`, `README.md`, `skills/`, `context/plan.md`, `ui/`.
- Prompt text, prompt routes, unrelated engine resolution, SSH, storage or runner task transitions.
- The test files named in “Deferred tests”; the lead will request them after the other agents finish.

## Interface

Add to `AgentSpec`:

```rust
pub process_owner: Option<AgentProcessOwner>,
pub process_lifecycle: Option<Arc<dyn AgentProcessLifecycle>>,
```

Keep every existing field. `Default` uses `None`.

Add to `AgentEvent`:

```rust
ProcessTrackingFailed { text: String },
```

Use serde snake-case, so the wire type is `process_tracking_failed`.

`RuntimeOptions` already has `stop_grace`. Add the composition and timeout fields:

```rust
pub process_lifecycle: Option<Arc<dyn AgentProcessLifecycle>>,
pub process_registry: Option<Arc<dyn ProcessRegistry>>,
pub ask_once_timeout: Duration,
pub device_check_timeout: Duration,
```

The two trait objects are `None` in `with_pi`; the server program supplies the same concrete `SystemProcessTracker` as both. The existing `stop_grace` stays 5 seconds, `ask_once_timeout` defaults to 180 seconds, and `device_check_timeout` defaults to 20 seconds. The latter two fields let controlled tests shorten only the wait without changing production behavior.

`PiSession::start` keeps the existing return pair and gains optional lifecycle input:

```rust
pub async fn start(
    cmd: LaunchCommand,
    process_owner: Option<AgentProcessOwner>,
    process_lifecycle: Option<Arc<dyn AgentProcessLifecycle>>,
) -> Result<(PiSession, UnboundedReceiver<SessionEvent>), PiError>
```

The runtime server types serialize exactly as:

```rust
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunningSource { Ai, Runner }

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunningResult { Success, Error, Stopped }

#[derive(Serialize, Deserialize)]
pub struct RunningShell {
    pub id: String,
    pub source: RunningSource,
    pub project_id: String,
    pub project_name: String,
    pub card_id: String,
    pub card_name: String,
    pub device_id: String,
    pub command: String,
    pub started_ms: u64,
    pub output_tail: String,
    pub state: String,
}

#[derive(Serialize, Deserialize)]
pub struct RunningBackground {
    pub id: String,
    pub name: String,
    pub pid: u32,
    pub child_count: usize,
    pub cpu_percent: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub started_ms: u64,
    pub project_id: String,
    pub project_name: String,
    pub card_id: String,
    pub card_name: String,
}

#[derive(Serialize, Deserialize)]
pub struct RunningEngine {
    pub id: String,
    pub state: String,
    pub pid: u32,
    pub tracking: bool,
    pub cpu_percent: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub started_ms: u64,
    pub project_id: String,
    pub project_name: String,
    pub card_id: String,
    pub card_name: String,
}

#[derive(Serialize, Deserialize)]
pub struct RunningRecent {
    pub id: String,
    pub source: RunningSource,
    pub result: RunningResult,
    pub project_id: String,
    pub project_name: String,
    pub card_id: String,
    pub card_name: String,
    pub device_id: String,
    pub command: String,
    pub started_ms: u64,
    pub finished_ms: u64,
    pub duration_ms: u64,
    pub output_tail: String,
}

#[derive(Serialize, Deserialize)]
pub struct RunningSnapshot {
    pub generated_ms: u64,
    pub shells: Vec<RunningShell>,
    pub background: Vec<RunningBackground>,
    pub engines: Vec<RunningEngine>,
    pub recent: Vec<RunningRecent>,
}
```

Expose:

```rust
pub async fn Runtime::running_snapshot(&self, metrics: bool)
    -> Result<RunningSnapshot, RuntimeError>;
pub async fn Runtime::stop_background(&self, id: &str)
    -> Result<(), RuntimeError>;
pub fn Runtime::shutdown_background_lines(&self)
    -> Result<Vec<String>, RuntimeError>;
```

HTTP:

```text
GET  /api/running
GET  /api/running?metrics=true
POST /api/running/processes/{id}/stop
```

The normal body has exactly `RunningSnapshot`; structural calls leave process metrics `null`. The stop route has no body and returns 204.
On failure, an identified tree that still has `n` matching live processes returns 500 `{"error":"could not stop N tracked processes","remaining":N}`. Unknown IDs return 404; PID reuse is not an error.
`ProcessError::StillRunning { remaining }` is the only error that supplies `remaining`; other registry errors return `{"error":"<registry text>"}` with no number.

## Rules

- Never change a test or flow file. Stop and report if a test or flow disagrees with this brief.
- Format only changed Rust files with `rustfmt <file>`; never run `cargo fmt`.
- Add no dependency. `core/pi` must lose its duplicate `libc`; `libc` and `windows-sys 0.61.2` are already owned by `core/host`. `core/pi` does not gain a direct `aic-host` dependency.
- `core/pi` knows only the neutral lifecycle. All Job, process-group, PID, creation-time and termination knowledge stays in `core/host`.
- A local engine gets an owner/lifecycle. A remote wrapped engine gets neither.
- A runner has `Card.kind = Runner`, no engine and no `AgentSpec`; this task does not create a Shell row for it. Runner integration remains owned by m7-06c.
- Attach is advisory: `ProcessTrackingFailed` does not end the session or fail start. Runtime logs `process.track_failed`, writes one warning notice to the card and marks `tracking:false`.
- A shell is a tool event with a non-empty string `command` or `cmd`. Store at most 4,096 bytes of command, 64 KiB of per-run output, and 100 recent commands.
- AI Shell and Recent IDs are exactly `ai:<project>:<card>:<call_id>`. Two cards with one command and one card with two commands therefore remain distinct.
- Consecutive `ToolOutput` values replace each other because each carries the whole output so far; they are never concatenated.
- Send no more than the last 8 KiB and last 20 output lines.
- Call `command_started` and `command_finished` for the exact card and opaque tool/task ID. The host owns the shell-window classification.
- A runner stop is command-only and its task becomes failed with `stopped by you`; never requeue from this flow. `runner_finished` marks this with `stopped:true`; do not infer it from output text.
- Normal stop closes engine input and waits for grace. Forced stop calls the host whole-tree operation so a `cmd` wrapper cannot leave the real engine unseen.
- An orderly stop can leave only host-classified Background. Forced stop ends the Job/process group, including Background.
- Engines sum CPU/memory over engine-owned members. Background sums one top-most process plus its descendants.
- A `ProcessSnapshot.name` is the top-most process file name without path or `.exe`; shutdown lines use it with project and card names.
- A User Chat engine serializes `state:"running"` while its turn is active and uses `card_id:"chat:<id>"`, `card_name:"User Chat"`.
- A background stop first goes through `ProcessRegistry::stop_background`; never expose or read a caller PID. Exited members and reused PIDs are skipped. 500 is used only when matching processes remain after the stop, and the error names the count.
- The strip's structural `GET /api/running` must not refresh process CPU. Only `metrics=true` refreshes process metrics, and only the open Running page sends it.
- Use the existing persistent `sysinfo::System` in `core/server`; no new crate or sampler for machine totals.
- Command and output tails must never be copied into the debug log.
- Console shutdown prints each surviving Background root: name, PID, child count, project, card and started time. It does not print command or output.
- After this server exits, old registry IDs and old background processes are not rediscovered or tracked.
- Never name the underlying engine product in visible text. Do not touch `README.md` or `skills/`.

## Out of scope

- New disk history, interactive terminal input or arbitrary process inspection.
- CPU work outside the existing server sampler.
- Rewriting runner task storage semantics or adding runner APIs.
- UI state/components.
- Real-engine verification.

## Deferred tests

Do not edit these files now. Each later test request must prove:

- `core/pi/tests/pi_session.rs`: prepare/attach calls; attach failure still gives a working session and `ProcessTrackingFailed`; ordinary stop; wrapper-safe force-tree stop after grace; engine-ended notification.
- `core/pi/tests/pi_engine.rs`: local owner/lifecycle hand-off; remote omission; tracking-failure event translation; no process OS shape in the adapter.
- `core/server/tests/runtime.rs`: shell `command`/`cmd` selection; bounds; 100 all-project Recent; old live sequence handling; AI abort result; runner `stopped` drives the result and remains failed/no requeue; remote shell without local process rows; attach failure notice and `tracking:false`; engine and Background aggregate ownership; orderly versus forced stop.
- `core/server/tests/http.rs`: exact all-project JSON for AI cards, including `tracking` and child count; structural metrics stay null; `metrics=true` samples; unknown IDs return 404; exited or reused members are skipped; matching members that remain return 500 with a count; opaque Background tree stop returns 204; shutdown output excludes command and output; no output in debug logs. Keep the serialized `source` enum ready for the later runner addition.

## Check

Run from the repo root:

```powershell
cargo test --workspace
```

Done means every test binary reports `test result: ok` and no `FAILED` line.

## Your plan

<Sub-agent: list your own steps as a checklist, then your questions and anything in this brief that looks wrong. Write no code yet.>

- [x] Extend only `core/agent/src/lib.rs` with the two `AgentSpec` lifecycle fields and `AgentEvent::ProcessTrackingFailed`, preserving `Default` behavior and every existing field. Add no process detail to the neutral layer.
- [x] Integrate the opaque lifecycle in `core/pi/src/session.rs`:
  - `start` will call `prepare` before spawn, call `attach` immediately after spawn, retain the returned `EngineProcess`, and enqueue `EventKind::ProcessTrackingFailed` as the first session event when requested. A failed attach remains usable with `tracking:false`.
  - The session supervisor will call `engine_ended` exactly once on every observed exit (orderly, forced or crash). A graceful stop closes stdin and waits for the caller's existing grace; on timeout it calls `force_stop_tree` and then waits for the child/status exactly as today, returning `None` when forced.
  - Keep the direct `child.start_kill` only as the fallback when no usable lifecycle/tree was supplied; remove `kill_process_tree` and the target-Unix `libc` dependency from `core/pi`. This removes all Job/group/PID knowledge from the engine adapter.
- [x] Update `core/pi/src/engine.rs` and `translate.rs`: destructure and pass owner/lifecycle only when the command is local and unwrapped; a wrapped/remote spec receives neither even if neutral values were present on input. Translate `EventKind::ProcessTrackingFailed` to `AgentEvent::ProcessTrackingFailed`; include the new event in tap/exit matching without exposing a concrete product or OS identity.
- [x] Wire lifecycle composition in `core/server/src/runtime.rs`:
  - Add the two optional `RuntimeOptions` trait objects, leave `with_pi` at `None`, and create the real `SystemProcessTracker` once in `core/server/src/main.rs`, supplying the same `Arc` as lifecycle and registry.
  - In both card starts and local User Chat starts, set a local owner and lifecycle. Ordinary remote/wrapped cards receive neither. Plan the User Chat owner as a synthetic card-independent ID (`chat:<chat_id>`) so the root remains trackable and force-stop safe without pretending it is a stored card.
  - Local device checks will use the neutral lifecycle directly around their short-lived `--version` child (prepare, attach, ended); the existing 20-second timeout will force the tracked tree, while remote checks remain SSH-owned and untracked. A tracking attach failure cannot turn a device check or User Chat failure into a start failure.
- [x] Add machine-wide Running memory to `RuntimeInner`, separate from any card's `CardData`, with bounded `ShellCommand` records keyed by `(project, card, call_id)` and a newest-first Recent list. Keep `RunningSource::Ai`/`Runner`, `RunningResult`, and every exact serialized type from the brief ready for later runner integration.
- [x] Feed the Running memory from the single ordered card event pump:
  - `ToolStarted`: immediately add a shell only when `args["command"]` or `args["cmd"]` is a non-empty string (no tool-name allowlist); prefer `command`, fall back to `cmd`, keep an UTF-8 prefix of at most 4,096 bytes.
  - `ToolOutput`: update that live tail; `ToolFinished`: replace the tail with the final result, if present, and finish with `Success` or `Error`.
  - `RunSettled { aborted:true }`, a planned card stop, engine exit/crash, or the event stream closing will finish any still-open shells exactly once, removing them from Shells and moving them to Recent. Normal settle/error attribution is applied without leaving a row forever; remote drops follow the crash/error path.
  - A `command_started` marker is emitted at `ToolStarted`; the matching `command_finished` marker is emitted only once on the first terminal path. No marker is issued for a non-shell tool.
- [x] Make process-window events asynchronous to card delivery. Add a dedicated Runtime-owned unbounded tracking worker with `Started`, `Finished`, `Snapshot` (replying with rows) and `Stop` messages. The pump sends `Started`/`Finished` and continues without awaiting OS scans; this one worker consumes messages in event order, moves the synchronous registry scan calls to `spawn_blocking`, and uses a snapshot barrier to process earlier markers before reading rows. The worker serializes stop/snapshot operations and never holds a card, slot, event or runtime-name lock while scanning/waiting.
- [x] Bound strings at UTF-8 boundaries:
  - command state stores a character-safe prefix up to 4,096 bytes;
  - live/recent output stores a character-safe suffix up to 64 KiB, dropping whole old code points rather than slicing mid-character;
  - snapshot output is a further suffix of at most 8 KiB and at most 20 lines;
  - no command/output is sent to the debug log.
- [x] Build `Runtime::running_snapshot(metrics)` from non-blocking copies:
  - first copy project/card names and AI shell/recent memory under short, independent locks;
  - ask the tracking worker for process rows and do not walk arbitrary processes;
  - map `ProcessSnapshot` members to exact Background/Engine rows, with root `members[0]`, `child_count = len-1`, owner names from stored project/card data, and AI engine state from a copied `CardStatus`;
  - remote cards remain in Shell/Recent with their device ID but receive no local Engine/Background rows; Runner rows remain absent until m7-06c although the enum is serialized-ready.
- [x] Add process resource enrichment in `core/server/src/http.rs` using the existing persistent `ResourceSampler::system`, refreshed only for listed PIDs:
  - structural `/api/running` always returns `null` CPU/memory;
  - `?metrics=true` queues the selected refresh on `spawn_blocking` and reads CPU/memory outside an async-worker thread;
  - retain prior per-process CPU samples in the persistent `System`; a first unseen PID is primed and returns `null` CPU rather than a fake cold 0% value, while memory can be returned immediately. Subsequent samples aggregate CPU and resident memory across each row.
  - Keep the sampler mutex and card/runtime locks in separate scopes, so a slow sampler cannot hold the card-start or running-state lock. Decide with the author whether `Runtime::running_snapshot(true)` must itself sample or whether HTTP is intentionally the sole owner of metric enrichment.
- [x] Add `POST /api/running/processes/{id}/stop` with decoded opaque IDs and no PID input. Route `Runtime::stop_background` through the tracking worker, map `Untracked` to 404 `process is not tracked`, map a matching remainder to 500 `{"error":"could not stop N tracked processes","remaining":N}`, and return 204 for exited/reused/matching members all resolved.
- [x] Preserve forced-stop behavior and stop semantics:
  - card stop remains the existing close-input/wait-grace/force-host-tree path;
  - User Chat uses the same configured `stop_grace` for send failure, abort, timeout and normal end;
  - local device checks use the existing 20-second ceiling, then force the whole tracked tree;
  - orderly stop may leave Background; forced stop includes it; no direct OS process call remains in `core/pi`.
- [x] Shutdown: stop cards with the existing grace, then take one final structural process snapshot and print only surviving Background roots (process name, root PID, child_count, project/card identifiers and names, and start time) to stderr. Print neither command nor output, call old registry IDs untracked after exit, and do no rediscovery on restart.
- [x] Preserve lock order as `running state -> released`, `slot data -> released`, `store/name lookup -> released`, then tracking worker/resource sampler as needed. Never acquire `slots` plus `slot.data` for an await, never scan while the card lifecycle or event lock is held, and never wait for a stop/scan reply while holding a Running-memory or card lock.
- [x] Re-read the authored `core/pi/tests` and `core/server/tests` after the plan review, format only files changed by this brief with `rustfmt <file>`, run `cargo test --workspace`, paste the real output, and hand over the API shape, stop behavior and any deferred tests that remain.

Questions / issues found:

1. The brief requires `Runtime::running_snapshot(metrics: bool)`, but the existing persistent `sysinfo::System` belongs to `core/server/src/http.rs` while Runtime has no sampler. I plan HTTP-side enrichment for `metrics=true` and nulls from Runtime; please confirm or move the sampler behind a small runtime-owned method/callback in Review.
2. Attach failure can mark a card `tracking:false`, but `AgentProcessOwner`/`EngineProcess` is retained inside PiSession and `ProcessRegistry::snapshot` cannot necessarily return a row for an untracked engine. The exact RunningEngine requires PID/start time, so please confirm that `tracking:false` means “omit the engine row if host never registered it” for this milestone (the current test only asserts that any returned engine rows are false), or specify a neutral way to expose that identity.
3. User Chat and device checks are not stored cards. I plan synthetic owner IDs and force-tree cleanup, but exclude their Engine/Background rows from the card-oriented API unless explicitly specified; please confirm that synthetic engines should be shown and what `card_name`/device_id they should use.
4. `core/server/src/lib.rs` is not in the allowed file list, so the new public Runtime types will be reachable as `aic_server::runtime::...` but not re-exported as `aic_server::RunningSnapshot`. The HTTP tests currently use JSON only. Please correct either the file list or the expected import contract.
5. The current flow still says `ProcessRegistry::snapshot` failures return HTTP 500. The earlier accepted m7-03a behavior is now intended to preserve last-known members and not let one bad engine fail a machine-wide snapshot; I will use that accepted behavior and ask only if the flow/test author still expects a global 500.
6. The current HTTP tests call structural Running and metric Running, and runtime tests currently cover shell/opaque stop/tracking failure, but no tests yet prove the planned remote-drop/pump-close, User Chat/device-check forced-stop, shutdown text, or output truncation-at-character-boundaries cases. I will not invent tests in this task; note which remain deferred if the author does not add them before coding.

## Review of plan

Approved, with these answers and corrections.

1. Metrics: the HTTP layer owns the sampler and fills in CPU and memory. `Runtime::running_snapshot` keeps the signature the tests use and leaves both `null`; if its `metrics` argument then does nothing, say so in its doc comment. HTTP does the enrichment.
2. An engine that could not be tracked must still be seen. You may change `core/host/src/process.rs` for this: when attach fails, keep the engine's identity as an untracked record, return it from `snapshot` as an Engine row with itself as the only member and `tracking:false`, and drop it on `engine_ended`. It never has Background rows, and a forced stop of it falls back to ending the child itself.
3. User Chat engines are shown in Engines: `card_id` is `chat:<chat id>`, `card_name` is `User Chat`. The page stops them through the existing chat abort route; the UI part is a separate small task. Device checks are not shown: they live for at most 20 seconds.
4. `core/server/src/lib.rs` may be changed to re-export the new public types.
5. As accepted in m7-03a: one bad engine never fails the snapshot. 500 is only for a broken registry.
6. The missing cases (remote drop, closed event stream, cutting at character boundaries, shutdown text, forced stop for User Chat and a device check, an untracked engine row) are being added by the test author now. Re-read the tests before your final run.
7. Window times come from the event's own time, not from when the worker gets to it, so a late scan still classifies correctly.
8. `engine_ended` scans too. Do not run it on an async worker thread, and finish it before the session reports `Exited`, so a leftover is already known when the card shows as stopped.
9. The worker must survive a panic or error in one scan, and the runtime must work without a tracker at all (tests, `with_pi`): then Background and Engines are empty and nothing waits.
10. Prune Running memory when a project or card is removed.

## Result

Final `cargo test --workspace --no-fail-fast` result:

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 14.77s
...
test result: ok. 53 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 67 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
...
```

Across the workspace: **381 passed, 0 failed**.

Repeated server runtime validation:

```text
server runtime run 1: test result: ok. 63 passed; 0 failed; finished in 17.51s
server runtime run 2: test result: ok. 63 passed; 0 failed; finished in 17.59s
server runtime run 3: test result: ok. 63 passed; 0 failed; finished in 19.19s
```

Final helper check: `No fake engine or process helper remains.`

Post-review process repeat:

```text
18 passed; 0 failed in each of 15 consecutive process-test runs.
```

## Handover

- Changed production files: `core/agent/src/lib.rs`; `core/pi/Cargo.toml`, `src/session.rs`, `src/engine.rs`, `src/translate.rs`; `core/server/src/runtime.rs`, `src/http.rs`, `src/main.rs`, `src/lib.rs`; `core/host/src/process.rs`; `Cargo.lock` via Cargo.
- Added the exact Running serialized API at `GET /api/running`, optional `?metrics=true`, and opaque `POST /api/running/processes/{id}/stop`; structural metrics remain null, while HTTP samples listed members with the persistent `sysinfo::System`.
- Local AI and User Chat starts receive neutral process ownership/lifecycle; remote cards and wrapped checks do not. Pi now prepares/attaches/ends through the lifecycle and delegates timeout force-stop to the host whole tree. Untracked host attachments remain visible as one-member `tracking:false` engines.
- Running state is machine-wide, UTF-8/byte/line bounded, survives independent card locks, uses an ordered off-pump tracking worker, and finishes shell rows on output finish, abort, crash, stream close or stop. Recent is capped at 100. Shutdown emits only structural Background-root lines.
- Shell/Recent IDs now use `ai:<project>:<card>:<call_id>`; successive output events replace rather than append. Project metadata is loaded once per snapshot outside locks, with race-safe stale-row pruning. Background rows and shutdown use process names, project/card names and readable start values.
- Metrics refresh runs in `spawn_blocking`, aggregates every represented member, and primes reused PID/start identities as cold so no old CPU is exposed. Stop work runs beside the ordered marker/snapshot worker; typed `StillRunning { remaining }` errors retain counts, while ordinary registry errors keep only their own text.
- User Chat process rows show `running`; Windows and Linux tracker snapshots carry basename process names without paths or executable suffixes. No helper or stand-in engine remained after validation.
- Background classification is deterministic: nodes are ordered parent-first, an existing descendant ID is reused when a previously unseen parent is introduced, and all descendants are normalized to the top-most Background row. Console-host `conhost` members remain internally tracked and are terminated with their tree, but are omitted from displayed member/child counts.
