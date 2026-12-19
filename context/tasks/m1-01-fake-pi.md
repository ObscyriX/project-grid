# Task: m1-01-fake-pi

**Status:** done
**Model:** mai-code-2-flash
**Flow file:** [fake-pi](../flows/fake-pi.md)
**Depends on:** nothing. The crate skeleton and the test file are put in place by the lead agent before you start.

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

A small program, `fake-pi`, that behaves like the Pi coding agent in RPC mode but plays fixed scripts instead of calling a model. The project's tests and its UI run against it, because the machine this is built on has no Pi.

## Background

The project is a web app that runs AI agent sessions as cards. Each card is one Pi process, driven over Pi's RPC mode: JSON commands in on stdin, JSON records out on stdout, one per line.

- Every record is one JSON object on one line, ended by LF.
- A command may carry an `id`. Its `response` record repeats that `id`.
- All other records are session events and carry no `id`.
- The docs are [RPC mode](https://docs.pi.dev/latest/rpc), [commands](https://docs.pi.dev/latest/rpc-commands) and [events](https://docs.pi.dev/latest/json). You do not need to read them; the shapes you need are below.

## Files

Create or change only these:

- `core/pi/src/bin/fake-pi.rs`: the whole program. It exists as a placeholder that exits with code 2; replace its contents.

Do not touch:

- `core/pi/Cargo.toml`, `Cargo.toml`: another task runs at the same time. If you need a dependency that is not there, name it in your plan. Available now: `serde`, `serde_json`, `thiserror`, `tokio`.
- Any other file under `core/pi/src/`: belongs to the pi-session task. If a build fails with errors in those files, that task is in the middle of an edit; wait a minute and build again.
- `core/pi/tests/`: the tests are the lead agent's.

## Interface

Started as `fake-pi --mode rpc [any other flags]`. The scenario comes from the environment variable `FAKE_PI_SCENARIO`: `basic` (default), `tool`, `slow`, `garbage`, `big`, `crash` or `silent`. The flow file says what each one does and which errors and exit codes apply.

Responses:

```json
{"id":"c1","type":"response","command":"prompt","success":true,"data":{"disposition":"started"}}
{"id":"c2","type":"response","command":"abort","success":true}
{"id":"c3","type":"response","command":"get_state","success":true,"data":{"isStreaming":false,"sessionId":"fake","messageCount":0,"model":{"provider":"fake","id":"fake-small"}}}
{"id":"c4","type":"response","command":"get_available_models","success":true,"data":{"models":[{"provider":"fake","id":"fake-small"},{"provider":"fake","id":"fake-large"}]}}
{"id":"c5","type":"response","command":"set_model","success":true,"data":{"provider":"fake","id":"fake-large"}}
{"id":"c6","type":"response","command":"prompt","success":false,"error":"Agent is already streaming"}
{"type":"response","command":"parse","success":false,"error":"Failed to parse command: ..."}
```

`basic`, for the prompt `Hi` (`U` stands for the usage object below; `A` for the finished assistant message):

```json
{"type":"agent_start"}
{"type":"turn_start"}
{"type":"message_start","message":{"role":"user","content":"Hi","timestamp":1733234401000}}
{"type":"message_end","message":{"role":"user","content":"Hi","timestamp":1733234401000}}
{"type":"message_start","message":{"role":"assistant","content":[],"stopReason":"pending"}}
{"type":"message_update","usage":U,"assistantMessageEvent":{"type":"text_start","contentIndex":0}}
{"type":"message_update","usage":U,"assistantMessageEvent":{"type":"text_delta","contentIndex":0,"delta":"Hello "}}
{"type":"message_update","usage":U,"assistantMessageEvent":{"type":"text_delta","contentIndex":0,"delta":"from fake Pi"}}
{"type":"message_update","usage":U,"assistantMessageEvent":{"type":"text_end","contentIndex":0,"content":"Hello from fake Pi"}}
{"type":"message_end","message":A}
{"type":"turn_end","message":A,"toolResults":[]}
{"type":"agent_end","messages":[A],"willRetry":false}
{"type":"agent_settled","aborted":false}
```

```json
U = {"input":100,"output":5,"cacheRead":0,"cacheWrite":0,"totalTokens":105,"cost":{"input":0,"output":0,"cacheRead":0,"cacheWrite":0,"total":0}}
A = {"role":"assistant","content":[{"type":"text","text":"Hello from fake Pi"}],"stopReason":"stop"}
```

`tool` replaces the text part of the first turn with a tool call, then adds a second turn that replies `Done.`:

```json
{"type":"message_update","usage":U,"assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"call_1","toolName":"bash"}}
{"type":"message_update","usage":U,"assistantMessageEvent":{"type":"toolcall_delta","contentIndex":0,"delta":"{\"command\":\"echo hi\"}"}}
{"type":"message_update","usage":U,"assistantMessageEvent":{"type":"toolcall_end","contentIndex":0,"toolCall":{"type":"toolCall","id":"call_1","name":"bash","arguments":{"command":"echo hi"}}}}
{"type":"message_end","message":{"role":"assistant","content":[{"type":"toolCall","id":"call_1","name":"bash","arguments":{"command":"echo hi"}}],"stopReason":"toolUse"}}
{"type":"tool_execution_start","toolCallId":"call_1","toolName":"bash","args":{"command":"echo hi"}}
{"type":"tool_execution_update","toolCallId":"call_1","toolName":"bash","args":{"command":"echo hi"},"partialResult":{"content":[{"type":"text","text":"hi\n"}],"details":{}}}
{"type":"tool_execution_end","toolCallId":"call_1","toolName":"bash","result":{"content":[{"type":"text","text":"hi\n"}],"details":{}},"isError":false,"durationMs":12}
```

The shapes of the assistant message and the tool call (`A`, `stopReason`, `toolCall`) are assumed, since that part of Pi's docs was not read. Keep them in one place in the code so they are easy to correct.

## Rules

- Write every record as one line and flush stdout after each, so a reader sees it at once.
- Write nothing to stdout except records. Diagnostics go to stderr.
- Keep reading stdin while a scenario is playing, so `abort` works during a run.
- The pause between records is 10 ms, except in `slow`.
- In `garbage`, the U+2028 character is written as the raw character, not as a `\u2028` escape, and the three extra lines come after `agent_start` and before `agent_end`.
- It must build and run on Windows and Linux.

## Out of scope

- `follow_up`, `steer`, sessions saved to disk, and any real model call.
- Checking the values of the flags it is given.

## Check

Run from the repo root:

```
cargo test -p aic-pi --test fake_pi
```

Done means this passes, with output ending in `test result: ok`.

## Your plan

- [x] Implement `main` argument and scenario validation, scenario selection, and a shared `AppState`/`RunState` so only `basic`, `tool`, `slow`, `garbage`, `big`, `crash`, and `silent` are accepted and `--mode rpc` is required.
- [x] Implement `write_record` and `write_raw_line` helpers with a `BufWriter`/lock, plus central assistant-message, usage, and tool-call shapes for the basic and tool scenario record builders.
- [x] Implement `read_commands` as a stdin line reader that removes a trailing CR, parses each line with `serde_json`, sends commands or parse errors through a channel, and continues until stdin closes; keep it separate from scenario playback so queued abort and other commands are visible.
- [x] Implement `handle_command` to copy `id`, answer `get_state`, `get_available_models`, `set_model`, `prompt`, `abort`, parse failures, unknown types, and prompt-during-run/refused states with the documented error responses.
- [x] Implement `play` and scenario-specific helpers for basic, tool, slow, garbage, big, crash, and silent, using a 10 ms inter-record pause (100 ms for slow) and one-line flushed output.
- [x] Keep `play` continuously polling the command channel and updating shared streaming state while a scenario is active, so a queued `abort` calls `abort_run`, writes `agent_end` and `agent_settled` with `aborted: true`, and then writes the abort response before returning.
- [x] Implement `abort_run`, stdin-close behavior, the 60-second silent timeout, crash stderr/exit code 3 behavior, and unknown-scenario/missing-or-wrong-mode stderr/exit code 2 behavior.
- [x] Run `cargo test -p aic-pi --test fake_pi` from the repository root and record the real result in this brief's Result section.

Questions
- nothing

Looks wrong
- nothing

## Review of plan

Approved, 2026-12-19. The steps cover every step of the flow file. Notes to keep in mind while coding:

- The `prompt` response is written before the first event of the run (`agent_start`).
- While a run is playing, answer every command, not only `abort`: `get_state` reports `isStreaming: true`, and a second `prompt` is refused.
- Waiting for the pause with a timed receive on the command channel gives you both the pause and the polling in one place.
- If stdin closes during a run, exiting at once with code 0 is fine.
- In `silent`, the reader ending at end of input must not end the process; only the 60-second timer does.
- In `crash`, keep reading stdin after the prompt but answer nothing, so a waiting caller sees the process end, not an answer.
- End every record with LF only, except the one CR LF record in `garbage`.

## Result

```
   Compiling aic-pi v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\pi)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.37s
     Running tests\fake_pi.rs (target\debug\deps\fake_pi-e3a98f559c0838b8.exe)

running 16 tests
test abort_while_idle_succeeds ... ok
test bad_input_gets_an_error_response_and_reading_continues ... ok
test accepts_the_flags_real_pi_takes ... ok
test closing_stdin_exits_with_zero ... ok
test basic_answers_the_prompt_then_plays_the_documented_sequence ... ok
test crash_exits_with_three_part_way_through ... ok
test big_sends_one_very_long_delta ... ok
test state_and_model_commands_are_answered ... ok
test a_second_prompt_during_a_run_is_refused ... ok
test garbage_mixes_three_odd_lines_into_the_basic_run ... ok
test unknown_scenario_exits_with_two ... ok
test abort_ends_a_slow_run ... ok
test missing_or_wrong_mode_exits_with_two ... ok
test scenario_defaults_to_basic ... ok
test tool_scenario_runs_a_tool_between_two_turns ... ok
test silent_answers_nothing_and_outlives_its_stdin ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.23s
```

## Handover

- [x] Implemented `fake-pi` argument validation, JSON command parsing/responses, stdin polling during runs, all seven scenarios, abort behavior, and required exit codes in `core/pi/src/bin/fake-pi.rs`.
- [x] Verified the implementation with the specified fake Pi integration test command: all 16 tests pass.
- [ ] No code is left unfinished.
- [x] No implementation surprises; the channel-based stdin reader and timed receives handled run polling and aborts as planned.
