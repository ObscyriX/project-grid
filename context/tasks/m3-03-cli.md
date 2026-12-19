# Task: m3-03-cli

**Status:** done
**Model:** mai-code-2-flash
**Flow file:** [cli](../flows/cli.md)
**Depends on:** Its tests pass only once m3-01-runtime and m3-02-http are done. The server's routes are listed in `context/flows/server-api.md`.

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Implement the `aic` command: a small client of the server's HTTP API that lists projects and cards, gives a card a message, waits for its reply, reads its status and events, and stops a run.

## Background

The project is a web app that runs AI agent sessions as cards. Its core is a Rust workspace with one package per part, so that any part can be replaced later. A package uses only what another package exports, and knowledge of one outside tool stays in one package. The finished packages you build on, each with a flow file in `context/flows`: `core/agent` (the engine-neutral agent interface), `core/pi` (the Pi engine and the fake Pi used in tests), `core/store` (projects and cards on disk), `core/vcs` (git), `core/coord` (hand-off text), `core/host` (devices). Read their `src/lib.rs` for the public API.

## Files

Create or change only these. They exist already, holding the public interface with `todo!()` bodies:

- `core/cli/src/main.rs`. It holds a placeholder that exits with code 2; replace it.

Do not touch:

- Nothing else in this package.
- Any `Cargo.toml`. Other tasks run at the same time. If you need a dependency that is not there, name it in your plan.
- Any file under a `tests` folder. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Any other package.

## Interface

The stub files hold it. Keep every public name and signature as it is, because the tests are compiled against them. Private items are yours to choose.

## Rules

- Dependencies available: `serde_json` and `ureq` 2 (blocking HTTP, JSON, no TLS). The program is synchronous; no async runtime.
- Parse arguments by hand. `--json`, `--server`, `--token`, `--wait`, `--timeout` and `--since` may come before or after the command and its arguments.
- Send the token as `Authorization: Bearer <token>`.
- With `--json`, stdout holds exactly one JSON value and nothing else. Errors always go to stderr.
- A usage error prints a line starting with `usage:` to stderr.
- An HTTP error status from the server is exit 1 with the server's `error` text; a failed connection is exit 3.
- It must build and pass on Windows and Linux.
- Do not run `cargo fmt` or any tool that rewrites files outside this brief. Format only your own files, for example `rustfmt --edition 2021 <file>`.
- Other tasks edit other files of this workspace at the same time. A build error in a file that is not yours is not yours to fix: wait a minute and build again.

## Out of scope

- Starting the server. Anything the API does not offer.

## Check

Run from the repo root:

```
cargo test -p aic-cli
```

Done means every test in that output passes.

## Your plan

- [x] Implement global argument parsing for `--json`, `--server`, `--token`, `--wait`, `--timeout`, and `--since` anywhere among command arguments; validate commands and required arguments and emit usage text for exit 2.
- [x] Implement `find_server`: prefer the matching command-line option, then `AIC_SERVER`/`AIC_TOKEN`, then `server.json` under `AIC_HOME` or `.aic` under the user's home; fail with exit 3 when neither address nor token can be found.
- [x] Implement a synchronous ureq 2 HTTP helper for GET, POST, and returned JSON, including the Bearer header; map server `{"error":"..."}` responses to exit 1 and connection/transport failures to exit 3.
- [x] Implement `projects`: call `GET /api/projects`, print one text line per project (`id`, `name`, `group`, card count), or with `--json` emit the server project list unchanged.
- [x] Implement `cards <project>`: call `GET /api/projects/{p}` and combine its project cards with `status` entries for the `{"id","name","parent","model","state","action"}` JSON shape; print one text line per card in ordinary mode.
- [x] Implement `send <project> <card> <message>`: read the initial card status for `last_seq`, post `{"text":message}` to `/api/projects/{p}/cards/{c}/message`, and support `--wait` by polling events/status for the result and settling rules.
- [x] Implement `status <project> <card>`: call `GET /api/projects/{p}/cards/{c}/status` and `GET .../plan`, merge the plan items into the returned card status JSON, and print useful text otherwise.
- [x] Implement `read <project> <card>`: without `--since`, call status and emit the last reply as JSON or text; with `--since N`, call `GET .../events?since=N` and emit the event array or one text line per event.
- [x] Implement `stop <project> <card>`: call `POST /api/projects/{p}/cards/{c}/abort`, return the server CardStatus JSON with `--json`, and print useful text otherwise.
- [x] Implement the `--wait` loop: baseline at the status immediately before send, then every 200 ms fetch events after baseline and card status until `run_settled`, `stopped`, or `failed`; print the last `assistant_message` text, include `reply`, `state`, and settling `seq` in JSON, and map the 600-second default or `--timeout SECONDS` deadline to exit 4.

Questions
- nothing

Looks wrong
- nothing

## Review of plan

Approved, 2026-12-19, with one correction:

- `aic stop` must call `POST .../cards/{c}/abort`, not `/stop`. The flow file says it ends the run and leaves the agent running; `/stop` ends the agent's process. The test checks that the card is `idle` afterwards with a `run_settled` event whose `aborted` is true.
- In `--wait`, take the state for the JSON result from the card's status after the run settled, and `seq` from the settling event.
- A wrong token is a 401 from the server, which is exit 1, not 3.

## Result

```text
Running tests\cli.rs (target\debug\deps\cli-44e7773bf2ac746c.exe)

running 7 tests
test the_server_is_found_three_ways ... ok
test projects_and_cards_are_listed ... ok
test stop_ends_a_run_in_progress ... ok
test send_and_wait_gives_the_reply ... ok
test a_wait_can_run_out_of_time ... ok
test status_and_read ... ok
test mistakes_have_their_own_exit_codes ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.91s
```

## Handover

Implemented the `aic` CLI in `core/cli/src/main.rs`, including argument parsing, server discovery, HTTP/JSON handling, all listed commands, `/abort`, and `--wait` polling/timeouts. No implementation work remains.

Surprise: an accepted `POST /message` can return an empty 202 response, so the HTTP helper needed to treat a successful empty body as JSON `null` instead of invalid JSON. The dependent server was initially unfinished and later passed after retries.

## Follow-up 1 (lead agent, 2026-12-19)

`aic` with no arguments printed only `usage: aic <projects|cards|send|status|read|stop>`. Other tools and agents will learn the command from its own help, so it must say more. The flow file (step 2) and the new lines in the test `mistakes_have_their_own_exit_codes` say what is wanted:

- `aic --help` and `aic -h` print to stdout, and exit 0 without contacting any server: one line per command with its arguments and what it does; the options `--json`, `--wait`, `--timeout SECONDS`, `--since N`, `--server URL`, `--token TOKEN`; the three ways the server is found (the options, then `AIC_SERVER` and `AIC_TOKEN`, then `server.json` in `AIC_HOME` or `.aic` in the home folder); and the exit codes.
- A usage error still exits 2 with a line starting `usage:` on stderr; add a second line pointing to `--help`.

Change only `core/cli/src/main.rs`. Check: `cargo test -p aic-cli`.

### Result of follow-up 1

```text
Running tests\cli.rs (target\debug\deps\cli-8297fe8fa3789e17.exe)

running 7 tests
test the_server_is_found_three_ways ... ok
test projects_and_cards_are_listed ... ok
test stop_ends_a_run_in_progress ... ok
test a_wait_can_run_out_of_time ... ok
test send_and_wait_gives_the_reply ... ok
test status_and_read ... ok
test mistakes_have_their_own_exit_codes ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.15s
```

## Follow-up 2 (lead agent, 2026-12-19)

The human ran the tool against a real model gateway. A model call can fail (the gateway answers 404, for example) while the card stays healthy: the run settles with no reply. A script or another agent using `aic send --wait` must be able to tell that from an empty answer. The flow file has a new exit code, 5, and two new lines in step 2; read them. `core/cli/tests/cli.rs` has one new test at its end.

- While waiting, also look for an event of type `model_error` among the events after the message was sent; its `text` is what the provider said.
- When the run settles and there was one: print the reply to stdout if any text arrived, print `aic: the model call failed: <text>` to stderr, and exit with code 5.
- With `--json`, the answer is always `{"reply", "state", "seq", "error"}`: `error` is the text, or `null` when the call did not fail; `reply` is `null` when no text arrived. The JSON is printed in both cases; only the exit code and stderr differ.
- `aic status <project> <card>` as text: when the status has a `last_error`, add a line `error: <text>`. The `--json` form already carries `last_error` from the server.
- `--help` lists exit code 5 with the other exit codes.

The server's side (`last_error` in the status, and the `model_error` event from the fake Pi's new `error` scenario) is being finished by other agents right now. If the new test fails because the scenario is unknown or `last_error` is missing, wait three minutes and run again, up to eight times.

Change only `core/cli/src/main.rs`. Check: `cargo test -p aic-cli` (8 tests).

### Result of follow-up 2

```text
Running tests\cli.rs (target\debug\deps\cli-54983dafaa21688e.exe)

running 8 tests
test the_server_is_found_three_ways ... ok
test projects_and_cards_are_listed ... ok
test a_wait_can_run_out_of_time ... ok
test stop_ends_a_run_in_progress ... ok
test send_and_wait_gives_the_reply ... ok
test status_and_read ... ok
test a_failed_model_call_ends_a_wait_with_its_own_exit_code ... ok
test mistakes_have_their_own_exit_codes ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.14s
```