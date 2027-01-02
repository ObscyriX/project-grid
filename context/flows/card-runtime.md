# Flow: card-runtime

**Purpose:** Run the cards of every project: start each card's agent, record what it does, keep its status, and carry out hand-offs between cards. The server and the command line both act through it.
**Starts at:** Calls on `Runtime`, from the HTTP routes.
**Ends with:** Events in each card's log and on the live stream, and an up-to-date `CardStatus`.
**Model:** mai-code-2

All code is `core/server/src/runtime.rs`. It uses the [store](./project-store.md), prompt resolution ([prompts](./prompts.md)), an engine through the agent interface ([pi-engine](./pi-engine.md)), a device through [host-launch](./host-launch.md), and the text handling of [assign-and-report](./assign-and-report.md). It names no engine and no device kind itself; `RuntimeOptions` supplies them.

Besides the agent's own events, the runtime writes three of its own into a card's log:

- `{"type":"state","state":"stopped|idle|running|failed","detail":...}` when the card's state changes.
- `{"type":"plan","text":...,"items":[{"text","state"}]}` when the card's plan file changes.
- `{"type":"assignment","id","lead","worker","task","status":"sent|reported|failed"}` in the lead's log.
- `{"type":"session_reset"}` when `new_session` resets the card's chat session, so reloads and other tabs stay cleared.

## Steps

1. **Start a card** — (`Runtime::start_card`)
   - In: a project and a card.
   - Does: nothing when the card's agent is already running. Otherwise finds the card's device, writes the Grid-owned prompt (step 8) to `system-prompt.md` in the card's folder on that device, ensures the card's working folder and chat folder exist on that device (for another device, through `Host::ensure_dir`), and starts the card's engine with: the card ID as session ID, the chat folder as session folder, the card's model, tools and reasoning effort (`thinking`, when set), the script folders that exist, and the working folder (the card's, else the project's, else the project's `work` folder). The prompt file is appended after the engine's own prompt.
   - Does: for a card on another device the paths are that device's, under `<home>/.aic/projects/<project>/`, and the engine is given a wrapper that runs its command there.
   - Does: a local card receives `AgentProcessOwner` and the device lifecycle. Attach failure still starts the engine, is logged, and emits a card notice; its Engines row has `tracking:false`.
   - Out: state `idle`.
   - Fails: `NotFound` for an unknown project, card, engine or device; `Limit` when the project already has `max_running` agents running; `Agent` when the engine does not start.
   - Fails: task scheduling handles a `max_running` rejection by stopping the longest-idle active agent with no queued message, keeping its session files, and retrying the start. It never stops working, starting or message-handling cards.

2. **Record events** — (`pump`)
   - In: the agent's event stream.
   - Does: for each event, in order: appends it to the card's log, sends it to live subscribers with its number, and updates the status. A run starting sets `running`; settling sets `idle`; the process ending sets `stopped`, or `failed` with the detail when the code is not 0 and the card was not being stopped. `action` is `replying` during text, `<tool>: <its command or path, shortened>` during a tool call, and empty when idle. Running tool calls are listed until they finish. Usage is added up. The last finished reply is kept.
   - Does: tool `command`/`cmd` calls maintain the bounded machine-wide Shell and Recent state in [running-view](./running-view.md); output is never copied to the debug log.
   - Does: `ProcessTrackingFailed` keeps the engine running, marks that card untracked in the Running snapshot, writes a card notice, and logs `process.track_failed`.
   - Out: `CardStatus`, readable at any time with `Runtime::status`.

   - A `ModelError` (the model call failed; see [pi-engine](./pi-engine.md), step 2) is kept as the card's `last_error` in its status, word for word. The card's state is not changed by it: the agent is fine and the run settles to `idle` as usual. `last_error` is cleared when the card's next run starts.

3. **Give a card a message** — (`Runtime::send`)
   - In: text from the human or from another tool.
   - Does: starts the card first when it is not running, then sends the text. A message sent during a run is handled after it. A human message resets the count used by step 6's cap.
   - Fails: as step 1; `Agent` when the agent refuses.

4. **Abort, stop, restart, new session, project resets** — (`Runtime::abort`, `stop_card`, `restart_card`, `new_session`, `reset_project_status`, `reset_project_chats`, `shutdown`)
   - Does: abort ends the run in progress, drops its queued follow-ups, and leaves the agent running. An AI shell-row Stop uses this whole-run operation.
   - Does: a normal stop asks the engine to leave before grace. Classified Background processes may survive; after grace the forced stop keeps today's whole-tree behaviour.
   - Does: restart is stop then start on the same session. `new_session` keeps notes, plan and scripts, writes a reset event and clears `last_reply`/`last_error`.
   - Does: reset routes clear display-only state as described in their names. Shutdown stops every card without a prompt and prints surviving Background roots.
   - Does: stopping or cancelling a running task makes it `failed` with `stopped by you`. It never returns to `ready`; explicit Retry is required.

5. **Refresh the plan** — (`refresh_plan`)
   - In: a tool call finishing, or a run settling.
   - Does: reads the card's `plan.md` from its device. When the text differs from the last one seen, writes a `plan` event with the text and its parsed items.

6. **Hand-offs** — (`handle_reply`, `handle_settled`)
   - Does: steps 4 to 6 of [assign-and-report](./assign-and-report.md). An assignment is `sent`, then `reported` or `failed`. A lead may make at most `max_chain` assignments between two human messages to it; beyond that it gets a problem message. Starting a worker counts toward `max_running` like any other start.

   - A worker's run in which the model call failed is not reported as a result. Its open assignments fail, and the lead is told which worker failed and the error text, the same way as when a worker's agent crashes.
   - A waiting question sends no report. The lead is told only on done or failed, and waiting tasks still count as working.

7. **Models and reasoning effort** — (`Runtime::models`, `set_model`, `set_thinking`)
   - Does: `models` starts the card when needed and asks its agent. `set_model` saves `provider/id` as the card's model and, when the agent is running, switches it.
   - Does: `set_thinking` checks the level (`off`, `minimal`, `low`, `medium`, `high`, `xhigh` or `max`, or null for the engine default), saves it on the card, and acts on a running agent: a level is sent to the agent at once. Clearing it to null restarts the agent now when it is idle, or marks it for restart after the run settles when it is running, so the next start uses the engine's default. A card whose agent is not running just keeps the saved value for its next start.
   - Fails: `Invalid` for an unknown level; `NotFound` for an unknown project or card.

8. **System prompt** — (`Runtime::system_prompt`, `set_prompt`, `system_prompt_for`)
   - In: a card's own `prompt.md`, resolved prompt sections, real paths and current card data.
   - Does: uses [prompts](./prompts.md), steps 1, 2 and 5, to assemble the exact Grid-owned file. The engine's own prompt is not read, stored or returned.
   - A local card receives the real shared-memory path; a remote card has no `memory` section. Tools, workers, devices and `max_chain` are the runtime values actually enforced.
   - `start_locked` writes that text to `system-prompt.md` and passes it to the engine for append. No runtime branch removes the engine's prompt.
   - `set_prompt` writes only `prompt.md`. A prompt change restarts an active agent so the new text takes effect, at once when idle and after settling when busy, on the same session.
   - Out: the complete added prompt, or a saved `prompt.md`.
   - Fails: store and device errors remain visible. A failed write does not restart the agent.

9. **Card files** — (`Runtime::card_file`)
   - Does: reads a card's prompt, notes, detailed notes or plan from the card's device.

10. **Restart after a drop** — (`pump`, `restart_after_drop`)
    - In: the agent of a card on another device ending when nobody asked it to stop.
    - Does: writes a notice naming the device and which try this is ("try 1 of 3"), waits the next delay from `restart_delays`, and starts the card again on the same session, so the chat continues. A run that was in progress is lost, and an assignment the card was working on is marked failed as before. The count of tries goes back to zero when a run settles normally. When the tries are used up, or `restart_delays` is empty, the card is `failed` with the reason. A card on this device is never restarted this way: its agent ending is a fault, not a dropped connection.
    - Fails: a restart that does not start counts as a try.
    - A task start failure is persisted as `failed` with the reason and never loops. A server restart with an old `running` row uses the recovery in [task-queue](./task-queue.md).

11. **Bring remote files home** — (`Runtime::sync_remote_files`)
    - In: a project.
    - Does: for each card on another device, reads its notes, detailed notes and plan from that device and writes them into the project folder here, so that a commit includes them. A file the device does not have leaves the copy here alone. Cards on this device are skipped.
    - Out: the IDs of the cards copied.
    - Fails: `NotFound` for an unknown project; `Agent` with the device's message when it cannot be reached.

12. **Scripts** — (`Runtime::scripts`)
    - Does: lists a card's scripts, shared ones first. For a card on this device it asks the store. For a card on another device it lists the folders of the project's and the card's `scripts` folders there, reads each `SKILL.md` through the host, and describes it with the store's `script_from_skill`; a folder with no `SKILL.md` is left out. Script folders that exist on the device are also passed to the engine when the card starts, on any device.

13. **Check a device** — (`Runtime::check_device`)
    - In: a project and a device: `local`, or the ID of one of the project's devices.
    - Does: runs the engine's command with `--version` on that device, through the device's host, and waits up to 20 seconds. For another device this proves in one go that SSH logs in without asking and that the engine is installed there.
    - Out: `{"ok", "engine", "error"}`: `engine` is the first line the command printed; `error` says what went wrong, in the device's own words where there are any.
    - Fails: `NotFound` for an unknown project or device. A device that cannot be reached is not an error of the call: it gives `ok: false`.

14. **Write the debug log** — (wherever the events below happen); the log is `RuntimeOptions::debug`, a [debug log](./debug-log.md)
    - Does: in debug mode, writes an entry for each event in the table, with the project and card it is about. With debug mode off it writes nothing.
    - Gives each agent it starts a tap (see [pi-engine](./pi-engine.md), step 4) that writes `Launch`, `ToEngine`, `FromEngine` and `Exit` to the card's engine file, and also writes `engine.launch` and `engine.exit` as entries.

    | Event | Level | When | `data` |
    |---|---|---|---|
    | `card.start` | info | A card's agent is about to be started | `device`, `model`, `thinking` |
    | `card.state` | info; error for `failed` | A card's state changes | `state`, `detail` |
    | `card.stop` | info | A card's agent is asked to stop | |
    | `card.restart` | warn | An agent on another device dropped and is being started again | `try`, `of`, `detail` |
    | `engine.launch` | info | The engine's program is started | `program`, `args`, `cwd`, `env_names` |
    | `engine.exit` | info when the tool asked it to stop; error otherwise | The engine's process ended | `code`, `stderr` |
    | `process.track_failed` | warn | A started engine could not be attached to process tracking | `error` |
    | `engine.error` | error | A call to the agent failed (a message, an abort, a model list or change, a start) | `action`, `error` |
    | `engine.model_error` | error | The model call of a run failed | `error`, `model` |
    | `handoff.assign` | info | A lead's block gave a worker a task | `id`, `to`, `task` |
    | `handoff.rejected` | warn | A lead's block was not carried out | `to`, `reason` |
    | `handoff.report` | info | A worker's result went back to its lead | `id`, `from`, `status` |
    | `handoff.new_card` | info | A lead's block added a card | `name` |
    | `device.write` | debug; warn when it failed | A file is written on a card's device | `path`, `error` |
    | `device.read` | debug; warn when it failed | A file is read on a card's device. A file that does not exist is not a failure | `path`, `found`, `error` |
    | `device.check` | info; warn when not ok | A device was checked | `device`, `ok`, `engine`, `error` |

    - A run with no fault writes nothing to `errors.jsonl`.
    - Running command and output tails are not debug-log data.
    - `msg` states the fact with its values, so the console and a search for a word both work: `worker-a is now failed: fake-pi: simulated crash`, `main gave worker-a the task: task one`, `the engine of main ended with code 3`. Not `The card state changed.`

## Tests

- `core/coord/tests/coord.rs`: prompt-section order and the exact `ask_first` text are owned by [prompts](./prompts.md); the lead rules for three workers stay below 3,000 characters; every example in the rules is accepted by `parse_blocks`; the [must] parallel-file rule, exact block keys, session rules, cap, direct-chat rule and locked engine-neutral wording are present.
- `core/server/tests/runtime.rs`, with the [fake Pi](./fake-pi.md) as the engine: a message on a stopped card; logged and live events with matching numbers; status through a run, a tool call, an abort, a stop and a crash; the running limit; plan events only on change; prompt assembly and restart cases from [prompts](./prompts.md); two workers assigned at once with both reports and their running counts; an unknown worker; a worker's blocks ignored; adding a card when allowed and when not; the chain cap; models; reasoning effort saved, sent to a running agent, cleared with a restart or after the run settles, and an unknown level refused; a card on a stand-in remote device whose files and command go through its host; restarts after a drop, their cap and reset, and none for a local card; bringing remote files home; scripts listed from the card's device; checking a device that works, one whose engine is missing, and one that does not exist; bounded Shell/Recent output without debug-log copies; tracking attach failure still starting the card with a visible notice and `tracking:false`; orderly stop retaining only classified Background and forced stop ending the whole tree; a failed model call kept on the card until its next run; a worker's failed model call reaching the lead as a failure; stopped tasks failed without restart; longest-idle replacement at `max_running`; task sessions and session-ID continuation; question waits and terminal-only reports; and in debug mode, a card's life and its engine traffic in the log, a crash in the error file with its reason, and hand-offs with who and why.

## Decisions

- 2026-12-19 [must] The runtime never makes one card wait for another. Each card has its own task and its own lock.
- 2026-12-19 [active] Every event is logged, including each text delta, so a page that reconnects can replay a reply in progress. The log is not trimmed in version 1.
- 2026-12-19 [replaced] A card on another device keeps its event log on the core's device. Scripts are listed for local cards only.
- 2026-12-19 [active] A card on another device keeps its event log on the core's device. Its scripts are listed from its own device.
- 2026-12-19 [replaced] When an agent on another device ends unexpectedly the card shows `failed`; the human starts it again and the session continues. It is not restarted automatically in version 1.
- 2026-12-19 [active] An agent on another device that ends unexpectedly is restarted on the same session, up to three times, after 2, 5 and 10 seconds. The human asked for this because a dropped SSH connection should not need a click to recover.
- 2026-12-19 [active] Any unexpected end on another device is treated as a drop. The runtime does not try to tell a lost connection from a crash of the agent there; the cap on tries is what stops a loop.
- 2026-12-19 [active] A human message to a card that is running is queued behind the run, not used to interrupt it. Abort is the way to interrupt.
- 2026-12-19 [active] `new_session` clears chat history (and starts a fresh session ID/file) while leaving the card's notes, detailed notes, plan and scripts untouched on disk.
- 2026-12-20 [must] Project `running` state is derived strictly from the runtime's live card states (single source of truth), so sidebar and canvas can never disagree.
- 2026-12-20 [active] `CardStatus` includes rolling `tokens_per_sec` during an active run; replacing Pi with another engine is verified by `core/agent/tests/contract.rs`.
- 2027-01-01 [replaced] `replace_system_prompt` controls only whether the engine's own built-in prompt is added. It never removes the tool's common or lead rules from the assembled prompt.
- 2027-01-01 [must] The human chose: our prompt is added, the engine's prompt is never removed. The choice no longer exists in card, engine or UI data.
- 2027-01-01 [active] The runtime passes the actual card tool list and hand-off cap into prompt construction, so a prompt does not promise a different allowance or limit from the one enforced.
- 2027-01-01 [must] Process tracking is advisory. Attach failure is visible and does not prevent an engine start. Orderly stop may leave classified Background; forced stop ends the whole engine tree.
- 2027-01-01 [must] `max_running` queues tasks, not failures. The scheduler may retire the longest-idle agent with no queued message; working, starting and message-handling agents are never retired.
- 2027-01-01 [must] Stop is not restart. A stopped task is failed with `stopped by you`, and only Retry makes it eligible.
