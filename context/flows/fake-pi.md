# Flow: fake-pi

**Purpose:** A stand-in for the Pi agent that speaks Pi's RPC protocol from fixed scripts, so the core and the UI can be built and tested on a machine without Pi or a gateway.
**Starts at:** The command `fake-pi --mode rpc`, started by a test or by the core in place of `pi`.
**Ends with:** JSON records on stdout that look like Pi's, and an exit code.
**Model:** mai-code-2-flash

Everything here is written from Pi's docs ([RPC mode](https://docs.pi.dev/latest/rpc), [commands](https://docs.pi.dev/latest/rpc-commands), [events](https://docs.pi.dev/latest/json)) and has not been compared with a real Pi. The first real run is expected to show differences.

## Steps

1. **Start** — `core/pi/src/bin/fake-pi.rs` (`main`)
   - In: command-line arguments, and the environment variable `FAKE_PI_SCENARIO`.
   - Does: accepts every flag real Pi takes and ignores its value, with one exception: when the variable is not set and `--model` is `scenario:<name>`, that name is the scenario. The variable wins when both are given. With neither, the scenario is `basic`.
   - Out: a running process waiting for commands on stdin. Nothing is written to stdout yet.
   - `fake-pi --version` prints `fake-pi` and its version on one line and exits 0, as `pi --version` does, so a device check has something to run.
   - Fails: `--mode` missing or not `rpc`, or an unknown scenario name: one line on stderr, exit code 2.

2. **Read commands** — `core/pi/src/bin/fake-pi.rs` (`read_commands`)
   - In: stdin, one JSON object per line, ended by LF. A CR before the LF is dropped.
   - Does: parses each line and passes it to step 3. Keeps reading while a run is in progress.
   - Out: one command at a time.
   - Fails: a line that is not JSON gets `{"type":"response","command":"parse","success":false,"error":"Failed to parse command: ..."}` and reading continues. When stdin closes, the process exits with code 0, except in the `silent` scenario.

3. **Answer a command** — `core/pi/src/bin/fake-pi.rs` (`handle_command`)
   - In: one command. Its `id`, when present, is copied into the response.
   - Does:
     - `get_state`: answers with `isStreaming`, `sessionId`, `messageCount` and `model`.
     - `get_available_models`: answers with two made-up models.
     - `set_model`: succeeds for those two models.
     - `set_thinking_level`: succeeds for `off`, `minimal`, `low`, `medium`, `high`, `xhigh` and `max`, and rejects any other level.
     - `clear_queue`: removes queued follow-up prompts and answers with them under `data.followUp`.
     - `prompt` while idle: answers `{"disposition":"started"}`, then starts step 4. A `streamingBehavior` field is accepted and ignored.
     - `prompt` during a run with `streamingBehavior` set: answers `{"disposition":"queued"}` and keeps the message. When the run reaches its `agent_end`, the next queued message starts a new run (`agent_start` onward) and `agent_settled` is written once, after the last run.
     - `abort`: stops a run in progress (step 5) and drops queued messages, then answers success. Answers success at once when idle.
   - Out: exactly one `response` record per command.
   - Fails: `prompt` during a run with no `streamingBehavior`, `set_model` with an unknown model, `set_thinking_level` with an unknown level, and any other command type each get `success: false` with an `error` text.

4. **Play the scenario** — `core/pi/src/bin/fake-pi.rs` (`play`)
   - In: the scenario name and the prompt text.
   - Does: writes the scenario's records in order, one per line, with a short pause between them.
     - `basic`: one assistant reply in two text deltas. The record order is the one in the "Event sequence" example of the events page, ending with `agent_end` and `agent_settled` (`aborted: false`).
     - `echo`: like `basic`, but the reply is the prompt's own text, sent as one text delta. Tests use it to make an agent say anything they need.
     - `tool`: a reply that calls the `bash` tool (`toolcall_start`, `toolcall_delta`, `toolcall_end`, then `tool_execution_start`, `tool_execution_update`, `tool_execution_end`), followed by a second turn with a text reply.
     - `slow`: like `basic`, but fifty text deltas 100 ms apart, so a test can stop it part-way.
     - `garbage`: like `basic`, with three extra lines mixed in: one that is not JSON, one valid record ending in CR LF, and one valid record with the character U+2028 inside a string.
     - `big`: like `basic`, with one text delta 200,000 characters long.
     - `crash`: starts like `basic`, then after the first text delta writes the line `fake-pi: simulated crash` to stderr and exits with code 3. After answering the prompt it answers no other command.
     - `error`: the model call fails. After the user message it writes an assistant `message_start` and a `message_end` whose message has no content, `stopReason: "error"` and an `errorMessage` starting with `404`, then `turn_end`, `agent_end` and `agent_settled` (`aborted: false`). No `message_update`. The process stays up and answers later commands, as real Pi does.
     - `retry`: a temporary failure that Pi gets over. After the user message it writes `auto_retry_start` (`attempt: 1`, `maxAttempts: 3`, `delayMs: 1000`, an `errorMessage` starting with `429`), waits one second, writes `auto_retry_end` (`success: true`, `attempt: 1`), then replies like `basic` with the text `Recovered after a retry.`
     - `wait`: a model that is slow to start. After the user message it writes nothing for eight seconds, then replies like `basic`. An `abort` during the silence ends the run at once.
     - `silent`: answers no command, plays nothing, and keeps running when stdin closes. It exits by itself with code 0 after 60 seconds, so a failed test leaves nothing behind.
   - Out: session event records on stdout. Stdout is flushed after every record.
   - Fails: nothing beyond the `crash` scenario, which fails on purpose.

5. **Abort a run** — `core/pi/src/bin/fake-pi.rs` (`abort_run`)
   - In: an `abort` command during a run.
   - Does: stops writing scenario records, then writes `agent_end` and `agent_settled` with `aborted: true`.
   - Out: those two records, then the `abort` response from step 3.
   - Fails: nothing.

## Tests

- `core/pi/tests/fake_pi.rs`: starts the fake and checks, per scenario, the order and `type` of the records it writes; that `id` is copied to the response; the error answers in steps 2 and 3; that `set_thinking_level` accepts the levels and rejects others; that `clear_queue` removes queued prompts and returns them; that `abort` ends a `slow` run with `aborted: true`; the exit codes for closed stdin, a bad scenario name and `crash`; that `silent` answers nothing and outlives its stdin closing; `echo`; the scenario taken from `--model`; a prompt queued during a run; abort dropping the queue; a failed model call that leaves the process running; a retry that succeeds; and a silent start that can be aborted.

## Decisions

- 2026-12-19 [active] The scenario is chosen by an environment variable, not a flag, so the command line is the same one real Pi gets.
- 2026-12-19 [active] The fake is a program in the core package, so tests can find it and the UI can be shown working on a machine without Pi.
- 2026-12-19 [replaced] `follow_up` and `steer` are not handled yet. They are added when the lead-and-workers flow needs them.
- 2026-12-19 [active] Queued messages are handled through `prompt` with `streamingBehavior`, which is what the Pi engine sends. The separate `follow_up` and `steer` commands are still not handled.
- 2026-12-19 [active] `error`, `retry` and `wait` were added after the first run against real Pi, to stand in for what was seen there: a gateway answering 404, Pi retrying, and a model that took 50 seconds to send its first word.
- 2026-12-19 [active] `--model scenario:<name>` picks the scenario, so each card in a test or a demo can play a different one.
