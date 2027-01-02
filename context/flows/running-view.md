# Flow: running-view

**Purpose:** Show every running shell, tracked background process and card engine on this device, plus finished commands, in one machine-wide view.
**Starts at:** The browser opens **Running** from the application strip, or a client calls `GET /api/running`.
**Ends with:** A live, all-project Running page and an approved stop of one run or one Grid-tracked process.
**Model:** mai-code-2

This flow builds on [card-runtime](./card-runtime.md), [host-launch](./host-launch.md), [pi-session](./pi-session.md), [pi-engine](./pi-engine.md), [runner-cards](./runner-cards.md), [server-api](./server-api.md) and [ui](./ui.md). "Grid started" means a process descended from an engine that Grid started on the server's device.

The page is view and stop only. There is no interactive terminal. A remote card contributes the shell events it reports, but this server cannot inspect or stop an unreported process on that card's device.

## Public process interface

`core/agent/src/lib.rs` exposes the engine-neutral launch side:

```rust
pub struct AgentProcessOwner { pub project_id: String, pub card_id: String }
pub struct AgentProcessIdentity { pub pid: u32, pub started_ms: u64 }
pub struct EngineProcess { pub identity: AgentProcessIdentity, pub owner: AgentProcessOwner, pub tracking: bool }
pub struct ProcessAttachment { pub engine: EngineProcess, pub tracking_error: Option<String> }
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

`AgentSpec` gains `process_owner: Option<AgentProcessOwner>` and `process_lifecycle: Option<Arc<dyn AgentProcessLifecycle>>`; old absent values mean no local tracking. `AgentEvent` gains `ProcessTrackingFailed { text: String }`.

`core/host/src/process.rs` exposes:

```rust
pub enum ProcessKind { Engine, Background }
pub enum ProcessError {
    Gone,
    Untracked,
    StillRunning { remaining: usize },
    Failed(String),
}
pub struct ProcessSnapshot {
    pub kind: ProcessKind,
    pub id: String,
    pub name: String,
    pub owner: AgentProcessOwner,
    pub members: Vec<AgentProcessIdentity>,
    pub tracking: bool,
}

#[async_trait::async_trait]
pub trait ProcessRegistry: Send + Sync {
    fn command_started(&self, owner: &AgentProcessOwner, command_id: &str, at_ms: u64);
    fn command_finished(&self, owner: &AgentProcessOwner, command_id: &str, at_ms: u64);
    fn snapshot(&self) -> Result<Vec<ProcessSnapshot>, ProcessError>;
    async fn stop_background(&self, id: &str) -> Result<(), ProcessError>;
}

pub enum ProcessStopAction { Stop, Gone, NotOurs }
pub fn process_stop_action(
    stored: AgentProcessIdentity,
    observed: Option<AgentProcessIdentity>,
) -> ProcessStopAction;
```

The server sees process identities through this registry. It never supplies a PID to a stop call.

## Steps

1. **Open Running** — `ui/src/shell/App.tsx`
   - In: a human click in the machine-wide application strip.
   - Does: opens one **Running** page for all projects. Its live badge counts current `shells`, `background` and `engines`, not `recent`.
   - Does: the strip refreshes structural counts every 10 seconds. CPU and memory sampling starts only while the page is open, every 2 seconds; leaving stops that polling but not the existing event stream.
   - Out: `ui/src/shell/RunningPanel.tsx` with the last whole snapshot.
   - Fails: a snapshot error stays inline with Retry; the last good snapshot remains visible and is marked stale.

2. **Hold running state** — `ui/src/state/running.ts` (`applySnapshot`, `applyRunningEvent`), `ui/src/state/store.ts`
   - In: one `RunningSnapshot`; later `{"project","card","seq","at_ms","event"}` messages from the existing WebSocket, including the runner events from [runner-cards](./runner-cards.md).
   - Does: folds shell starts, output, finishes and card state without changing the given snapshot. Starts no request of its own.
   - Does: keeps engine and background values only from snapshots; shell rows use live events without waiting for the next process poll.
   - Does: when a runner event names a task absent from the snapshot, the store makes one `GET /api/running` to learn its command and start time. It does not require new fields in the runner event shape.
   - Out: one pure, immutable `RunningViewState` for every project, plus separate loading and stale flags.
   - Fails: an unknown event shape or an event older than the current shell sequence changes nothing.

3. **Read the whole view** — `core/server/src/http.rs` (`running_snapshot`), `ui/src/api/client.ts` (`getRunning`), `ui/src/api/types.ts`
   - In: `GET /api/running`, with the normal bearer or query access token. No body. `?metrics=true` asks for a fresh process sample; the structural count poll omits it.
   - Does: builds one snapshot for all stored projects on this server. It does not walk arbitrary processes.
   - Out: exactly:
     `{"generated_ms":123,"shells":[{"id":"s","source":"ai","project_id":"p","project_name":"Project","card_id":"c","card_name":"Card","device_id":"local","command":"cargo test","started_ms":123,"output_tail":"..."}],"background":[{"id":"b","name":"node","pid":123,"child_count":2,"cpu_percent":1.2,"memory_bytes":123456,"started_ms":123,"project_id":"p","project_name":"Project","card_id":"c","card_name":"Card"}],"engines":[{"id":"e","state":"idle","pid":123,"tracking":true,"cpu_percent":0.1,"memory_bytes":123456,"started_ms":123,"project_id":"p","project_name":"Project","card_id":"c","card_name":"Card"}],"recent":[{"id":"r","source":"ai","result":"success","project_id":"p","project_name":"Project","card_id":"c","card_name":"Card","device_id":"local","command":"cargo test","started_ms":123,"finished_ms":456,"duration_ms":333,"output_tail":"..."}]}`
   - Out: `source` is `"ai"` or `"runner"`; `result` is `"success"`, `"error"` or `"stopped"`; engine `state` is `"idle"` or `"running"`.
   - Out: `child_count` excludes the row's top-most process. Engine and background CPU and memory are sums over the processes represented by that row.
   - Out: `cpu_percent` and `memory_bytes` are `null` until a process sample exists and stay `null` on a structural poll. A remote card may appear in `shells` and `recent`; only this device has `background` and `engines`.
   - Fails: 500 `{"error":"..."}` when the process snapshot cannot be read. A stop route never accepts a raw PID.

4. **Remember shell commands** — `core/server/src/runtime.rs` (`RunningTool`, `ShellCommand`, `RunningSnapshot`, `pump`), `core/server/src/runner.rs` (`pump_output`, `finish`)
   - In: AI `tool_started`, `tool_output` and `tool_finished` events, plus runner state and `runner_output`/`runner_finished`, for every card and project.
   - Does: a tool is a shell when its `args` has a non-empty string `command` or `cmd`. It gets an opaque run ID and remembers project, card, device, source, start time and command.
   - Does: each AI `tool_output` replaces the run's tail because it carries all output so far. Runner `runner_output` follows its append contract. Finish events move it to newest-first Recent. A run stopped by its card becomes `stopped`.
   - Does: Shell and Recent IDs are `ai:<project>:<card>:<call_id>`; the call ID, not the command text, keeps repeated commands distinct.
   - Does: a runner awaiting approval is an active `source:"runner"` row with `waiting for approval`; it owns the card but has no process yet.
   - Does: command text is kept to 4,096 UTF-8 bytes. Each active and recent output tail is kept to 64 KiB, the server sends at most 8 KiB and the last 20 lines.
   - Does: every prefix and suffix ends at a UTF-8 boundary, so a cut through a multi-byte character can never produce invalid text.
   - Does: `recent` holds at most 100 finished commands, across all projects. Existing runner result tails may be read again as task data; this flow writes no new disk state.
   - Out: bounded shell and recent data for step 3. No new command or output file is written.
   - Fails: an event without a command field is still a normal tool event but is not put in Shells or Recent.

5. **Pass a process owner without OS knowledge** — `core/agent/Cargo.toml`, `core/agent/src/lib.rs` (`AgentProcessOwner`, `AgentSpec`, `AgentProcessLifecycle`), `core/pi/src/engine.rs` (`PiEngine`), `core/pi/src/session.rs` (`PiSession::start`)
   - In: a local card's project and card IDs plus an `Arc<dyn AgentProcessLifecycle>` injected by the server; remote cards carry no lifecycle.
   - Does: `core/agent` carries only `AgentProcessOwner { project_id, card_id }`. `core/pi` passes that same owner; neither package knows Job Objects, process groups or process APIs.
   - Does: before `Command::spawn`, `PiSession` calls the lifecycle through an opaque `PreparedProcess`. After spawn it hands the child handle to `attach` and retains the returned engine identity.
   - Does: on session exit, it calls the lifecycle with that identity. Shell start and finish still come from `Runtime::pump`, which owns the tool meaning.
   - Out: an engine process identity held by the session, and a process registry entry owned by the card.
   - Fails: spawn failure still fails the card start. Attach failure does not stop the engine: it logs the error, emits `ProcessTrackingFailed`, and continues with `tracking:false`.

6. **Track this device's process identities** — `Cargo.lock`, `core/host/Cargo.toml`, `core/pi/Cargo.toml`, `core/host/src/process.rs`, `core/host/src/lib.rs` (`ProcessRegistry`, `SystemProcessTracker`)
   - In: one prepared engine launch, the spawned child handle and `AgentProcessOwner { project_id, card_id }`.
   - Does: on Windows, creates one Job Object during preparation and assigns the just-spawned root immediately after spawn. Later children inherit the job. The job is never configured with `KILL_ON_JOB_CLOSE`.
   - Does: on Linux, preparation puts the engine in a new process group as the existing session code does. A scan follows that group and descendants and records each identity while it is still reachable. The existing target-Unix `libc` dependency moves from `core/pi` to `core/host`.
   - Does: each identity stores an opaque API ID, PID, creation/start time and owner. A stop opens or pins the current process, checks the stored creation/start time and only then signals or terminates it.
   - Out: `ProcessSnapshot { kind, id, name, owner, members, tracking }` rows. `name` is the top-most process's file name, with no path or `.exe`. No arbitrary PID can enter this registry.
   - Fails: a process that exited, changed identity, is inaccessible, or is no longer part of a tracked engine gives `Gone`; a reused PID is never acted on.

7. **Expose leftovers as Background** — `core/host/src/process.rs` (`command_finished`, `engine_finished`), `core/server/src/runtime.rs` (`running_snapshot`)
   - In: one shell `command_started` time, its `command_finished` time, and the live job or process-group members.
   - Does: a process is Background when its start time is within that card's shell window, or when a tracked ancestor is already Background.
   - Does: the ancestor rule includes workers started later by a surviving dev server. It never moves a process into another card's Background tree.
   - Does: one row represents the top-most surviving process and its tracked descendants. Other job/group members belong to the engine and are never Background.
   - Does: an engine row sums CPU and memory for the wrapper, real engine, helpers and all other engine-owned processes, excluding Background rows.
   - Out: Background rows with one opaque ID, root PID, child count, owner and start time. Their CPU and memory are aggregate values from step 8.
   - Fails: on Linux a process that deliberately calls `setsid`, double-forks and is unseen before its ancestors leave cannot be recovered from the group or current parent IDs. Windows child processes that use a breakaway from the job, where policy permits it, are outside the guarantee.

8. **Add CPU and memory while the page is open** — `core/server/src/http.rs` (`running_snapshot`, `ResourceSampler`)
   - In: the top-most background identities, all of their descendants, and every engine-owned identity.
   - Does: refreshes only the listed PIDs in the existing persistent `sysinfo::System`. The same sampler remains the source; no new crate is needed in `core/server`.
   - Does: sums CPU and memory per displayed row. It serializes them once the 2-second poll has a previous sample; the first page poll may return `null`.
   - Out: CPU percentages and resident memory bytes in Background and Engines. Metric refresh runs only for an open Running page's `?metrics=true` polls.
   - Fails: an exited process is omitted. An identity check failure omits metrics but does not affect the process registry or command list.

9. **Stop a shell run** — `ui/src/shell/RunningPanel.tsx`, `ui/src/api/client.ts` (`abortCard`), `core/server/src/runtime.rs` (`abort`)
   - In: the Shells row's **Stop run** action and confirmation.
   - Does: for `source:"ai"`, sends the existing card abort route. The button and confirmation say: "Stop the whole run for this card? The engine cannot stop only this command."
   - Does: for `source:"runner"`, calls the existing runner card stop route from [runner-cards](./runner-cards.md), which ends only that command and fails its task with `error: "stopped by you"`.
   - Out: an aborted AI run, or a runner task failed with `stopped by you`. A qualifying child that remains alive moves to Background at the end boundary.
   - Fails: the row shows the API error and remains until a live event or refresh removes it.

10. **Stop one background process** — `core/server/src/http.rs` (`stop_process`), `core/server/src/runtime.rs` (`stop_background`), `core/host/src/process.rs` (`ProcessRegistry::stop_background`)
    - In: `POST /api/running/processes/{id}/stop`, with no body. `{id}` is the opaque `background.id`.
    - Does: accepts only an ID in this server's registry, rescans the represented root and descendants, and never accepts a caller PID.
    - Does: `process_stop_action` gives `Stop` for a matching PID/start time, `Gone` when the process has exited, and `NotOurs` when the PID was reused.
    - Does: gone members count as stopped and reused members are skipped. Every matching member is stopped; success means none of the tracked processes remain matching.
    - Out: `204` on success. The next poll removes the row.
    - Fails: 404 `{"error":"process is not tracked"}` for an unknown ID. 500 `{"error":"...","remaining":n}` only when matching processes could not be ended.
    - A typed `ProcessError::StillRunning { remaining }` becomes the counted 500; any other registry error returns its own text without a number.

11. **Stop an engine** — `ui/src/shell/RunningPanel.tsx`, `core/server/src/runtime.rs` (`stop_card`), `core/pi/src/session.rs` (`PiSession::stop`)
    - In: the Engines row's **Stop agent** action and confirmation naming project and card.
    - Does: uses the existing card stop route. The normal path closes engine input and gives the engine time to leave. Classified Background processes may survive this orderly path.
    - Does: if the grace period expires, the host terminates the whole tree: the Windows Job Object or Linux process group. This keeps today's behaviour when the root is a wrapper.
    - Does: confirmation says: "If the engine does not stop in time, Grid may also stop its leftover background processes."
    - Out: the engine is stopped. Background remains only after an orderly stop and is never killed by an identity-only stop.
    - Fails: the existing card-stop error is shown. A tracker mismatch is a conflict, not a reason to stop a different process.

12. **Shut down the server** — `core/server/src/main.rs` (`main`), `core/server/src/http.rs` (`ServerHandle::shutdown`), `core/server/src/runtime.rs` (`shutdown`)
    - In: Ctrl+C, a test shutdown, or a program exit request.
    - Does: asks every card to stop, with no prompt. An orderly stop can leave Background processes alive; the forced path terminates the whole Job Object or process group after grace.
    - Does: immediately before exit, prints every surviving Background root with name, PID, child count, project, card and start time to the console.
    - Does: shutdown text contains no shell command or output. It is made from process names, identities and owner labels only.
    - Out: the server exits without a shutdown prompt. Background processes still alive are not controlled by any Grid API after the server is gone.
    - Fails: an inaccessible process is listed as unverified rather than turned into an instruction to kill by PID alone. A server restart does not recover or track old jobs, process groups or opaque IDs.

13. **Draw the Running page** — `ui/src/shell/RunningPanel.tsx`, `ui/src/state/running.ts`
    - In: the all-project `RunningViewState`.
    - Does: shows four ordered sections: **Shells**, **Background**, **Engines**, **Recent**. Shell rows show project, card, command, `started_ms`-derived elapsed time and output tail, with **Open card** and **Stop run**.
    - Does: Background shows name, root PID, child count, aggregate CPU/memory, started time, project and card with **Stop**. Engines show state, launcher PID, aggregate CPU/memory, `tracking` and **Stop agent**.
    - Does: a `tracking:false` engine row says "Background processes of this card cannot be tracked." The page still shows its shell commands and engine metrics when available.
    - Does: a User Chat engine uses `card_id:"chat:<id>"`, `card_name:"User Chat"`, no Open card action, and Stop calls that chat's abort route.
    - Does: Recent shows the last 100 finished commands, result, duration and bounded output. The snapshot keeps timestamps; the page counts elapsed time.
    - Does: a persistent note says: "Process tracking is for this device. Cards on another device show reported commands, but their engines and leftover processes are not tracked here."
    - Out: one readable page at 1024 px and wider, with status text as well as colour. Commands and output use monospace and remain bounded.
    - Fails: an empty section says what will appear there. Output rendering never logs or copies content to a debug entry.

## Tests

- `core/host/tests/process.rs`: on Windows and Unix, a stand-in shell window leaves a stand-in child alive after the launcher exits; the child started inside that window is one top-most Background row. A child it starts after the window closes joins that row. A process started outside the window with no Background ancestor stays engine-owned. Stop rescans and tolerates an already-exited leaf, then ends the matching root. An unregistered PID cannot be listed or stopped.
- `core/host/tests/process.rs`: `process_stop_action` maps the same PID/start time to `Stop`, no observed process to `Gone`, and a reused PID with a different start time to `NotOurs`.
- `core/host/tests/process.rs`: a real helper snapshot carries its process name without a path or `.exe`; a snapshot remains available while a Background stop is waiting.
- `core/host/tests/process.rs`: closing a Windows tracking handle does not kill a Background child. Forced engine stop terminates its Job Object; Linux forced stop terminates its process group. Ordinary stop leaves the classified child.
- `core/host/tests/host.rs`: the existing device and SSH commands still build and execute unchanged; process tracking is disabled for a wrapped remote command.
- `core/pi/tests/pi_session.rs`: the session hands a spawned child to a stand-in lifecycle, reports engine end, and uses the tree stop after grace. Attach failure still starts and yields a `ProcessTrackingFailed` event.
- `core/pi/tests/pi_engine.rs`: local starts receive process ownership and a lifecycle; remote starts receive neither; attach failure becomes the neutral tracking-failed event without stopping the engine.
- `core/server/tests/runtime.rs`: shell commands are taken from `command` or `cmd`, non-shell tools are excluded, live output and recent output are bounded, the newest 100 commands span projects, abort is recorded as `stopped`, runner approval waits own the card and display the detail, runner stop affects only its command and never requeues, a remote shell is reported without a local process row, card stop leaves a stand-in background child tracked, and no running output is written to a debug entry.
- `core/server/tests/runtime.rs`: a tracking-failed event writes a card notice, logs the failure and gives that engine `tracking:false`; a forced card stop kills engine-owned processes as well as Background, while an orderly stop keeps only classified leftovers.
- `core/server/tests/http.rs`: the exact `GET /api/running` shape and values; all-project inclusion; `tracking`, `child_count`, aggregate metrics; no raw PID field is accepted; unknown, expired and start-identity-mismatched stop IDs give 404 or 409; a valid Background tree stop gives 204.
- `ui/src/state/running.test.ts`: snapshot counts, immutable live shell folding, old or unknown events, 4,096-byte commands, 8 KiB/20-line tails, 100 recent entries, `ai` versus `runner` stop behaviour, null process metrics, and all-project grouping.
- `ui/src/api/client.test.ts`: `GET /api/running`, `metrics=true` and `POST /api/running/processes/{id}/stop` addresses, token headers, opaque ID encoding and errors.
- `npm run build` in `ui/`: the API shapes, store, App entry and Running panel type-check and build.
- By hand in a browser at 1440×900 and 1024×700: Running opens from the strip and counts live rows; every section, all-project open action, live shell tail, stale snapshot, background/engine stop confirmation and the remote-process note are visible without clipped actions.

## Open questions

- On Windows, assigning the Job Object immediately after spawn leaves a very small race: a launcher child created before assignment is not captured. The API is still reliable enough for later tool-launched processes; no `CREATE_SUSPENDED` resume handle is required.
- A Linux child that deliberately separates from the original process group cannot be recovered after Grid last saw it and all of its ancestors exited. The guarantee is the session's process group plus descendants observed before they escape; this is not a system-wide process audit.
- A Windows process that is allowed to break away from its Job Object, or a system policy that forbids assigning the engine to a new job, cannot be tracked safely. The card still works, the snapshot says `tracking:false`, and the card receives a notice.
- CPU is a sampled rate, not a live per-instruction number. It can be `null` on the first poll and is refreshed only while Running is open.
- After a server restart the in-memory registry and recent list are gone. Older processes are deliberately not rediscovered from a PID or parent-ID walk and cannot be stopped through this API.

## Decisions

- 2027-01-01 [must] Running is one machine-wide page for all projects, opened from the application strip. Its count excludes Recent.
- 2027-01-01 [must] Process ownership belongs to `core/host`, the device package. `core/pi` calls a small interface and never contains operating-system process logic.
- 2027-01-01 [must] Windows tracks each local engine in a Job Object without `KILL_ON_JOB_CLOSE`; Linux uses the session's process group plus reachable descendants. Assignment happens immediately after spawn. A bare parent/PID walk is never the sole proof.
- 2027-01-01 [replaced] The process stop API required every stored member to match before stopping any; changed identities returned 409.
- 2027-01-01 [must] The process stop API accepts only an opaque registry ID. It rescans members and skips exited or reused identities. It stops every still-matching process and succeeds when none remain; only a matching process that cannot be ended is an error.
- 2027-01-01 [must] A Background row starts at a top-most process whose start lies inside a shell command window. Later descendants of a Background process stay in that row. Every other member belongs to the engine row.
- 2027-01-01 [active] Only processes started below a local Grid engine can be listed or stopped by this flow. There is no route that accepts an arbitrary process ID.
- 2027-01-01 [must] Process attachment failure never prevents a card start. It is logged, written as a card notice and returned as `tracking:false`.
- 2027-01-01 [must] Stopping an AI shell row stops the card's whole run because the engine cannot stop one command. The confirmation states that scope.
- 2027-01-01 [must] An orderly engine stop may leave Background alive. The forced stop after grace terminates the full Job Object or process group, preserving today's wrapper-safe behaviour.
- 2027-01-01 [active] Server shutdown asks nothing, leaves only orderly-stop Background alive, prints each surviving row to the console, and tracks none of them after restart.
- 2027-01-01 [active] CPU and memory use the existing `sysinfo::System` sampler in `core/server` and are polled every 2 seconds only while Running is open.
- 2027-01-01 [must] Running state is memory-only: 100 recent commands, at most 64 KiB retained per output, at most 8 KiB and 20 lines rendered, and no new disk record. The output is not added to the debug log.
- 2027-01-01 [must] Shell state carries `source:"ai"|"runner"`. An AI Stop calls abort for the whole card run; a runner Stop uses its command-only route and fails the task with `stopped by you`, without requeueing.
- 2027-01-01 [must] A runner waiting for approval is active, owns its runner card, and appears as `waiting for approval` before a process exists.
- 2027-01-01 [must] Running is view and stop only. A human-typed interactive terminal is out of scope.
- 2027-01-01 [must] User-visible wording calls it "the engine" and never names the underlying engine product.
