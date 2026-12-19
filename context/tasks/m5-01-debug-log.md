# Task: m5-01-debug-log

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2-flash
**Flow file:** [debug-log](../flows/debug-log.md)
**Depends on:** nothing

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

The package `aic-debug` works: when the tool runs in debug mode it writes a record of what it did into a folder per run, laid out so that a human or an AI can search it instead of reading it all. The card runtime and the server call it; this task builds only the writer.

## Background

aic is a local web app in which each card is one coding-agent session. Its core is a Rust workspace under `core/`. The human asked for a debug mode whose log is structured and easy to search. The flow file says exactly which files a run has, what one line looks like, and what each function does. Follow it to the letter: other code and an AI reading the log both rely on the exact keys and their order.

## Files

Create or change only these:

- `core/debug/src/lib.rs`: the stub is there, with every public name and signature. Replace each `todo!` with the real thing and fill in `Inner`.

Do not touch:

- `core/debug/tests/debug.rs`: the tests. If one looks wrong, stop and say so.
- `core/debug/src/how-to-read.md`: the text written to each run's `README.md`. Include it with `include_str!("how-to-read.md")`.
- `core/debug/Cargo.toml`, the root `Cargo.toml`, and everything outside `core/debug`.

## Interface

Keep every public item in the stub exactly as it is: `Level`, `Entry` and its four functions, `Direction`, `DebugLog` with `off`, `start`, `enabled`, `run_dir`, `hide`, `log`, `engine`, and `utc_text`. `DebugLog` must stay `Clone + Default + Send + Sync`, and `Default` must be the same as `off()`.

## Rules

- Use only the standard library, `serde` and `serde_json`. No date library: `utc_text` works the date out from the number of days since 1970, and leap years must be right (the tests check 29 February 2000 and 2024).
- One line is written with one `write_all` of the whole line including its `\n`, then flushed. Open files for appending.
- Give out `seq` and write the line under the same lock, so `all.jsonl` is in `seq` order and no two lines share a number. One counter serves every file of the run.
- Lines are compact JSON with no spaces between keys and values, and the keys in the order the flow file gives. `serde_json` sorts the keys of a map, so serialize a struct whose fields are in that order; do not build a `Value` for the outer object.
- `data` that is not a JSON object is written as `{}`. `area` is the part of `event` before the first dot.
- An engine record that parses as JSON is embedded as JSON; anything else is embedded as a string.
- `hide` replaces the secret in the finished line of text, just before it is written or printed. Several secrets may be hidden. An empty one is ignored.
- Nothing here may panic or return an error after `start`: ignore a failed write, and recover a poisoned lock with `unwrap_or_else(|e| e.into_inner())`.
- The run folder is `run-YYYYMMDD-HHMMSS` in UTC. Make it with `create_dir` so that a folder that already exists is noticed, then try `-2`, `-3` and so on.
- The console line, for level `info` and above when `echo` is on, goes to stderr as `HH:MM:SS level event project/card msg` (leave the `project/card` part out when there is none; `project` alone when there is no card).
- Format only your own file: `rustfmt --edition 2021 core/debug/src/lib.rs`. Never `cargo fmt`.

## Out of scope

- Deciding what gets logged. That is the runtime's and the server's.
- Rotating, trimming or deleting old runs.

## Check

Run from the repo root:

```
cargo test -p aic-debug
```

Done means this passes, with output like: `test result: ok. 9 passed; 0 failed`.

## Your plan

- [x] Implement the private `Inner` state and public stubs in `core/debug/src/lib.rs` using only `std`, `serde`, and `serde_json`.
- [x] Implement UTC run-folder naming and `utc_text` using a leap-year-safe civil-date conversion from milliseconds since 1970.
- [x] Implement `DebugLog::start`: create the base and unique run folder, README, empty append-only main/error files, engine directory, and `latest.txt`; keep `DebugLog` cheap to clone and retain the active state under `Arc`.
- [x] Implement `log`, `engine`, and `hide` under a poison-recoverable mutex, with one shared sequence counter and one-line append plus flush behavior; sanitize engine IDs and serialize fixed-key structs.
- [x] Implement stderr echo formatting for `info` and above and verify each entry and engine line is hidden immediately before it is written or printed.
- [x] Format only `core/debug/src/lib.rs` with the requested `rustfmt` command and run `cargo test -p aic-debug` from the repository root.

## Questions

- None.

## Anything that looks wrong or contradictory

- None found: the brief, flow, and tests agree on the public interface, files, key order, sequence scope, hiding behavior, engine file layout, UTC formatting, and isolated implementation scope.

## Review of plan

Approved (lead agent, 2026-12-19). The steps match the flow file. Two notes: the order must be hide first, then write and print, for every line including engine lines; and `all.jsonl` and `errors.jsonl` get the very same text for an entry, so build the line once.

## Result

```text
   Compiling aic-debug v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\debug)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.27s
     Running unittests src\lib.rs (target\debug\deps\aic_debug-6876e8b22a3a411e.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\debug.rs (target\debug\deps\debug-29daf4717c873152.exe)

running 9 tests
test a_log_that_is_off_does_nothing ... ok
test time_is_written_as_utc_text ... ok
test a_run_has_its_own_folder_and_says_how_to_read_it ... ok
test warnings_and_errors_are_also_in_a_file_of_their_own ... ok
test an_entry_is_one_line_with_fixed_keys_in_a_fixed_order ... ok
test a_hidden_secret_is_written_nowhere ... ok
test engine_traffic_goes_to_the_cards_own_file ... ok
test two_runs_started_together_do_not_share_a_folder ... ok
test many_threads_write_whole_lines_with_their_own_numbers ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.82s

   Doc-tests aic_debug

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Handover

Implemented `core/debug/src/lib.rs`: run setup and folder collision handling, fixed-order entry and engine JSON lines, shared sequencing, append/flush writes, secret hiding, UTC conversion, engine ID sanitization, and stderr echo.

No code or documentation remains to implement for this task. Tests pass: 9 integration tests, 0 failures. The only notable initial warning was an unnecessary `mut` on the UTC civil-date variable; it was removed before the final test run.

<Sub-agent: what is done, what is left, what surprised you.>