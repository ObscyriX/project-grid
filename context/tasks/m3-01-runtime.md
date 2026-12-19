# Task: m3-01-runtime

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [card-runtime](../flows/card-runtime.md)
**Depends on:** nothing; every package it uses is finished.

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Implement the card runtime: start each card's agent, log and broadcast its events, keep its status, refresh its plan, and carry out hand-offs between a lead card and its workers (steps 4 to 6 of `context/flows/assign-and-report.md` are also yours).

## Background

The project is a web app that runs AI agent sessions as cards. Its core is a Rust workspace with one package per part, so that any part can be replaced later. A package uses only what another package exports, and knowledge of one outside tool stays in one package. The finished packages you build on, each with a flow file in `context/flows`: `core/agent` (the engine-neutral agent interface), `core/pi` (the Pi engine and the fake Pi used in tests), `core/store` (projects and cards on disk), `core/vcs` (git), `core/coord` (hand-off text), `core/host` (devices). Read their `src/lib.rs` for the public API.

## Files

Create or change only these. They exist already, holding the public interface with `todo!()` bodies:

- `core/server/src/runtime.rs`. You may add private modules in a folder `core/server/src/runtime/` if the file grows too large; keep the same public names in `runtime.rs`.

Do not touch:

- `core/server/src/http.rs`, `main.rs`, `lib.rs`: another task is writing the first two now.
- Any `Cargo.toml`. Other tasks run at the same time. If you need a dependency that is not there, name it in your plan.
- Any file under a `tests` folder. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Any other package.

## Interface

The stub files hold it. Keep every public name and signature as it is, because the tests are compiled against them. Private items are yours to choose.

## Rules

- No card waits for another. Give each running card its own task that reads its event stream. Never hold a lock while awaiting something that belongs to another card, and never hold a std lock across an `.await`.
- Events are numbered by `Store::append_event`; send each to the broadcast channel (capacity 4096) with the same number. Runtime events (`state`, `plan`, `assignment`) go through the same path.
- `state` events are written only when the state changes. A fresh card is `stopped` with no event.
- A card on device `local` uses the store's paths and gets no wrapper. Any other device: get the host from `options.hosts`, build paths with `host.home()` and `host.join` under `.aic/projects/<project>/`, read and write card files through the host, and give the engine a `CommandWrapper` that calls `host.wrap`. The event log always uses the store.
- The engine command is the device's `engine_command` when it has one, else `options.engine_commands` for the card's engine.
- Pass only script folders that exist, and only for local cards.
- Hand-offs: only a card without a parent has its replies searched. Match a worker by ID or name, ignoring case, among the cards whose parent is the lead. Internal messages (tasks, reports, problems) do not reset the chain count; a human `send` does. The report text is the worker's last reply in that run, and it names the worker by its name. An assignment whose worker cannot be started, or whose agent ends before settling, is `failed` and the lead is told.
- `set_model` saves `provider/id` only after a running agent accepted it. `set_prompt` during a run restarts the card when that run settles.
- It must build and pass on Windows and Linux.
- Do not run `cargo fmt` or any tool that rewrites files outside this brief. Format only your own files, for example `rustfmt --edition 2021 <file>`.
- Other tasks edit other files of this workspace at the same time. A build error in a file that is not yours is not yours to fix: wait a minute and build again.

## Out of scope

- HTTP, WebSocket, the program's `main`. Git. Reconnecting to a device.

## Check

Run from the repo root:

```
cargo test -p aic-server --test runtime
```

Done means every test in that output passes.

## Your plan

- [x] Replace the stub with a runtime-owned store/options, a 4096-capacity event broadcaster, an assignment ID source, and a registry of per-card slots. Protect the registry and short-lived metadata (status, plan text, chain count, assignments, starting/stopping/pending-restart flags) with `std::sync::Mutex` guards that are never held across `.await`; protect each card's own agent/session lifecycle with its own `tokio::sync::Mutex` so separate cards never wait on one another.
- [x] Implement per-card startup and status initialization: load and validate the project, card, engine, device and running limit; choose the device command; reserve the running slot; build local or remote paths and the full system prompt; construct an `AgentSpec`; start the engine; emit `idle`; and spawn one pump task dedicated to that card's event receiver.
- [x] In each card's pump task, serialize an agent event by appending it through `Store::append_event`, broadcasting an `Envelope` with the same sequence number, and then applying the matching status change; track cumulative usage, the current reply/action, tool calls, process exit/crash detail, and state-only-on-change events through one shared event-recording path that is also used for runtime `state`, `plan`, and `assignment` events.
- [x] Implement send, abort, stop, restart, project stop and shutdown over the per-card lifecycle lock; keep idle agents alive, translate agent errors, respect `stop_grace`, and release running reservations before later starts without holding a global or another card's lock while awaiting process control.
- [x] Implement plan refresh after tool completion and settlement, reading through the selected local/remote path, parsing items, and logging only changed plan text; expose fresh, readable `CardStatus` and live `Envelope` subscriptions at all times.
- [x] Implement hand-off processing for a settled parentless lead: parse all blocks, ignore replies from cards with parents, atomically apply the chain cap per internal reply chain, create and log assignments, and spawn independent sends/starts for all valid workers so no worker or lead waits for another. On worker settlement, log `reported` and queue a fenced-safe report to the lead; on start failure or pre-settlement exit, mark `failed` and queue the problem.
- [x] Implement `aic-new-card` handling in the same reply task, enforcing the project switch and store name/card limits, creating the prompt under the new card's `parent`/`created_by = "lead"` fields, and sending any failure back as a safe problem message. Reset only the lead's chain counter on an external human send, not on internal reports, tasks, or problems.
- [x] Implement model listing, model changes and prompt changes: persist a model immediately when stopped, but when running save `provider/id` only after the agent accepts it; make `set_prompt` persist the file, request an immediate restart while idle, or set a pending restart while busy and apply it after settlement without interrupting the run.
- [x] Implement file and system-prompt resolution: for `local`, use Store path/read/write APIs and omit a command wrapper; for another device, look it up through `options.hosts`, join all card/chat/working paths under the host home `.aic/projects/<project>/`, read/write card files through the host, select that device's `engine_command` when present, and provide a `CommandWrapper` backed by `host.wrap`. Pass only existing local script folders and always retain event logs in the store.
- [x] Implement `RuntimeOptions::with_pi`, `DefaultHosts`, and the remaining public status/query/accessor methods, keeping every public signature unchanged.
- [x] Format only `core/server/src/runtime.rs` (plus any allowed runtime-only private module if needed), run `cargo test -p aic-server --test runtime`, and record the exact result in this brief.

### Questions

- nothing

### Looks wrong

- nothing

## Review of plan

Approved, 2026-12-19. Notes to follow while coding:

- **Order of numbers and live events.** Events for one card can come from more than one task (its own pump, and another card's pump writing an `assignment` event into the lead's log). Take a per-card `std::sync::Mutex` around `append_event` plus the broadcast `send`, both of which are synchronous, so the live order always matches the numbers.
- **Act on each reply as it arrives.** Search a parentless card's `AssistantMessage` for blocks when that event comes, not when the run settles, so workers start while the lead carries on.
- **Reports.** When a worker's run settles, report every open assignment that worker has in one message: the worker's name and all its replies since the first of those tasks was given, joined by blank lines. A worker given two tasks in one reply handles the second after the first and settles once.
- **Calls return when their effect is visible.** `start_card` returns once the state is `idle`. `stop_card` returns once the `exited` event and the `stopped` state are logged. `shutdown` returns once every card is stopped. Stopping a card that is not running is fine and logs nothing.
- **Status lives as long as the runtime.** Tokens and cost keep adding up across a stop and a start. For a card with no slot yet, `last_seq` is the number of the last event in its log, read once when the slot is made.
- **A stop the human asked for is `stopped`, never `failed`,** whatever the exit code. Any other exit with a code that is not 0 is `failed` with the event's `detail`.
- **Problem messages quote what the lead wrote,** such as the name of a worker that does not exist, so the lead can see what to fix.
- **The human's first message to a stopped card** must not be lost between starting the agent and sending: start, then send.

## Result

Final check (the whole test file also passed three consecutive times beforehand):

```text
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.95s
     Running tests\runtime.rs (target\debug\deps\runtime-40911bb6e069de21.exe)

running 20 tests
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.17s
test unknown_projects_and_cards_are_not_found ... ok
test a_device_that_is_not_in_the_project_is_not_found ... ok
test a_crash_marks_the_card_failed_with_the_reason ... ok
test a_message_starts_a_stopped_card_and_the_run_is_logged ... ok
test the_system_prompt_has_the_cards_prompt_then_the_tools_rules ... ok
test a_card_on_another_device_uses_that_devices_files_and_command ... ok
test a_tool_call_is_logged_and_cleared ... ok
test models_are_listed_and_the_choice_is_saved ... ok
test a_lead_adds_a_card_only_when_that_is_switched_on ... ok
test a_prompt_changed_during_a_run_takes_effect_after_it ... ok
test abort_ends_the_run_and_keeps_the_agent ... ok
test an_unknown_worker_is_reported_back_to_the_lead ... ok
test shutdown_stops_every_card ... ok
test blocks_in_a_workers_reply_do_nothing ... ok
test the_running_limit_is_enforced ... ok
test the_plan_is_logged_when_it_changes_and_only_then ... ok
test changing_the_prompt_restarts_a_running_agent ... ok
test stop_ends_the_agent_and_a_later_message_carries_on ... ok
test a_lead_hands_out_two_tasks_and_gets_both_reports ... ok
test a_lead_cannot_assign_without_end ... ok

test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.30s
```

## Handover

Done: implemented `core/server/src/runtime.rs` with per-card agent pumps and lifecycle locks, ordered log/live events, status and plan tracking, start/send/abort/stop/restart/shutdown, model and prompt handling, local/remote paths, and assignments/reports/new-card hand-offs. Formatted only this file. All 20 runtime tests passed three consecutive runs, so there was no flakiness.

Left: none.

Surprised: the prompt file and generated `system-prompt.md` must be separate; the initial implementation wrote the generated prompt over `prompt.md`, so the corrected implementation now preserves the source prompt and writes the engine-facing file separately.

Known limits: no runtime behaviour beyond the approved flow and this test surface was added; remote reconnection remains out of scope.

## Follow-up 1 (lead agent, 2026-12-19)

The human asked for three things that were planned for cards on another device and not built. The flow file has new steps 10, 11 and 12 and three changed decisions; read them. `core/server/tests/runtime.rs` has five new tests at its end, and its stand-in device now also lists folders.

Stubs are in `core/server/src/runtime.rs`: the field `RuntimeOptions::restart_delays` (already filled in by `with_pi`), and `Runtime::sync_remote_files` and `Runtime::scripts` in a second `impl Runtime` block near the top. Move them wherever suits you; keep their signatures.

1. **Restart after a drop** (step 10). When the agent of a card whose device is not `local` ends and nobody asked it to stop: write a `notice` event such as `Lost the agent on <device label>. Restarting, try 1 of 3.`, wait `restart_delays[n]`, and start the card again. Keep a count of tries per card; set it to zero when a run settles with `aborted` false. When the count has reached `restart_delays.len()`, or the list is empty, the card is `failed` with the detail, as now. A restart that fails to start counts as a try and leads to the next one. Never restart a card on `local`, a card the human stopped, or a card being stopped by `stop_project` or `shutdown`. The wait must not block any other card or hold a lock; if the human starts or stops the card during the wait, the pending restart does nothing.
2. **Bring remote files home** (step 11). `sync_remote_files` reads notes, detailed notes and plan of each non-local card through its host and writes them with `Store::write_card_file`. A file the device does not have is skipped.
3. **Scripts** (step 12). `scripts` asks the store for a local card. For a card on another device it uses the new `Host::list_dirs` on the project's shared `scripts` folder and on the card's own, reads `<folder>/SKILL.md` through the host, skips folders without one, and builds each entry with `aic_store::script_from_skill` (path: the script's folder on the device). When starting a card on another device, pass the script folders that exist there to the engine, as is already done for local cards.

`Host::list_dirs` and `script_from_skill` are being implemented by two other agents right now. Until they are in, `aic-host` or `aic-store` may not compile or may panic with "not yet implemented": wait two minutes and try again, up to eight times.

Change only `core/server/src/runtime.rs` (and its private modules). Check: `cargo test -p aic-server --test runtime` (25 tests). Run the whole file three times in a row at the end and say in the result whether any run failed.

### Result of follow-up 1

All three requested runs passed.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.61s
    Running tests\runtime.rs (target\debug\deps\runtime-c8b8cb6443d03766.exe)

running 25 tests
    Blocking waiting for file lock on build directory
   Compiling aic-pi v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\pi)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.12s
test a_device_that_is_not_in_the_project_is_not_found ... ok
test scripts_are_listed_from_the_cards_own_device ... ok
test files_of_a_card_on_another_device_can_be_brought_home ... ok
test unknown_projects_and_cards_are_not_found ... ok
test a_message_starts_a_stopped_card_and_the_run_is_logged ... ok
test a_tool_call_is_logged_and_cleared ... ok
test a_crash_marks_the_card_failed_with_the_reason ... ok
test an_agent_on_this_device_is_not_restarted ... ok
test an_unknown_worker_is_reported_back_to_the_lead ... ok
test models_are_listed_and_the_choice_is_saved ... ok
test abort_ends_the_run_and_keeps_the_agent ... ok
test the_system_prompt_has_the_cards_prompt_then_the_tools_rules ... ok
test a_lead_adds_a_card_only_when_that_is_switched_on ... ok
test a_card_on_another_device_uses_that_devices_files_and_command ... ok
test a_prompt_changed_during_a_run_takes_effect_after_it ... ok
test changing_the_prompt_restarts_a_running_agent ... ok
test shutdown_stops_every_card ... ok
test the_plan_is_logged_when_it_changes_and_only_then ... ok
test blocks_in_a_workers_reply_do_nothing ... ok
test stop_ends_the_agent_and_a_later_message_carries_on ... ok
test the_running_limit_is_enforced ... ok
test a_lead_cannot_assign_without_end ... ok
test an_agent_on_another_device_is_restarted_after_it_drops ... ok
test a_lead_hands_out_two_tasks_and_gets_both_reports ... ok
test a_run_that_settles_resets_the_restart_count ... ok

test result: ok. 25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 19.98s
```

## Follow-up 2 (lead agent, 2026-12-19)

The human wants to add other machines from the page and test them. The flow file has a new step 13, "Check a device", and `core/server/tests/runtime.rs` has three new tests at its end. The stub `Runtime::check_device` and the type `DeviceCheck` are in `core/server/src/runtime.rs`.

- `device` is `local` or the ID of one of the project's devices; anything else is `NotFound`, as is an unknown project.
- The command is the device's `engine_command` when it has one, else `options.engine_commands["pi"]`, with `--version` added. `HostProvider::host_for` takes a card, so get the host by passing it a temporary card whose `device` is the ID being checked (nothing is saved); the tests' provider decides by `card.device`. Pass the command through `host.wrap` (no working folder, no environment), and run the result on this device with `tokio::process::Command`: stdin closed, stdout and stderr captured, 20 second limit, killed when the limit passes.
- Exit code 0: `ok: true`, `engine` is the first line of stdout, trimmed. Anything else: `ok: false`, `engine: None`, and `error` is stderr trimmed, or the reason the program could not be started, or a line saying it took too long.
- It starts no agent and changes no card.

The fake Pi's `--version` is being added by another agent right now; until it is in, the first test fails because the fake exits with code 2. Wait two minutes and try again, up to five times.

Change only `core/server/src/runtime.rs` (and its private modules). Check: `cargo test -p aic-server --test runtime` (28 tests), three times in a row.

### Result of follow-up 2

All three requested runs passed.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.84s
     Running tests\runtime.rs (target\debug\deps\runtime-ffee71e1c3e57a05.exe)

running 28 tests
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.18s
test a_device_without_the_engine_fails_its_check ... ok
test a_device_that_is_not_in_the_project_is_not_found ... ok
test scripts_are_listed_from_the_cards_own_device ... ok
test files_of_a_card_on_another_device_can_be_brought_home ... ok
test a_message_starts_a_stopped_card_and_the_run_is_logged ... ok
test a_crash_marks_the_card_failed_with_the_reason ... ok
test unknown_projects_and_cards_are_not_found ... ok
test a_lead_adds_a_card_only_when_that_is_switched_on ... ok
test models_are_listed_and_the_choice_is_saved ... ok
test a_tool_call_is_logged_and_cleared ... ok
test an_agent_on_this_device_is_not_restarted ... ok
test abort_ends_the_run_and_keeps_the_agent ... ok
test a_devices_own_engine_command_is_the_one_checked ... ok
test an_unknown_worker_is_reported_back_to_the_lead ... ok
test blocks_in_a_workers_reply_do_nothing ... ok
test a_card_on_another_device_uses_that_devices_files_and_command ... ok
test a_prompt_changed_during_a_run_takes_effect_after_it ... ok
test the_system_prompt_has_the_cards_prompt_then_the_tools_rules ... ok
test changing_the_prompt_restarts_a_running_agent ... ok
test a_device_can_be_checked ... ok
test shutdown_stops_every_card ... ok
test the_running_limit_is_enforced ... ok
test the_plan_is_logged_when_it_changes_and_only_then ... ok
test a_lead_cannot_assign_without_end ... ok
test stop_ends_the_agent_and_a_later_message_carries_on ... ok
test a_lead_hands_out_two_tasks_and_gets_both_reports ... ok
test an_agent_on_another_device_is_restarted_after_it_drops ... ok
test a_run_that_settles_resets_the_restart_count ... ok

test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.09s
```

## Follow-up 3 (lead agent, 2026-12-19)

The human asked for a debug mode with a log that is easy to search. The flow file has a new step 14, "Write the debug log", with a table of fourteen events; read it and [debug-log](../flows/debug-log.md). `core/server/tests/runtime.rs` has three new tests at its end. `RuntimeOptions` has a new field `debug` (an `aic_debug::DebugLog`, off unless set), `Runtime::debug()` returns it, and the `AgentSpec` you build has a new field `tap`, set to `None` for now.

- Write each event of the table where it happens, with `debug.log(Entry::new(level, "card.start", "<one sentence>").card(project, card).data(json!({...})))`. Use exactly the event names, levels and `data` keys of the table. Every `msg` is one short, plain sentence and never empty.
- Make a private type that implements `aic_agent::AgentTap` and give it to each agent you start, when `debug.enabled()`. For every kind it writes the text to the card's engine file with `debug.engine(project, card, direction, text)`. For `Launch` it also logs `engine.launch`, and for `Exit` `engine.exit`, with the parsed JSON as `data`. `engine.exit` is `info` when the tool itself asked the agent to stop (a stop, a restart for a new prompt, a shutdown) and `error` otherwise.
- `card.state` goes where the state is set: `info`, or `error` for `failed`, with `state` and `detail`.
- The `handoff.*` entries carry the lead's project and card. `handoff.report` has `status` `reported` or `failed`, and the same `id` as its `handoff.assign`.
- `device.read` and `device.write` are for the card files read and written through the card's paths. A file that does not exist is not a failure: `debug` level, `found: false`.
- A run in which nothing goes wrong must write nothing at level `warn` or `error`; a test checks that the error file stays empty.
- With debug mode off, do no extra work: check `debug.enabled()` before building `data` that costs anything.

The Pi engine's side of the tap and the `aic-debug` package are both finished and tested, so every test can pass.

Change only `core/server/src/runtime.rs` (and its private modules). Check: `cargo test -p aic-server --test runtime` (31 tests), three times in a row.

### Result of follow-up 3

All three requested runs passed.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.43s
     Running tests\runtime.rs (target\debug\deps\runtime-6bed64962650fc25.exe)

running 31 tests
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.18s
test a_device_without_the_engine_fails_its_check ... ok
test a_device_that_is_not_in_the_project_is_not_found ... ok
test files_of_a_card_on_another_device_can_be_brought_home ... ok
test scripts_are_listed_from_the_cards_own_device ... ok
test a_devices_own_engine_command_is_the_one_checked ... ok
test debug_mode_logs_a_cards_life_and_what_the_engine_said ... ok
test a_message_starts_a_stopped_card_and_the_run_is_logged ... ok
test a_tool_call_is_logged_and_cleared ... ok
test a_crash_marks_the_card_failed_with_the_reason ... ok
test an_unknown_worker_is_reported_back_to_the_lead ... ok
test unknown_projects_and_cards_are_not_found ... ok
test an_agent_on_this_device_is_not_restarted ... ok
test a_lead_adds_a_card_only_when_that_is_switched_on ... ok
test abort_ends_the_run_and_keeps_the_agent ... ok
test blocks_in_a_workers_reply_do_nothing ... ok
test in_debug_mode_a_crash_is_in_the_error_file_with_its_reason ... ok
test models_are_listed_and_the_choice_is_saved ... ok
test a_device_can_be_checked ... ok
test a_card_on_another_device_uses_that_devices_files_and_command ... ok
test a_prompt_changed_during_a_run_takes_effect_after_it ... ok
test changing_the_prompt_restarts_a_running_agent ... ok
test shutdown_stops_every_card ... ok
test the_running_limit_is_enforced ... ok
test stop_ends_the_agent_and_a_later_message_carries_on ... ok
test a_lead_cannot_assign_without_end ... ok
test in_debug_mode_hand_offs_are_logged_with_who_and_why ... ok
test the_plan_is_logged_when_it_changes_and_only_then ... ok
test an_agent_on_another_device_is_restarted_after_it_drops ... ok
test a_lead_hands_out_two_tasks_and_gets_both_reports ... ok
test a_run_that_settles_resets_the_restart_count ... ok

test result: ok. 31 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.74s
```

## Follow-up 4 (lead agent, 2026-12-19)

The human ran the tool against real Pi. When the gateway refuses a model (404, 405), the run settles normally with no reply, and until now nothing said why. The engine now sends `AgentEvent::ModelError { text }` for it (see [pi-engine](../flows/pi-engine.md), step 2), and `CardStatus` has a new field `last_error`. The flow file has three additions: a line under step 2, a line under step 6, and in step 14 a new event `engine.model_error` plus a rule about what `msg` says. `core/server/tests/runtime.rs` has three new tests at its end. The `ModelError` arm in `pump` is an empty stub today.

1. **Keep the failure.** On `ModelError`, set the card's `status.last_error` to the text. Do not change the card's state: the agent is alive and the run settles to `idle` as usual. Clear `last_error` when the card's next run starts (`RunStarted`), not when the card is stopped.
2. **Tell the lead.** When a run settles in which the model call failed, and the card has open assignments, do not send a report. Fail those assignments and tell the lead which worker failed and the error text, through the same path a crashed worker takes (`fail_worker_assignments`). Remember per run whether it had a model error; forget it when the next run starts.
3. **Debug log.** `engine.model_error`, level `error`, `data`: `error` (the text) and `model` (the card's saved model, or null).
4. **What `msg` says.** A browser test of debug mode showed every entry saying things like "The card state changed.", which tells a reader nothing. Each `msg` must state the fact with its values, as the flow file's examples show: the card and its new state and reason; who gave whom which task; the program that was started; the exit code; the error text. Go through every `debug.log` call you wrote.

The fake Pi's `error` scenario and the engine's translation are being finished by other agents right now. Until both are in, the three new tests fail (the fake refuses the scenario name, or no `ModelError` arrives). If only those fail, wait two minutes and run again, up to eight times. The http agent is editing `main.rs` at the same time; do not touch it.

Change only `core/server/src/runtime.rs` (and its private modules). Check: `cargo test -p aic-server --test runtime` (34 tests), three times in a row.

### Result of follow-up 4

All three requested runs passed.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.59s
     Running tests\runtime.rs (target\debug\deps\runtime-6bed64962650fc25.exe)

running 34 tests
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.27s
test a_device_that_is_not_in_the_project_is_not_found ... ok
test a_device_without_the_engine_fails_its_check ... ok
test files_of_a_card_on_another_device_can_be_brought_home ... ok
test a_message_starts_a_stopped_card_and_the_run_is_logged ... ok
test a_tool_call_is_logged_and_cleared ... ok
test abort_ends_the_run_and_keeps_the_agent ... ok
test scripts_are_listed_from_the_cards_own_device ... ok
test a_crash_marks_the_card_failed_with_the_reason ... ok
test an_agent_on_this_device_is_not_restarted ... ok
test a_devices_own_engine_command_is_the_one_checked ... ok
test a_lead_adds_a_card_only_when_that_is_switched_on ... ok
test an_unknown_worker_is_reported_back_to_the_lead ... ok
test unknown_projects_and_cards_are_not_found ... ok
test debug_mode_logs_a_cards_life_and_what_the_engine_said ... ok
test blocks_in_a_workers_reply_do_nothing ... ok
test in_debug_mode_a_crash_is_in_the_error_file_with_its_reason ... ok
test a_card_on_another_device_uses_that_devices_files_and_command ... ok
test a_prompt_changed_during_a_run_takes_effect_after_it ... ok
test in_debug_mode_a_failed_model_call_is_in_the_error_file ... ok
test a_workers_failed_model_call_reaches_the_lead_as_a_failure ... ok
test models_are_listed_and_the_choice_is_saved ... ok
test changing_the_prompt_restarts_a_running_agent ... ok
test a_failed_model_call_is_kept_on_the_card_until_its_next_run ... ok
test a_device_can_be_checked ... ok
test the_system_prompt_has_the_cards_prompt_then_the_tools_rules ... ok
test a_lead_cannot_assign_without_end ... ok
test shutdown_stops_every_card ... ok
test the_running_limit_is_enforced ... ok
test a_lead_hands_out_two_tasks_and_gets_both_reports ... ok
test in_debug_mode_hand_offs_are_logged_with_who_and_why ... ok
test an_agent_on_another_device_is_restarted_after_it_drops ... ok
test stop_ends_the_agent_and_a_later_message_carries_on ... ok
test the_plan_is_logged_when_it_changes_and_only_then ... ok
test a_run_that_settles_resets_the_restart_count ... ok

test result: ok. 34 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.43s
```