# Flow: pi-session

**Purpose:** Run one Pi agent process for one card: start it, send it commands, turn what it writes into numbered events, and stop it. Every other flow that talks to an agent goes through this one.
**Starts at:** `PiSession::start`, called by the card flows.
**Ends with:** A stream of numbered events for the caller, and an exit code when the process ends.
**Model:** mai-code-2

This flow covers a Pi process on the same device as the core. Starting Pi on another device over SSH is added by a later flow, which changes only how the command in step 1 is run.

All of it lives in the package `core/pi` (`aic-pi`), the only package that knows anything about Pi. A later flow in the same package turns these raw events into the tool's own engine-neutral events, which is what the rest of the core and the UI see.

The protocol is Pi's RPC mode: [overview](https://docs.pi.dev/latest/rpc), [commands](https://docs.pi.dev/latest/rpc-commands), [events](https://docs.pi.dev/latest/json), [command line](https://docs.pi.dev/latest/cli). It has been read, not run.

## Steps

1. **Build the command** — `core/pi/src/launch.rs` (`build_command`)
   - In: a `SessionSpec`: the Pi command, working folder, session ID, session folder, and optionally a model, a tool list, a reasoning-effort thinking level, a system-prompt file, skill folders and environment variables.
   - Does: produces the program and its arguments: `--mode rpc --session-id <id> --session-dir <dir>`, then `--model`, `--tools` (joined with commas), `--thinking <level>`, `--append-system-prompt <file>` and one `--skill <dir>` per folder, each only when given. `SessionSpec` has no replacement flag.
   - The engine's own prompt therefore stays first. Only names and paths go on the command line, never free text.
   - Out: a `LaunchCommand`: program, arguments, working folder, environment.
   - Fails: `InvalidSpec` when the Pi command is empty, or the session ID is empty, has a character other than letters, digits, `.`, `_` and `-`, or does not start and end with a letter or digit. All errors in this flow are cases of `PiError`, in `core/pi/src/error.rs`.

2. **Start the process** — `core/pi/src/session.rs` (`PiSession::start`), exported through `core/pi/src/lib.rs`, which only declares the modules and re-exports their public names
   - In: a `LaunchCommand` and optional engine-neutral `AgentProcessOwner` plus `AgentProcessLifecycle`.
   - Does: starts the program in the working folder with stdin, stdout and stderr as pipes, and with the command's environment variables added to the core's own. Begins reading stdout (step 3) and stderr at once, and never stops reading either, because Pi stalls when its output is not read.
   - Does: prepares the command through the lifecycle, spawns it, and immediately hands the child handle to `attach`. `core/pi` receives only an opaque engine handle and sees no OS process API.
   - Does: an attach error emits `ProcessTrackingFailed` before normal session events. The engine continues without process tracking.
   - Out: a `PiSession` handle and the receiving end of its event stream.
   - Fails: `StartFailed` with the system's error text when the program cannot be started.

3. **Split the output into records** — `core/pi/src/framing.rs` (`RecordReader`)
   - In: bytes from stdout, in whatever chunks they arrive.
   - Does: cuts records at LF only, drops one CR before the LF, and parses each record as JSON. A record that arrives in several chunks is joined. Other line-break characters inside a record, such as U+2028, do not cut it.
   - Out: one parsed record at a time, in order.
   - Fails: a record that is not JSON is passed on as a bad record with its text, and reading continues.

4. **Sort and number the records** — `core/pi/src/session.rs` (`dispatch`)
   - In: one record from step 3.
   - Does: a record of type `response` whose `id` matches a waiting command completes that command (step 5) and is not an event. Every other record becomes an event, including a `response` nobody is waiting for. Each event gets the next number, starting at 1 and rising by 1, and the time it was received.
   - Out: `SessionEvent`s on the event stream, in the order Pi wrote them. A slow caller never blocks reading.
   - Fails: nothing; bad records become `BadRecord` events.

5. **Send a command** — `core/pi/src/session.rs` (`PiSession::send`)
   - In: a JSON command with a `type`, and a time limit.
   - Does: adds an `id` not used before in this session, writes the command as one line ended by LF, and waits for the `response` with that `id`. Several commands can wait at once. `prompt` and `abort` are short forms of `send`.
   - Out: the response's `data`.
   - Fails: `CommandRejected` with Pi's error text when the response has `success: false`; `Timeout` when no response arrives in time; `SessionEnded` when the process has ended or ends while waiting.

6. **Notice the end** — `core/pi/src/session.rs` (`watch_exit`)
   - In: stdout closing, or the process exiting.
   - Does: fails every waiting command with `SessionEnded`, then sends one last event, `Exited`, carrying the exit code and the last lines Pi wrote to stderr.
   - Out: the `Exited` event; the event stream then closes.
   - Fails: nothing.

7. **Stop** — `core/pi/src/session.rs` (`PiSession::stop`)
   - In: a grace period.
   - Does: closes stdin, asks the engine to shut down in an orderly way, and waits. This path can leave classified Background processes alive.
   - Does: after grace, asks the opaque lifecycle to force-stop the engine tree. The host uses the Job Object or process group so a `cmd` wrapper cannot leave the real engine running.
   - Out: the exit code, or none if it was killed. Step 6 still sends `Exited`.
   - Fails: nothing; stopping a session that has already ended returns its exit code.

## Tests

- `core/pi/tests/launch.rs`: the arguments built for a full and a minimal `SessionSpec`, the `--thinking` flag when set, and each `InvalidSpec` case.
- `core/pi/tests/framing.rs`: records split across chunks, CR LF endings, U+2028 inside a string, a bad record between good ones, many records in one chunk.
- `core/pi/tests/pi_session.rs`, against the [fake Pi](./fake-pi.md):
  - a prompt on the `basic` scenario gives events numbered 1, 2, 3 and so on, in Pi's order, ending with `agent_settled`;
  - a response is returned to its command and does not appear as an event;
  - two commands waiting at once each get their own response;
  - a rejected command gives `CommandRejected`; on the `silent` scenario, which answers nothing, a command gives `Timeout`;
  - `stop` on `silent`, which ignores its stdin closing, kills it after the grace period and returns no exit code;
  - the lifecycle receives prepare, attach and force-tree-stop calls without exposing an OS handle to the package; an attach failure still gives a working session and `ProcessTrackingFailed`;
  - `abort` during `slow` ends the run with `agent_settled` and `aborted: true`;
  - `garbage` gives one `BadRecord` event and loses no good record;
  - `big` arrives whole;
  - `crash` fails a command that is waiting with `SessionEnded`, gives `Exited` with code 3 and the stderr line, and a command sent afterwards also gives `SessionEnded`;
  - `stop` on an idle session returns code 0; a program that does not exist gives `StartFailed`.

## Decisions

- 2026-12-19 [must] Nothing outside the package `core/pi` reads Pi's flags or record shapes. Other packages see only the engine-neutral interface, so Pi can be replaced by another engine.
- 2026-12-19 [must] Events keep Pi's records as raw JSON. The core reads only the few fields it needs from each, so a field Pi adds or renames does not break reading.
- 2026-12-19 [must] Only names and file paths go on Pi's command line, never free text, because quoting differs between Linux, `cmd` and PowerShell and this command will later be run over SSH.
- 2026-12-19 [active] Event numbers belong to one running process and start again at 1 after a restart. Numbering that lasts across restarts is the event log's job, in a later flow.
- 2026-12-19 [active] Requests that Pi extensions send for a dialog are passed on as ordinary events and not answered in version 1. No extensions are loaded by the tool.
- 2027-01-01 [must] A supplied prompt is always passed with `--append-system-prompt`; no public session spec can remove the engine's own prompt.
- 2027-01-01 [must] Process attachment is advisory. Session start continues on attach failure, while forced stop always uses the host lifecycle's whole-tree operation after grace.
