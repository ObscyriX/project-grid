# Task: m2-01-pi-engine

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [pi-engine](../flows/pi-engine.md)
**Depends on:** Its engine tests pass only once m2-02-fake-ext is done; the translate and launch tests need nothing.

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Make Pi usable through the engine-neutral agent interface in `core/agent`: translate Pi's raw session events into the tool's own events, and implement the `Engine` and `Agent` traits on top of the existing `PiSession`.

## Background

The project is a web app that runs AI agent sessions as cards. Its core is a Rust workspace with one package per part, so that any part can be replaced later. A package uses only what another package exports, and knowledge of one outside tool stays in one package.

## Files

Create or change only these. They exist already, holding the public interface with `todo!()` bodies:

- `core/pi/src/translate.rs`: `Translator`.
- `core/pi/src/engine.rs`: `PiEngine` and a private agent type implementing `Agent`.
- `core/pi/src/launch.rs`: only the new `replace_system_prompt` field, which swaps `--append-system-prompt` for `--system-prompt`.

Do not touch:

- `core/pi/src/session.rs`, `framing.rs`, `error.rs`, `lib.rs`: finished and in use.
- `core/pi/src/bin/fake-pi.rs`: belongs to another task running now.
- `core/agent/src/lib.rs`: the interface. If it lacks something you need, say so in your plan.
- Any `Cargo.toml`. Other tasks run at the same time. If you need a dependency that is not there, name it in your plan.
- Any file under a `tests` folder. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Any other package.

## Interface

The stub files hold it. Keep every public name and signature as it is, because the tests are compiled against them. Private items are yours to choose.

## Rules

- `Translator::translate` must never panic, whatever the record holds. Read fields with `get` and give nothing when one is missing.
- Events reach the caller in the order the session produced them, and the stream closes after `Exited`.
- Use `#[async_trait]` from the `async-trait` crate for the trait impls.
- It must build and pass on Windows and Linux.
- Do not run `cargo fmt` or any tool that rewrites files outside this brief. Format only your own files, for example `rustfmt --edition 2021 <file>`.
- Build and test only your own package (the check command below). Another package failing to build is not yours to fix.

## Out of scope

- Starting Pi over SSH. Reading or writing any file.

## Check

Run from the repo root:

```
cargo test -p aic-pi --test translate --test launch --test pi_engine
```

Done means every test in that output passes.

## Your plan

- [x] Implement `Translator::new` and `Translator::translate`, with private helpers for safe content extraction, remembered usage, and each `AgentEvent` mapping without panics.
- [x] Implement `PiEngine::start` by converting `AgentSpec` to `SessionSpec`, building and starting `PiSession`, and forwarding translated session events in order until `Exited` closes the stream.
- [x] Add a private `PiAgent` implementing `Agent`, including error conversion and the `send`, `abort`, `models`, `set_model`, and `stop` methods over `PiSession`.
- [x] Update `build_command` in `launch.rs` so `replace_system_prompt` selects `--system-prompt`; otherwise retain `--append-system-prompt`.
- [x] Format only the three allowed source files, run `cargo test -p aic-pi --test translate --test launch --test pi_engine`, and record the real output in this brief.

### Questions

- nothing

### Looks wrong

- nothing

## Review of plan

Approved, 2026-12-19. One addition, made to the interface after you read it:

- `AgentSpec` now has `wrapper: Option<Arc<dyn CommandWrapper>>` (see `core/agent/src/lib.rs`). In `PiEngine::start`, after `build_command`, when a wrapper is set call `wrap(program, args, cwd as text, env)` and start the program and arguments it returns, with the current folder as working folder and no extra environment variables. A wrapper error becomes `AgentError::Invalid`. A new test at the end of `core/pi/tests/pi_engine.rs` checks this.
- Send events to the caller in order from one task; do not start a task per event.
- `stop` on the agent must still let the `Exited` event reach the stream before it closes.

## Result

```text
    Blocking waiting for file lock on build directory
   Compiling aic-pi v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\pi)
warning: field `id` is never read
  --> core\pi\src\bin\fake-pi.rs:29:5
   |
28 | struct QueuedPrompt {
   |         ----------- field in this struct
29 |     id: Option<String>,
   |     ^^
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `aic-pi` (bin "fake-pi") generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 25.99s
     Running tests\launch.rs (target\debug\deps\launch-b0a1134fd174da84.exe)

running 6 tests
test empty_pi_command_is_invalid ... ok
test bad_session_ids_are_invalid ... ok
test good_session_ids_are_accepted ... ok
test full_spec_adds_each_option_in_order ... ok
test minimal_spec_gives_only_the_required_arguments ... ok
test replace_mode_uses_system_prompt_instead_of_append ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\pi_engine.rs (target\debug\deps\pi_engine-06ab03c360c06432.exe)

running 9 tests
test engine_is_called_pi ... ok
test bad_specs_and_missing_programs_are_reported ... ok
test crash_ends_with_exited_and_later_calls_fail ... ok
test basic_run_in_the_tools_own_events ... ok
test a_wrapper_decides_what_is_started ... ok
test models_can_be_listed_and_set ... ok
test a_message_sent_during_a_run_is_handled_after_it ... ok
test tool_run_reports_the_tool_then_the_reply ... ok
test abort_settles_the_run_as_aborted ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.06s

     Running tests\translate.rs (target\debug\deps\translate-1ac37ef29ede6e8a.exe)

running 9 tests
test user_message_as_string_or_blocks ... ok
test assistant_message_end_gives_the_text_then_the_latest_usage_once ... ok
test assistant_message_with_no_text_gives_only_usage ... ok
test bad_records_and_exit ... ok
test records_the_tool_does_not_use_or_cannot_read_give_nothing ... ok
test retries_compaction_and_extension_errors_become_notices ... ok
test text_and_thinking_deltas ... ok
test tool_lifecycle ... ok
test run_start_and_settle ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Handover

Done: implemented Pi event translation, engine/agent commands, command-wrapper support, ordered event forwarding, and system-prompt replacement.
Left: nothing.
Surprised by: the build briefly waited for another agent's Cargo lock; otherwise the implementation matched the approved flow and tests.
Outside listed files: only the task brief was updated as required; no flow, test, dependency, or unrelated source file was changed.

## Follow-up 1 (lead agent, 2026-12-19)

The human asked for a debug mode. In it, the card runtime wants to see exactly what passes between the tool and Pi. `core/agent/src/lib.rs` has a new trait `AgentTap`, an enum `TapKind`, and a new field `tap` on `AgentSpec`. The flow file has a new step 4, "Show a tap what passes"; read it. `core/pi/tests/pi_engine.rs` has one new test at its end. `PiEngine::start` currently ignores the field (`tap: _tap`).

- `Launch`: once, just before `PiSession::start`. JSON `{"program", "args", "cwd", "env_names"}` describing the command really started, which is the wrapped one when there is a wrapper. `env_names` are the names of the variables of the command as built, before any wrapper, in their order. Never a value.
- `ToEngine`: in `send`, `abort`, `models` and `set_model`, just before the command is given to the session: the command as JSON text (`serde_json::to_string`), as you built it. The session adds an `id`; that is not shown.
- `FromEngine`: for `EventKind::Pi(record)`, the record as JSON text; for `EventKind::BadRecord(text)`, the text as it is.
- `Exit`: for `EventKind::Exited`, JSON `{"code": <number or null>, "stderr": <the stderr tail>}`.
- Show the tap a record before you translate it and send its events on.
- Today the forwarding task returns as soon as the receiver of events is gone. With a tap, keep reading the session's events until `Exited` even then, so the tap still sees the rest and the exit.
- Without a tap nothing may change, and no text is built.

Change only `core/pi/src/engine.rs`. Check: `cargo test -p aic-pi` (65 tests in six files).

### Result of follow-up 1

```text
   Compiling serde_core v1.0.230
   Compiling serde_json v1.0.157
   Compiling memchr v2.8.4
   Compiling windows-sys v0.61.2
   Compiling syn v3.0.10
   Compiling mio v1.2.6
   Compiling serde_derive v1.0.230
   Compiling thiserror-impl v2.0.21
   Compiling tokio-macros v2.7.2
   Compiling async-trait v0.1.92
   Compiling tokio v1.54.2
   Compiling thiserror v2.0.21
   Compiling serde v1.0.230
   Compiling aic-agent v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\agent)
   Compiling aic-pi v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\pi)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 27.33s
     Running unittests src\lib.rs (target\debug\deps\aic_pi-1737a084b1a0e6f4.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\bin\fake-pi.rs (target\debug\deps\fake_pi-428a71bc6987c6a5.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\fake_pi.rs (target\debug\deps\fake_pi-5945b5bb0622e77f.exe)

running 21 tests
test abort_while_idle_succeeds ... ok
test accepts_the_flags_real_pi_takes ... ok
test bad_input_gets_an_error_response_and_reading_continues ... ok
test a_prompt_queued_during_a_run_plays_after_it_and_settles_once ... ok
test closing_stdin_exits_with_zero ... ok
test crash_exits_with_three_part_way_through ... ok
test basic_answers_the_prompt_then_plays_the_documented_sequence ... ok
test a_second_prompt_during_a_run_is_refused ... ok
test big_sends_one_very_long_delta ... ok
test abort_drops_queued_prompts ... ok
test abort_ends_a_slow_run ... ok
test echo_replies_with_the_prompt_text ... ok
test garbage_mixes_three_odd_lines_into_the_basic_run ... ok
test state_and_model_commands_are_answered ... ok
test scenario_defaults_to_basic ... ok
test unknown_scenario_exits_with_two ... ok
test version_is_printed_without_starting_a_session ... ok
test missing_or_wrong_mode_exits_with_two ... ok
test tool_scenario_runs_a_tool_between_two_turns ... ok
test scenario_can_come_from_the_model_flag_and_the_variable_wins ... ok
test silent_answers_nothing_and_outlives_its_stdin ... ok

test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.36s

     Running tests\framing.rs (target\debug\deps\framing-e53498824ba6221a.exe)

running 8 tests
test carriage_return_before_the_newline_is_dropped ... ok
test bad_record_is_reported_and_reading_continues ... ok
test multibyte_character_split_across_chunks_survives ... ok
test one_byte_at_a_time_gives_the_same_records ... ok
test record_split_across_chunks_is_joined ... ok
test record_without_a_newline_is_held_back ... ok
test two_records_in_one_chunk ... ok
test unicode_line_separators_inside_a_string_do_not_split ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\launch.rs (target\debug\deps\launch-b0a1134fd174da84.exe)

running 6 tests
test bad_session_ids_are_invalid ... ok
test empty_pi_command_is_invalid ... ok
test full_spec_adds_each_option_in_order ... ok
test good_session_ids_are_accepted ... ok
test minimal_spec_gives_only_the_required_arguments ... ok
test replace_mode_uses_system_prompt_instead_of_append ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\pi_engine.rs (target\debug\deps\pi_engine-06ab03c360c06432.exe)

running 10 tests
test engine_is_called_pi ... ok
test bad_specs_and_missing_programs_are_reported ... ok
test a_wrapper_decides_what_is_started ... ok
test crash_ends_with_exited_and_later_calls_fail ... ok
test models_can_be_listed_and_set ... ok
test a_tap_sees_the_command_and_every_record_both_ways ... ok
test basic_run_in_the_tools_own_events ... ok
test a_message_sent_during_a_run_is_handled_after_it ... ok
test tool_run_reports_the_tool_then_the_reply ... ok
test abort_settles_the_run_as_aborted ... ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.85s

     Running tests\pi_session.rs (target\debug\deps\pi_session-369585024861ceec.exe)

running 11 tests
test a_program_that_does_not_exist_gives_start_failed ... ok
test crash_ends_waiting_commands_and_reports_the_exit ... ok
test garbage_gives_one_bad_record_and_loses_nothing ... ok
test responses_are_not_events ... ok
test stop_on_an_idle_session_returns_zero ... ok
test basic_run_gives_numbered_events_in_pi_order ... ok
test rejected_command_gives_command_rejected ... ok
test two_commands_waiting_at_once_each_get_their_own_response ... ok
test abort_ends_a_slow_run ... ok
test big_record_arrives_whole ... ok
SUCCESS: The process with PID 43180 (child process of PID 8888) has been terminated.
test unanswered_command_times_out_and_stop_kills_a_stuck_process ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.28s

     Running tests\translate.rs (target\debug\deps\translate-1ac37ef29ede6e8a.exe)

running 9 tests
test text_and_thinking_deltas ... ok
test user_message_as_string_or_blocks ... ok
test tool_lifecycle ... ok
test assistant_message_end_gives_the_text_then_the_latest_usage_once ... ok
test assistant_message_with_no_text_gives_only_usage ... ok
test bad_records_and_exit ... ok
test records_the_tool_does_not_use_or_cannot_read_give_nothing ... ok
test retries_compaction_and_extension_errors_become_notices ... ok
test run_start_and_settle ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

   Doc-tests aic_pi

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Follow-up 2 (lead agent, 2026-12-19)

The human ran the tool against real Pi for the first time and found a serious gap: when the gateway refuses a model (404, 405), Pi reports it only as `stopReason: "error"` and `errorMessage` on an assistant `message_end` with no text. `Translator::message_end` reads only the text, so nothing reached the page: the chat showed the human's message and then silence. `core/agent/src/lib.rs` has a new event, `AgentEvent::ModelError { text }`. The flow file's step 2 has two changed lines; read them. `core/pi/tests/translate.rs` has three new tests at its end and `core/pi/tests/pi_engine.rs` one.

1. In `message_end` for an assistant message: when `message.stopReason` is `"error"`, add `ModelError` with `message.errorMessage` word for word, or `The model call failed and gave no reason.` when it is missing or empty. Order of the events for one record: `AssistantMessage` (only when there is text), then `ModelError`, then `Usage` (when remembered). A `content` that is missing or `null` counts as no text; today such a record gives nothing at all.
2. No other `stopReason` (`stop`, `length`, `toolUse`, `aborted`) gives a `ModelError`, and a user message never does.
3. `auto_retry_start`: when the record has `delayMs`, `attempt` and `maxAttempts`, the notice is `Pi is retrying in <N>s (try <attempt> of <maxAttempts>): <errorMessage>`, with the delay rounded to whole seconds (at least 1). With some of them missing, say what you can; with none, keep `Pi is retrying: <errorMessage>` exactly.

The fake Pi's `error` scenario, which the new engine test uses, is being added by another agent right now. Until it is in, `a_failed_model_call_is_an_event_and_the_agent_carries_on` fails because the fake refuses the scenario name. If that is the only failure, wait two minutes and run again, up to five times.

Change only `core/pi/src/translate.rs`. Check: `cargo test -p aic-pi` (72 tests in six files).

### Result of follow-up 2

```text
    Blocking waiting for file lock on build directory
   Compiling aic-pi v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\pi)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.97s
     Running unittests src\lib.rs (target\debug\deps\aic_pi-1737a084b1a0e6f4.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\bin\fake-pi.rs (target\debug\deps\fake_pi-428a71bc6987c6a5.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\fake_pi.rs (target\debug\deps\fake_pi-5945b5bb0622e77f.exe)

running 24 tests
test abort_while_idle_succeeds ... ok
test accepts_the_flags_real_pi_takes ... ok
test bad_input_gets_an_error_response_and_reading_continues ... ok
test a_prompt_queued_during_a_run_plays_after_it_and_settles_once ... ok
test basic_answers_the_prompt_then_plays_the_documented_sequence ... ok
test closing_stdin_exits_with_zero ... ok
test crash_exits_with_three_part_way_through ... ok
test big_sends_one_very_long_delta ... ok
test echo_replies_with_the_prompt_text ... ok
test garbage_mixes_three_odd_lines_into_the_basic_run ... ok
test error_fails_the_model_call_and_stays_up ... ok
test state_and_model_commands_are_answered ... ok
test scenario_defaults_to_basic ... ok
test unknown_scenario_exits_with_two ... ok
test tool_scenario_runs_a_tool_between_two_turns ... ok
test version_is_printed_without_starting_a_session ... ok
test retry_waits_then_recovers ... ok
test missing_or_wrong_mode_exits_with_two ... ok
test a_second_prompt_during_a_run_is_refused ... ok
test silent_answers_nothing_and_outlives_its_stdin ... ok
test abort_drops_queued_prompts ... ok
test abort_ends_a_slow_run ... ok
test scenario_can_come_from_the_model_flag_and_the_variable_wins ... ok
test wait_says_nothing_at_first_and_can_be_aborted ... ok

test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.91s

     Running tests\framing.rs (target\debug\deps\framing-e53498824ba6221a.exe)

running 8 tests
test bad_record_is_reported_and_reading_continues ... ok
test carriage_return_before_the_newline_is_dropped ... ok
test multibyte_character_split_across_chunks_survives ... ok
test one_byte_at_a_time_gives_the_same_records ... ok
test record_split_across_chunks_is_joined ... ok
test record_without_a_newline_is_held_back ... ok
test two_records_in_one_chunk ... ok
test unicode_line_separators_inside_a_string_do_not_split ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\launch.rs (target\debug\deps\launch-b0a1134fd174da84.exe)

running 6 tests
test good_session_ids_are_accepted ... ok
test minimal_spec_gives_only_the_required_arguments ... ok
test bad_session_ids_are_invalid ... ok
test empty_pi_command_is_invalid ... ok
test full_spec_adds_each_option_in_order ... ok
test replace_mode_uses_system_prompt_instead_of_append ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\pi_engine.rs (target\debug\deps\pi_engine-06ab03c360c06432.exe)

running 11 tests
test engine_is_called_pi ... ok
test bad_specs_and_missing_programs_are_reported ... ok
test models_can_be_listed_and_set ... ok
test a_failed_model_call_is_an_event_and_the_agent_carries_on ... ok
test basic_run_in_the_tools_own_events ... ok
test a_tap_sees_the_command_and_every_record_both_ways ... ok
test a_message_sent_during_a_run_is_handled_after_it ... ok
test crash_ends_with_exited_and_later_calls_fail ... ok
test tool_run_reports_the_tool_then_the_reply ... ok
test a_wrapper_decides_what_is_started ... ok
test abort_settles_the_run_as_aborted ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.82s

     Running tests\pi_session.rs (target\debug\deps\pi_session-369585024861ceec.exe)

running 11 tests
test a_program_that_does_not_exist_gives_start_failed ... ok
test rejected_command_gives_command_rejected ... ok
test stop_on_an_idle_session_returns_zero ... ok
test responses_are_not_events ... ok
test two_commands_waiting_at_once_each_get_their_own_response ... ok
test crash_ends_waiting_commands_and_reports_the_exit ... ok
test big_record_arrives_whole ... ok
test abort_ends_a_slow_run ... ok
test garbage_gives_one_bad_record_and_loses_nothing ... ok
test basic_run_gives_numbered_events_in_pi_order ... ok
SUCCESS: The process with PID 43044 (child process of PID 19864) has been terminated.
test unanswered_command_times_out_and_stop_kills_a_stuck_process ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.52s

     Running tests\translate.rs (target\debug\deps\translate-1ac37ef29ede6e8a.exe)

running 12 tests
test a_failed_reply_still_reports_its_usage_once ... ok
test a_retry_notice_says_how_long_and_which_try ... ok
test assistant_message_with_no_text_gives_only_usage ... ok
test records_the_tool_does_not_use_or_cannot_read_give_nothing ... ok
test an_assistant_reply_that_failed_gives_a_model_error ... ok
test retries_compaction_and_extension_errors_become_notices ... ok
test bad_records_and_exit ... ok
test run_start_and_settle ... ok
test assistant_message_end_gives_the_text_then_the_latest_usage_once ... ok
test text_and_thinking_deltas ... ok
test tool_lifecycle ... ok
test user_message_as_string_or_blocks ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests aic_pi

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```