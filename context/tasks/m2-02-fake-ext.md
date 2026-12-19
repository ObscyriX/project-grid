# Task: m2-02-fake-ext

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2-flash
**Flow file:** [fake-pi](../flows/fake-pi.md)
**Depends on:** nothing

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Extend the existing fake Pi with three things the next layers need: an `echo` scenario, picking the scenario from `--model scenario:<name>`, and queueing a prompt sent during a run. The flow file's steps 1, 3 and 4 describe each.

## Background

The project is a web app that runs AI agent sessions as cards. Its core is a Rust workspace with one package per part, so that any part can be replaced later. A package uses only what another package exports, and knowledge of one outside tool stays in one package.

## Files

Create or change only these. They exist already, holding the public interface with `todo!()` bodies:

- `core/pi/src/bin/fake-pi.rs`: the working program from the earlier task. Extend it; keep everything that works.

Do not touch:

- Any other file under `core/pi/src`: another task is editing some of them now. If the build fails with errors in those files, wait a minute and build again.
- Any `Cargo.toml`. Other tasks run at the same time. If you need a dependency that is not there, name it in your plan.
- Any file under a `tests` folder. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Any other package.

## Interface

The stub files hold it. Keep every public name and signature as it is, because the tests are compiled against them. Private items are yours to choose.

## Rules

- All 16 earlier tests in `core/pi/tests/fake_pi.rs` must still pass, along with the 4 new ones at the end of that file.
- `echo` sends the prompt text as exactly one text delta, and its final assistant message has that text in `content[0].text`.
- A queued prompt starts its run right after the current run's `agent_end`. `agent_settled` is written once, after the last run.
- `abort` drops the queue.
- It must build and pass on Windows and Linux.
- Do not run `cargo fmt` or any tool that rewrites files outside this brief. Format only your own files, for example `rustfmt --edition 2021 <file>`.
- Build and test only your own package (the check command below). Another package failing to build is not yours to fix.

## Out of scope

- The separate `follow_up` and `steer` commands.

## Check

Run from the repo root:

```
cargo test -p aic-pi --test fake_pi
```

Done means every test in that output passes.

## Your plan

- [x] Update `main` to select the scenario from `FAKE_PI_SCENARIO`, then `--model scenario:<name>`, or `basic` by default, and add `echo` to scenario validation and dispatch.
- [x] Update `handle_command` to accept a queued prompt only while streaming when `streamingBehavior` is present, return a `queued` disposition, retain prompt text and ID context, refuse an unqualified prompt during a run, and drop queued prompts on `abort`.
- [x] Extend `pause_slow`, `emit_record`, `play_basic`, `play_tool`, and `main` state with a queue so commands are processed during a run and queued prompts are played as new runs immediately after the current run's `agent_end`.
- [x] Add `play_echo` to run the existing event sequence shape once, emit the prompt as exactly one `text_delta`, and set `content[0].text` to the prompt in the final assistant `message_end`.
- [x] Change normal-run settlement and `abort_run` coordination so `agent_settled` is written once after the last run, with `aborted: false`, or once for an abort with `aborted: true`; ensure abort clears the queue.
- [x] Use the existing 16 fake-Pi tests and the 4 tests at the end of `core/pi/tests/fake_pi.rs` as the implementation check, without changing test files.

## Questions

- nothing

## Looks wrong

- nothing

## Review of plan

Approved, 2026-12-19. Notes:

- A `prompt` that carries `streamingBehavior` while idle starts a run as usual and answers `started`.
- An unknown scenario name from `--model scenario:<name>` exits with code 2, like an unknown name in the variable. A `--model` value that does not start with `scenario:` is ignored.
- The queued run's records come straight after the previous run's `agent_end`, with no `agent_settled` between.

## Result

```text
   Compiling aic-pi v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\pi)
    Finished `test` profile [unoptimized + debug] target(s) in 1.64s
     Running tests\fake_pi.rs (target\debug\deps\fake_pi-5945b5bb0622e77f.exe)

running 20 tests
test abort_while_idle_succceeds ... ok
test accepts_the_flags_real_pi_takes ... ok
test a_prompt_queued_during_a_run_plays_after_it_and_settles_once ... ok
test bad_input_gets_an_error_response_and_reading_continues ... ok
test closing_stdin_exits_with_zero ... ok
test basic_answers_the_prompt_then_plays_the_documented_sequence ... ok
test crash_exits_with_three_part_way_through ... ok
test big_sends_one_very_long_delta ... ok
test a_second_prompt_during_a_run_is_refused ... ok
test abort_drops_queued_prompts ... ok
test echo_replies_with_the_prompt_text ... ok
test state_and_model_commands_are_answered ... ok
test garbage_mixes_three_odd_lines_into_the_basic_run ... ok
test scenario_defaults_to_basic ... ok
test unknown_scenario_exits_with_two ... ok
test missing_or_wrong_mode_exits_with_two ... ok
test tool_scenario_runs_a_tool_between_two_turns ... ok
test scenario_can_come_from_the_model_flag_and_the_variable_wins ... ok
test silent_answers_nothing_and_outlives_its_stdin ... ok

test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.10s
```

## Handover

Done: added `echo`, `--model scenario:<name>` selection, queued prompt runs, single final settlement, and abort queue clearing in `core/pi/src/bin/fake-pi.rs`.

Left: nothing.

Surprised: the existing and four new tests all pass in the package with no test or manifest changes. No files outside the two brief-listed files were changed.

## Follow-up 1 (lead agent, 2026-12-19)

A device check runs the engine's command with `--version`. The flow file (step 1) and the new test `version_is_printed_without_starting_a_session` at the end of `core/pi/tests/fake_pi.rs` say what the fake must do: `fake-pi --version` prints one line starting with `fake-pi ` followed by the package version (`env!("CARGO_PKG_VERSION")`) and exits 0, without needing `--mode`.

Change only `core/pi/src/bin/fake-pi.rs`. Check: `cargo test -p aic-pi --test fake_pi` (21 tests).

### Result of follow-up 1

```text
    Blocking waiting for file lock on build directory
   Compiling aic-pi v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\pi)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 29.79s
     Running tests\fake_pi.rs (target\debug\deps\fake_pi-5945b5bb0622e77f.exe)

running 21 tests
test abort_while_idle_succceeds ... ok
test accepts_the_flags_real_pi_takes ... ok
test bad_input_gets_an_error_response_and_reading_continues ... ok
test a_prompt_queued_during_a_run_plays_after_it_and_settles_once ... ok
test closing_stdin_exits_with_zero ... ok
test basic_answers_the_prompt_then_plays_the_documented_sequence ... ok
test echo_replies_with_the_prompt_text ... ok
test a_second_prompt_during_a_run_is_refused ... ok
test crash_exits_with_three_part_way_through ... ok
test abort_drops_queued_prompts ... ok
test abort_ends_a_slow_run ... ok
test garbage_mixes_three_odd_lines_into_the_basic_run ... ok
test big_sends_one_very_long_delta ... ok
test state_and_model_commands_are_answered ... ok
test version_is_printed_without_starting_a_session ... ok
test scenario_defaults_to_basic ... ok
test tool_scenario_runs_a_tool_between_two_turns ... ok
test unknown_scenario_exits_with_two ... ok
test missing_or_wrong_mode_exits_with_two ... ok
test scenario_can_come_from_the_model_flag_and_the_variable_wins ... ok
test silent_answers_nothing_and_outlives_its_stdin ... ok

test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.44s
```

## Follow-up 2 (lead agent, 2026-12-19)

The human ran the tool against real Pi and met three things the fake cannot play: a model call that the gateway refuses, Pi retrying after a temporary failure, and a model that sends nothing for a long time. The flow file's step 4 has three new scenarios, `error`, `retry` and `wait`; read them. `core/pi/tests/fake_pi.rs` has three new tests at its end.

- `error`: `agent_start`, `turn_start`, the user's `message_start` and `message_end` as in `basic`, then an assistant `message_start` and a `message_end` whose message is `{"role": "assistant", "content": [], "stopReason": "error", "errorMessage": "404 Not Found: the model is not available to this API key"}`, then `turn_end`, `agent_end`, `agent_settled` with `aborted: false`. No `message_update`. The process keeps running and answers later commands; a second prompt fails the same way.
- `retry`: after the user's message, `{"type": "auto_retry_start", "attempt": 1, "maxAttempts": 3, "delayMs": 1000, "errorMessage": "429 Too Many Requests: slow down"}`, a real pause of one second, `{"type": "auto_retry_end", "success": true, "attempt": 1}`, then the assistant reply as in `basic` with the text `Recovered after a retry.`
- `wait`: after the user's message nothing is written for eight seconds, then the reply as in `basic`. An `abort` during the silence must end the run at once (`agent_end`, `agent_settled` with `aborted: true`), not after the eight seconds: wait in small steps and check for the abort, as `slow` does between its deltas.

All three names are also accepted through `--model scenario:<name>`.

Change only `core/pi/src/bin/fake-pi.rs`. Check: `cargo test -p aic-pi --test fake_pi` (24 tests).

### Result of follow-up 2

```text
   Compiling aic-pi v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\pi)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.89s
     Running tests\fake_pi.rs (target\debug\deps\fake_pi-5945b5bb0622e77f.exe)

running 24 tests
test abort_while_idle_succceeds ... ok
test accepts_the_flags_real_pi_takes ... ok
test a_prompt_queued_during_a_run_plays_after_it_and_settles_once ... ok
test bad_input_gets_an_error_response_and_reading_continues ... ok
test a_second_prompt_during_a_run_is_refused ... ok
test closing_stdin_exits_with_zero ... ok
test abort_drops_queued_prompts ... ok
test basic_answers_the_prompt_then_plays_the_documented_sequence ... ok
test crash_exits_with_three_part_way_through ... ok
test big_sends_one_very_long_delta ... ok
test abort_ends_a_slow_run ... ok
test echo_replies_with_the_prompt_text ... ok
test error_fails_the_model_call_and_stays_up ... ok
test garbage_mixes_three_odd_lines_into_the_basic_run ... ok
test scenario_defaults_to_basic ... ok
test state_and_model_commands_are_answered ... ok
test unknown_scenario_exits_with_two ... ok
test version_is_printed_without_starting_a_session ... ok
test tool_scenario_runs_a_tool_between_two_turns ... ok
test missing_or_wrong_mode_exits_with_two ... ok
test retry_waits_then_recovers ... ok
test scenario_can_come_from_the_model_flag_and_the_variable_wins ... ok
test silent_answers_nothing_and_outlives_its_stdin ... ok
test wait_says_nothing_at_first_and_can_be_aborted ... ok

test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.00s
```