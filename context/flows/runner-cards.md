# Flow: runner-cards

**Purpose:** Run command tasks, one at a time, on a card with no AI, no model, and no token usage.
**Starts at:** The task scheduler claiming a `command` task for a free runner card.
**Ends with:** Exit code, live output, a result tail, and a `done` or `failed` task.
**Model:** mai-code-2

Runner state and task commands use the [task queue](./task-queue.md). The Running page is owned by `running-view.md`; this flow supplies its runner events.

## Command shape

A command task has exactly one command source:

```json
{"line":"npm test","working_dir":".","timeout_seconds":300}
```

or:

```json
{"script":"release-check","working_dir":"scripts/release","timeout_seconds":600}
```

`line` is a shell command line. `script` names a saved script folder containing `SKILL.md`. Both run through the card's device. `working_dir` is resolved only under the card's working folder or the project's `work` folder. A relative path that escapes that root is refused. `timeout_seconds` is optional.

The result shape is:

```json
{"exit_code":0,"timed_out":false,"output_tail":"all checks passed","duration_ms":1200}
```

The bounded output tail is the last 16 KiB. Exit 0 is `done`; a non-zero exit, signal, start failure, timeout, or rejected approval is `failed`.

## Steps

1. **Represent a runner** — `core/store/src/lib.rs` (`Card`, `CardKind`, `NewCard`)
   - In: a card saved with `"kind":"runner"`; omitted `kind` reads as `"ai"`.
   - Does: a runner has no model, tools, reasoning effort, chat engine, system prompt, or token counters. Its `device`, name, parent and working folder still apply.
   - Out: old project JSON remains readable and returns `kind:"ai"`.
   - Fails: command cards cannot be added as AI cards; runner creation rejects a non-null model or engine command.

2. **Validate command tasks** — `core/server/src/task_runtime.rs` (`validate_command_task`), `core/tasks/src/lib.rs` (`TaskMutation`)
   - In: one task command shape from the page, CLI, or an AI block.
   - Does: requires exactly one of `line` or `script`, a positive timeout when set, an allowed working folder, and a runner-compatible target.
   - Does: AI tasks can target only `ai` cards; command tasks can target only runner cards. `any` is filtered by card kind.
   - Out: a durable `command` task.
   - Fails: an AI target, missing command, both command forms, an outside path, or a runner task with an AI-only field.

3. **Approve commands not created by the page** — `core/server/src/approvals.rs` (`ApprovalGate::request`), `core/server/src/runner.rs` (`before_start`)
   - In: a claimed command task with `source:"page"`, `source:"cli"`, or `source:"ai"`.
   - Does: `cli` and `ai` use the current approval mode before start. While the gate waits, the task stays `running` with `waiting_detail:"waiting for approval"` and the runner card is taken.
   - Does: nothing is spawned before `Allow` or `AllowSimilar`. Only a task created from the page has `source:"page"` and bypasses this gate.
   - Does: `Reject` stores the reason and changes the task to `failed`; dependents stay blocked.
   - Out: one immutable approval result associated with the task attempt.
   - Fails: stopping the card fails it with `stopped by you` and rejects the pending approval. Server shutdown leaves the running attempt for crash recovery.

4. **Start through the device package** — `core/host/src/lib.rs`, `core/host/src/command.rs` (`Host::spawn`, `HostProcess`), `core/server/src/lib.rs`, `core/server/src/runner.rs` (`start`)
   - In: an approved claimed task, resolved command, working folder, device, and optional timeout.
   - Does: the host package alone quotes and starts the process on local or SSH-backed devices and returns stdout/stderr plus a stop handle.
   - Does: the scheduler permits one task on a runner card. `max_running` counts that running task, including an approval wait, so the runner cannot be reused before resolution.
   - Out: a live process and the task's stored attempt number.
   - Fails: a start failure becomes a failed task with the reason, not a queued task. A reached `max_running` leaves the task ready.

5. **Stream and finish** — `core/server/src/runner.rs` (`pump_output`, `finish`)
   - In: process output chunks, exit status, timeout, or stop request.
   - Does: broadcasts a runner event in arrival order and keeps the last 16 KiB in memory. It never stores token or model events.
   - Does: exit 0 writes the tail to `result` and marks `done`; every other exit writes status and tail to `error`/`result` and marks `failed`.
   - Out: the command result and a released runner claim.
   - Fails: events from an old attempt are ignored. The scheduler can schedule the next task.

6. **Stop one runner alone** — `core/server/src/runner.rs` (`stop`), `core/server/src/http.rs` (`stop_runner`)
   - In: a runner card or task stop.
   - Does: terminates only that runner's process after the host acknowledges it, invalidates the attempt, and changes the task to `failed` with `error:"stopped by you"`.
   - Does: another runner or AI card is not stopped.
   - Out: a free runner card and a failed task. Only Retry makes the task eligible again.
   - Fails: a process that cannot be stopped is marked failed with the host's reason.

7. **Create a runner from the UI** — `ui/src/cards/Board.tsx`, `ui/src/dialogs/CardSettingsDialog.tsx`, `ui/src/api/types.ts`, `ui/src/api/client.ts`, `ui/src/state/store.ts`
   - In: the Add card or Settings form with kind `AI` or `Runner`.
   - Does: Runner hides model, tools, reasoning, prompt and chat controls. It shows device, command capacity, state, current task, elapsed time and Stop.
   - Out: `POST /api/projects/{p}/cards` with `"kind":"runner"` and no model.
   - Fails: the dialog names incompatible fields instead of silently keeping them.

8. **Show live runner output** — `ui/src/state/events.ts`, `ui/src/cards/RunnerCard.tsx`, `ui/src/shell/TasksDrawer.tsx`
   - In: WebSocket runner events.
   - Does: appends bounded live stdout/stderr to the runner card and task row. Waiting approval is shown in the same live state. The card has no chat composer and cannot ask questions.
   - Does: the Running page receives the events because each source is exactly `"runner"`.
   - Out: one output view with a copy action and the terminal result.
   - Fails: a closed or unavailable stream falls back to the task's saved output tail.

9. **Create command tasks from a lead** — `core/coord/src/lib.rs` (`parse_blocks`), `core/server/src/runtime.rs` (`handle_reply`)
   - In: an `aic-task` block whose `kind` is `command`.
   - Does: records it with source `ai`, so the pre-start approval applies. It uses one of `command` or `script`, plus optional `cwd` and `timeout`.
   - Out: a ready task for a runner only.
   - Fails: a missing command, wrong card kind, or rejected approval leaves the task failed.

10. **Keep command work in the task CLI** — `core/cli/src/main.rs`
   - In: `aic task add` with `--kind command` and one of `--command` or `--script`.
   - Does: `aic task add` marks the task `source:"cli"` even when a person typed it. It follows the pre-start approval path because an AI card with shell access can call the CLI.
   - Out: a command Task and the ordinary task commands in [task queue](./task-queue.md).
   - Fails: the CLI refuses both command forms together and unknown saved script names.

## Lead block example

Use the same `aic-task` fence and final multiline `details` field:

```aic-task
group: Login feature
title: Run the login checks
kind: command
target: runner
command: npm run test:login
cwd: .
timeout: 300
details: Run the focused login checks. Report the output tail.
```

`command` and `script` are mutually exclusive. Use `script: release-check` for a saved shared script. `cwd` and `timeout` are optional. The command block is created by the AI and therefore waits for the approval policy before it starts.

## Events and routes

Runner output is sent in the existing WebSocket envelope with:

```json
{"project":"demo","card":"runner","seq":8,"at_ms":0,"event":{"type":"runner_output","source":"runner","task_id":"t_01","stream":"stdout","text":"all checks passed\n"}}
```

The finish event is exactly:

```json
{"type":"runner_finished","source":"runner","task_id":"t_01","exit_code":0,"timed_out":false,"stopped":false,"duration_ms":1200,"output_tail":"all checks passed\n"}
```

`stopped` is true only when the command was ended through Stop; consumers never infer stopping from output text.

The card output API is `GET /api/projects/{p}/tasks/{t}/output?since=n`, returning `{"events":[...],"next":n,"result":Result|null}`. Stopping uses `POST /api/projects/{p}/cards/{c}/stop`.

## Tests

- `core/store/tests/store.rs`: omitted kind reads `ai`; runner kind round trips; model and engine-only runner fields are refused.
- `core/host/tests/host.rs`: local and wrapped command starts, streaming stdout/stderr, stop, exit code, working directory and command quoting.
- `core/coord/tests/coord.rs`: the command block parses; `command` and `script` cannot both be present; a missing command is refused.
- `core/server/tests/runner.rs`: only runner cards take command tasks, one process per card, max-running queue, running/waiting-for-approval before spawn, assisted/auto/manual policy, AI and CLI rejection, page bypass, exit 0/non-zero/timeout/start failure, stop as `failed` with no restart, stale output, result tail, and `max_running` idle-card replacement.
- `core/cli/tests/tasks.rs`: `source:"cli"` for command and saved-script forms, approval errors, working folder, timeout, wrong mixed forms, text output and JSON.
- `ui/src/state/events.test.ts`: runner chunks, duplicate sequence numbers, finish, tail fallback and `source:"runner"`.
- `npm run build` in `ui/`: the runner card and task UI type-check and build.

## Decisions

- 2027-01-01 [must] A runner is not an AI card. It has no engine process, chat composer, model, reasoning setting, token count, or question block.
- 2027-01-01 [replaced] AI-created commands use the approval gate, while a human-typed command does not.
- 2027-01-01 [must] Only commands created from the page use `ApprovalGate` bypass. AI and CLI sources use the gate before spawn; the CLI source cannot prove who invoked it.
- 2027-01-01 [active] Every caller uses the same server token. Approval is an accident guard for command creation, not a security boundary against a caller that already has that token.
- 2027-01-01 [must] Stop never automatically reruns a runner task. It becomes failed with `stopped by you` until explicit Retry.
- 2027-01-01 [must] A runner waiting for approval is a running task, owns its runner card, and shows `waiting for approval`.
- 2027-01-01 [must] Command execution and remote quoting stay in `core/host`. The task queue, server, CLI and UI know no shell implementation.
- 2027-01-01 [active] Exit 0 is success. Every other exit or timeout is failure, with the bounded output tail saved.
- 2027-01-01 [must] Runner events use visible source `runner` for the Running page. User-visible output calls it a runner or command, never the product name.
- 2027-01-01 [must] Cards and tasks do not assume git, a repository, or a language. A command working folder is the only location hint.
