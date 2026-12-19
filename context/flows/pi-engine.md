# Flow: pi-engine

**Purpose:** Present Pi to the rest of the tool as an engine behind the engine-neutral agent interface, so nothing outside `core/pi` sees a Pi record or flag.
**Starts at:** `PiEngine::start`, called by the card runtime through the `Engine` trait.
**Ends with:** A `Box<dyn Agent>` and a stream of `AgentEvent`s.
**Model:** mai-code-2

The interface itself (`AgentSpec`, `AgentEvent`, `Agent`, `Engine`, `AgentError`) is `core/agent/src/lib.rs`. It holds types and traits only. This flow builds on [pi-session](./pi-session.md).

## Steps

1. **Start** — `core/pi/src/engine.rs` (`PiEngine::start`)
   - In: an `AgentSpec`.
   - Does: copies the spec into a `SessionSpec` (`engine_command` becomes `pi_command`), builds the command and starts a `PiSession`. When the spec carries a wrapper (a card on another device), the built program, arguments, working folder and variables are handed to it, and what it returns is started instead, in the current folder. Starts a task that passes every session event through step 2 and sends the results on, in order.
   - Out: the agent handle and the event receiver. The stream closes after `Exited`.
   - Fails: `AgentError::Invalid` for a spec `build_command` refuses or a wrapper that fails; `AgentError::StartFailed` when the program cannot be started.

2. **Translate** — `core/pi/src/translate.rs` (`Translator::translate`)
   - In: one `EventKind` from the session.
   - Does: maps Pi's records to the tool's events.
     - `agent_start` gives `RunStarted`; `agent_settled` gives `RunSettled` (`aborted` defaults to false).
     - `message_end` for a user message gives `UserMessage`; for an assistant message gives `AssistantMessage` with all its text blocks joined, left out when there is no text. Content may be a string or a list of blocks, and may be missing.
     - An assistant `message_end` whose `stopReason` is `error` also gives `ModelError` with the message's `errorMessage` word for word (a fixed sentence when there is none), after any `AssistantMessage` for text that did arrive. This is how a 404 or 405 from the gateway arrives: a reply with no text, after which Pi settles as if nothing were wrong.
     - `message_update` with `text_delta` or `thinking_delta` gives `TextDelta` or `ThinkingDelta`. Every `message_update` that carries `usage` is remembered.
     - After an assistant `message_end`, the remembered usage is sent once as `Usage` (input, output, `cost.total`) and forgotten.
     - `tool_execution_start`, `_update` and `_end` give `ToolStarted`, `ToolOutput` and `ToolFinished`; result text is the text blocks of the result joined.
     - `auto_retry_start`, a failed `auto_retry_end`, `compaction_start` and `extension_error` give a `Notice` that includes Pi's message. For `auto_retry_start` the notice also says how long Pi will wait and which try it is, when the record carries `delayMs`, `attempt` and `maxAttempts`: `Pi is retrying in 4s (try 2 of 3): <message>`.
     - A bad record gives a `Notice`; `Exited` gives `Exited` with the stderr tail as `detail`.
   - Out: zero or more `AgentEvent`s.
   - Fails: never. A record with a missing or unexpected field gives nothing.

3. **Act on the agent** — `core/pi/src/engine.rs` (`impl Agent`)
   - In: calls from the card runtime.
   - Does: `send` sends `prompt` with `streamingBehavior: "followUp"`, so a message sent during a run is queued by Pi and handled after it. `abort` first sends `clear_queue` so queued follow-ups are dropped, then sends `abort`. `models` sends `get_available_models` and reads `provider`, `id` and `name` (falling back to `id`) from each entry. `set_model` sends `set_model` with `provider` and `modelId`. `set_thinking` sends `set_thinking_level` with `level`. `stop` stops the session.
   - Launch: `build_command` adds `--thinking <level>` when the spec carries a reasoning effort. Without one it is left out, so Pi uses its own default.
   - Out: `Ok`, or the model list, or the exit code.
   - Fails: `PiError` maps to `AgentError`: `CommandRejected` to `Rejected`, `Timeout` to `Timeout`, `SessionEnded` to `Ended`, `InvalidSpec` to `Invalid`, `StartFailed` to `StartFailed`, `Io` to `Other`.

4. **Show a tap what passes** — `core/pi/src/engine.rs` (`PiEngine::start`, `impl Agent`); the tap is `AgentTap` in `core/agent/src/lib.rs`
   - In: the optional `tap` of the `AgentSpec`. The card runtime sets it in debug mode.
   - Does: shows the tap four kinds of thing, each as one text:
     - `Launch`, once, before the program is started: `{"program", "args", "cwd", "env_names"}` as JSON, being the command really started (after the wrapper, when there is one). Variable names only, never their values.
     - `ToEngine`, for each command sent to Pi (`prompt`, `abort`, `clear_queue`, `get_available_models`, `set_model`, `set_thinking_level`), before it is sent: the command as JSON, without the `id` the session adds.
     - `FromEngine`, for each record Pi sends: the record as JSON, or the raw line when it was not JSON.
     - `Exit`, once, when the process ends: `{"code", "stderr"}` as JSON, `stderr` being the last lines Pi wrote there.
   - The tap is shown a record before the events made from it are passed on, so whoever sees an event can rely on the tap having seen its record.
   - Without a tap, nothing changes.

## Tests

- `core/pi/tests/translate.rs`: each mapping in step 2, usage sent once, a failed reply with and without text or a message, the retry notice with its wait and try, and records that give nothing.
- `core/pi/tests/pi_engine.rs`, against the [fake Pi](./fake-pi.md): the exact event list for a basic run; a tool run; listing and setting models; setting and rejecting a thinking level; abort; aborting with a queued follow-up clears the queue first; a message sent during a run; a model call that fails; crash; bad specs; and a tap that sees the command, the records both ways and the exit, without the values of variables.
- `core/pi/tests/launch.rs`: `replace_system_prompt` gives `--system-prompt` in place of `--append-system-prompt`, and `thinking` adds `--thinking <level>`.

## Decisions

- 2026-12-19 [must] `core/agent` depends on no engine, and nothing but `core/pi` depends on Pi's shapes.
- 2026-12-19 [active] `send` always passes `streamingBehavior: "followUp"`. Pi's docs require it only during a run and do not say what happens when it is given while idle; this is assumed to be accepted. To be confirmed against real Pi.
- 2026-12-19 [active] Models are listed from a running session only. `pi --list-models` is not used, because its output format has not been read.
- 2026-12-19 [active] A failed model call is its own event, `ModelError`, not a `Notice` and not a failed card. Found on the human's first run against real Pi: Pi reports the failure only as `stopReason: "error"` and `errorMessage` on an empty assistant reply, which the translation dropped, so the chat showed nothing at all. The agent process is fine after such a failure, so the card stays `idle`.
- 2026-12-19 [active] The tool does not retry a failed model call itself. Pi already waits and retries temporary failures and says so; the tool shows that, and the page offers a Retry button. Chosen by the human.
- 2026-12-19 [active] The tap is part of the engine-neutral interface and carries plain text, so the debug log can show an engine's own records without any package but `core/pi` knowing their shape.
- 2026-12-19 [active] `Usage` is one event per finished assistant reply, not one per text delta, so a session total is a plain sum.
- 2026-12-19 [active] A card's reasoning effort is Pi's thinking level: passed as `--thinking <level>` at start when set, and changed on a live agent with the `set_thinking_level` command. When unset no flag is passed, so Pi keeps its own default for the chosen model.
