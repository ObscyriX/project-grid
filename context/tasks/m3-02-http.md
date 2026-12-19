# Task: m3-02-http

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [server-api](../flows/server-api.md)
**Depends on:** Its tests pass only once m3-01-runtime is done; your code compiles against the runtime's stub today.

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Implement the HTTP and WebSocket API over the card runtime, the store and git, the serving of the built UI, and the `aic-server` program including its `check` command.

## Background

The project is a web app that runs AI agent sessions as cards. Its core is a Rust workspace with one package per part, so that any part can be replaced later. A package uses only what another package exports, and knowledge of one outside tool stays in one package. The finished packages you build on, each with a flow file in `context/flows`: `core/agent` (the engine-neutral agent interface), `core/pi` (the Pi engine and the fake Pi used in tests), `core/store` (projects and cards on disk), `core/vcs` (git), `core/coord` (hand-off text), `core/host` (devices). Read their `src/lib.rs` for the public API.

## Files

Create or change only these. They exist already, holding the public interface with `todo!()` bodies:

- `core/server/src/http.rs`: `serve`, `ServerHandle::shutdown` and the routes. You may add private modules beside it.
- `core/server/src/main.rs`: the program.

Do not touch:

- `core/server/src/runtime.rs`, `lib.rs`: another task is writing the runtime now. Use its public API as the stub declares it.
- Any `Cargo.toml`. Other tasks run at the same time. If you need a dependency that is not there, name it in your plan.
- Any file under a `tests` folder. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Any other package.

## Interface

The stub files hold it. Keep every public name and signature as it is, because the tests are compiled against them. Private items are yours to choose.

## Rules

- Use `axum` 0.8 (path parameters are written `/{name}`), `tower-http` for the UI files, and `tokio::sync::broadcast` from `Runtime::subscribe` for the WebSocket.
- The route table in the flow file is the contract. JSON field names are those of the Rust structs (`Project`, `Card`, `CardStatus`, `Assignment`, `Script`, `ModelInfo`, `StoredEvent`, `Envelope`) unless the table says otherwise.
- A `PATCH` changes only the fields that are sent.
- Store and git calls are blocking: run them with `tokio::task::spawn_blocking` where they may take long (git push, fetch, pull, clone).
- The token check covers every `/api` route, including the WebSocket upgrade, which must be refused with 401 before upgrading.
- Compare tokens without leaking them in error text or logs.
- `aic-server check` talks to the engine with `aic_pi::PiSession` directly, so it can save Pi's raw records. It is the one place outside `core/pi` allowed to do so, because its purpose is to show those records.
- Parse the program's arguments by hand; no argument-parsing dependency.
- It must build and pass on Windows and Linux.
- Do not run `cargo fmt` or any tool that rewrites files outside this brief. Format only your own files, for example `rustfmt --edition 2021 <file>`.
- Other tasks edit other files of this workspace at the same time. A build error in a file that is not yours is not yours to fix: wait a minute and build again.

## Out of scope

- The card runtime itself. The UI. HTTPS: the server listens on `127.0.0.1` only.

## Check

Run from the repo root:

```
cargo test -p aic-server --test http
```

Done means every test in that output passes.

## Your plan

- [x] Build `core/server/src/http.rs` shared state around the `Arc<Runtime>` and token, centralized JSON error responses, and error mapping: store/runtime not-found -> 404, invalid input -> 400, name/limit/conflict states -> 409, card-running/operation-rejected states -> 409, and unexpected I/O/store failures -> 500; map git `NothingToCommit`, `NoRemote`, and `NotARepo` -> 409, `Failed` -> 400, and unavailable git -> 500.
- [x] Add token authentication for the entire `/api` router, accepting only an exact bearer or `token` query value and returning 401 without exposing the token; ensure the WebSocket is rejected before upgrade and unknown `/api` routes return JSON 404.
- [x] Implement health, recommended-limit, and filesystem routes, including home-directory fallback, sorted directory-only listings, 400 for invalid query input, 404 for missing paths, and 500 for unexpected filesystem failures.
- [x] Implement project list/create/detail/update routes: return the contract's summary/detail shapes; preserve omitted PATCH fields; initialize git and set a remote when requested; map missing projects to 404, invalid names/input to 400, name collisions and limits to 409, and other failures to 500.
- [x] Implement card create/update/delete routes: preserve omitted PATCH fields, validate parents/cards through the store, stop before removal, and map missing records to 404, duplicate names or reached limits to 409, invalid input to 400, and unexpected runtime/store failures to 500.
- [x] Implement card lifecycle, message, status, and event routes, returning 202 for accepted messages and 204 for deletion as specified; map missing cards/runtime conflicts to 404/409 and invalid messages/query numbers to 400.
- [x] Implement card file, full system-prompt, parsed plan, script-list, model-list, and model-set routes; permit writing only prompt, reject unsupported file names or malformed bodies with 400/404 as specified, and map runtime/store failures through the central status mapping.
- [x] Implement git status/init/commit/push/fetch/pull routes on the project's directory, serialize the public status shape, run blocking git operations with `spawn_blocking`, synchronize project remote metadata when setting origin, reject pull while a project card runs with 409, and apply the git HTTP error map above.
- [x] Implement local and URL project import: import saved `project.json` projects, create an external-working-folder project for ordinary local directories, clone ordinary repositories into the chosen/default repos destination, preserve history for cloned saved projects, and map missing paths to 404, duplicate project names to 409, malformed requests/import failures to 400, and unexpected store I/O to 500.
- [x] Implement `/api/ws` using `Runtime::subscribe`, forwarding each envelope as JSON text and handling lag/closure without changing the event sequence.
- [x] Implement UI serving from `ui_dir` with real-file precedence, `index.html` fallback for non-file paths, and no token requirement; leave missing UI configuration without affecting `/api`.
- [x] Implement `serve` and `ServerHandle::shutdown`: bind and retain the real address, generate a token when absent, atomically write `server.json` in `info_dir` with URL/token, run graceful shutdown, and stop all runtime cards during handle shutdown.
- [x] Implement `core/server/src/main.rs`'s hand-written argument parsing for server options and `check`; construct the store/runtime/Pi engine, serve on loopback with Ctrl+C shutdown, print the address/token, write check records as JSONL, exit 1 with a useful error on bind/engine failure, and honor `--port`, `--root`, `--ui`, `--engine-command`, `--model`, and `--out`.
- [x] Format only `core/server/src/http.rs`, `core/server/src/main.rs`, and the task brief as needed, then run `cargo test -p aic-server --test http` and record the real output.

### Questions

- nothing

### Looks wrong

- nothing

## Review of plan

Approved, 2026-12-19. Notes to follow while coding:

- **Token first.** An `/api` call without the right token is 401 even when the route does not exist; with the token an unknown `/api` route is a JSON 404.
- **Project creation** runs `git init` when `git` is true or missing and git is available; when git is not installed the project is still created. A `remote` in the body or in a `PATCH` is saved on the project and, when the folder is a repo, also set as git's `origin`.
- **Import from an address.** Clone into a temporary folder under the store's root first, look for `project.json`, then move the clone into place: `projects/<project id>` for a saved project, else `dest` or `<root>/repos/<name>`. The name is the last part of the address without `.git`. Remove the temporary folder when the import fails. An ordinary folder becomes a project named after the folder, with that name as its group and the folder as `working_dir`.
- **`events` without `since`** returns every event.
- **`/api/fs`**: `parent` is null at the top of a drive or of the file system. Sort folder names without regard to case.
- **WebSocket:** when the subscriber falls behind, skip what was lost and carry on; the page reads what it missed through `events?since=`.
- **`--engine-command`** takes every following argument up to the next one that starts with `--`.
- **`aic-server check`:** session ID `aic-check`, a temporary session folder, the prompt `Reply with one word: ready`. Write each raw Pi record as one line as it arrives and stop after `agent_settled`. Exit 0 when it was seen, else 1 with the reason on stderr; give up after 120 seconds.
- **Default port** 8787. Print one line with the full address including `?token=` so the human can open it.

## Result

```text
    Finished `test` profile [unoptimized + debuginfo] in 0.80s
     Running tests\http.rs (target\debug\deps\http-b0be6598ba8944e2.exe)

running 14 tests
    Finished `dev` profile [unoptimized + debuginfo] in 0.22s
test the_server_writes_where_it_can_be_found ... ok
test folders_can_be_listed_for_picking ... ok
test api_calls_need_the_token_and_the_ui_does_not ... ok
test projects_can_be_made_listed_and_changed ... ok
test card_files_plan_scripts_and_prompt ... ok
test cards_can_be_added_changed_and_removed ... ok
test importing_local_folders ... ok
test models_over_http ... ok
test the_check_command_saves_what_the_engine_sends ... ok
test live_events_arrive_over_websocket ... ok
test a_chat_over_http ... ok
test a_project_without_git_can_get_it_later ... ok
test importing_from_a_git_address ... ok
test git_buttons_over_http ... ok

test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.19s
```

## Handover

Done: the complete HTTP/WebSocket API, project/card/git/import/file/UI/server lifecycle behavior, and the `aic-server` program plus `check` command are implemented in the two allowed source files. Both the package build and test compilation passed; the full HTTP integration suite passed all 14 tests. Nothing is left.

Surprised by: another agent's runtime implementation initially produced a compiler query cycle while both tasks were changing the package; it cleared on the next retry without editing `runtime.rs`.

Known limits: none beyond the documented scope (loopback HTTP only, no HTTPS/UI implementation). The shutdown path now signals active WebSockets before awaiting graceful server termination.

## Follow-up 1 (lead agent, 2026-12-19)

Found by running the program by hand: the token the server made was 23 characters built from the clock and the process ID, which a local program could guess. The flow file now says how it must be made, and a new test `a_token_made_by_the_server_is_long_and_random` in `core/server/tests/http.rs` checks it.

- Make the token from 32 bytes of the system's random source, as 64 hex characters. The `getrandom` crate has been added to `core/server/Cargo.toml` for this. Do not fall back to the clock if it fails; return the error from `serve`.
- On Unix, write `server.json` so only the owner can read it (mode 0600), under `#[cfg(unix)]`.
- Print the address as `http://127.0.0.1:<port>/?token=<token>` (with the `/`).

Check: `cargo test -p aic-server --test http`. Record the result below.

### Result of follow-up 1

```text
   Compiling aic-store v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\store)
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
    Finished `test` profile [unoptimized + debuginfo] in 17.00s
     Running tests\http.rs (target\debug\deps\http-1ce9950d55efc241.exe)

running 15 tests
    Finished `dev` profile [unoptimized + debuginfo] in 0.23s
test a_token_made_by_the_server_is_long_and_random ... ok
test the_server_writes_where_it_can_be_found ... ok
test folders_can_be_listed_for_picking ... ok
test api_calls_need_the_token_and_the_ui_does_not ... ok
test projects_can_be_made_listed_and_changed ... ok
test cards_can_be_added_changed_and_removed ... ok
test card_files_plan_scripts_and_prompt ... ok
test importing_local_folders ... ok
test models_over_http ... ok
test the_check_command_saves_what_the_engine_sends ... ok
test live_events_arrive_over_websocket ... ok
test a_chat_over_http ... ok
test a_project_without_git_can_get_it_later ... ok
test importing_from_a_git_address ... ok
test git_buttons_over_http ... ok

test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 31.67s
```

## Follow-up 2 (lead agent, 2026-12-19)

Found in the browser, by pressing the Git "Init" button: the page sends `POST .../git/init` with no body, and the server answered 400 because it expected JSON. The tests had always sent `{}`. The flow file (step 2 and the route table) and two new tests, `routes_that_need_no_input_take_no_body` and `a_card_in_use_cannot_be_removed`, say what is wanted:

- `start`, `stop`, `abort` and the git routes `init`, `push`, `fetch` and `pull` accept a request with no body and no content type, and also one with a JSON body, which they ignore.
- `StoreError` has a new variant, `InUse` (removing a project's only card, or a card that has workers). Map it to 409. `core/server/src/http.rs` does not compile until its match on `StoreError` covers it.

The second test passes only once the store's follow-up 2 is in, which another agent is doing now: if it fails because the store still removes the card, wait two minutes and run again, up to five times.

Change only `core/server/src/http.rs` and `main.rs`. Check: `cargo test -p aic-server --test http` (17 tests).

### Result of follow-up 2

```text
    Blocking waiting for file lock on build directory
   Compiling aic-store v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\store)
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
    Finished `test` profile [unoptimized + debuginfo] in 18.39s
     Running tests\http.rs (target\debug\deps\http-1ce9950d55efc241.exe)

running 17 tests
   Compiling aic-pi v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\pi)
    Finished `dev` profile [unoptimized + debuginfo] in 2.05s
test a_token_made_by_the_server_is_long_and_random ... ok
test the_server_writes_where_it_can_be_found ... ok
test folders_can_be_listed_for_picking ... ok
test api_calls_need_the_token_and_the_ui_does_not ... ok
test projects_can_be_made_listed_and_changed ... ok
test a_card_in_use_cannot_be_removed ... ok
test card_files_plan_scripts_and_prompt ... ok
test cards_can_be_added_changed_and_removed ... ok
test importing_local_folders ... ok
test models_over_http ... ok
test live_events_arrive_over_websocket ... ok
test the_check_command_saves_what_the_engine_sends ... ok
test a_chat_over_http ... ok
test a_project_without_git_can_get_it_later ... ok
test routes_that_need_no_input_take_no_body ... ok
test importing_from_a_git_address ... ok
test git_buttons_over_http ... ok

test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 30.22s
```

## Follow-up 3 (lead agent, 2026-12-19)

`aic-server --help` answered "unknown argument" with exit code 1. The human will first run this program on another machine, so it must explain itself. The flow file (step 6) and the new test `the_program_explains_itself` say what is wanted:

- `--help` and `-h` print, to stdout, every option (`--port`, `--root`, `--ui`, `--engine-command`), the default port 8787, and the `check` command with `--engine-command`, `--model` and `--out`, then exit 0. Include one example line for a demo with the fake Pi and one for Windows where Pi is a `.cmd` file (`--engine-command cmd /c pi`).
- An option it does not know: a message on stderr that names the option and points to `--help`, exit code 2.

Change only `core/server/src/main.rs` (and `http.rs` if needed). Check: `cargo test -p aic-server --test http` (18 tests).

### Result of follow-up 3

```text
    Blocking waiting for file lock on build directory
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
    Finished `test` profile [unoptimized + debuginfo] in 6.20s
     Running tests\http.rs (target\debug\deps\http-1ce9950d55efc241.exe)

running 18 tests
test the_program_explains_itself ... ok
    Finished `dev` profile [unoptimized + debuginfo] in 0.24s
test a_token_made_by_the_server_is_long_and_random ... ok
test the_server_writes_where_it_can_be_found ... ok
test folders_can_be_listed_for_picking ... ok
test api_calls_need_the_token_and_the_ui_does_not ... ok
test projects_can_be_made_listed_and_changed ... ok
test a_card_in_use_cannot_be_removed ... ok
test card_files_plan_scripts_and_prompt ... ok
test cards_can_be_added_changed_and_removed ... ok
test importing_local_folders ... ok
test models_over_http ... ok
test live_events_arrive_over_websocket ... ok
test the_check_command_saves_what_the_engine_sends ... ok
test a_chat_over_http ... ok
test a_project_without_git_can_get_it_later ... ok
test routes_that_need_no_input_take_no_body ... ok
test importing_from_a_git_address ... ok
test git_buttons_over_http ... ok

test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 32.41s
```

## Follow-up 4 (lead agent, 2026-12-19)

Two routes change so that cards on another device are covered. The flow file's route table and step 3 say how.

- `GET .../cards/{c}/scripts` must call `Runtime::scripts`, not the store, so a card on another device lists the scripts on that device.
- `POST .../git/commit` must call `Runtime::sync_remote_files` for the project before committing. When that fails (a device cannot be reached), commit anyway and add `"warnings": ["<the message>"]` to the answer beside `"hash"`. When it succeeds, `warnings` is an empty list.

Another agent is implementing those two runtime methods right now. Until they are in they panic with "not yet implemented", which will fail the scripts and commit tests: wait three minutes and try again, up to eight times.

Change only `core/server/src/http.rs`. Check: `cargo test -p aic-server --test http` (18 tests; the existing scripts and git tests cover both routes for local cards).

### Result of follow-up 4

```text
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
    Finished `test` profile [unoptimized + debuginfo] in 5.06s
     Running tests\http.rs (target\debug\deps\http-1ce9950d55efc241.exe)

running 18 tests
test the_program_explains_itself ... ok
    Finished `dev` profile [unoptimized + debuginfo] in 0.20s
test a_token_made_by_the_server_is_long_and_random ... ok
test the_server_writes_where_it_can_be_found ... ok
test folders_can_be_listed_for_picking ... ok
test api_calls_need_the_token_and_the_ui_does_not ... ok
test projects_can_be_made_listed_and_changed ... ok
test a_card_in_use_cannot_be_removed ... ok
test cards_can_be_added_changed_and_removed ... ok
test card_files_plan_scripts_and_prompt ... ok
test importing_local_folders ... ok
test models_over_http ... ok
test the_check_command_saves_what_the_engine_sends ... ok
test a_chat_over_http ... ok
test live_events_arrive_over_websocket ... ok
test a_project_without_git_can_get_it_later ... ok
test routes_that_need_no_input_take_no_body ... ok
test importing_from_a_git_address ... ok
test git_buttons_over_http ... ok

test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.79s
```

## Follow-up 5 (lead agent, 2026-12-19)

Two things the human asked for. The flow file has changed for both: the route table (five new rows and two changed ones), a new step 5 "Network access", the program's options, and four decisions. Read them. `core/server/tests/http.rs` has four new tests at its end and two new words in the help test.

**A. Network access (LAN).** `ServeOptions` has two new fields, `lan` and `lan_addrs`; `core/server/src/main.rs` does not compile until it sets them. The `if-addrs` crate has been added for listing the device's addresses.

- The listener on the address in `ServeOptions::addr` always stays. With network access on, add one listener per network address on the same port, all serving the same router. With it off, close those listeners (abort their tasks so the port is free at once).
- The addresses: `lan_addrs` when given (tests pass `127.0.0.2`), else the device's IPv4 addresses from `if-addrs`, leaving out loopback and link-local (169.254.x.x).
- At start: `lan` when given, else the value in `<store root>/server-settings.json`, else off. Save the value in use to that file, as `{"lan": true}` or `{"lan": false}`.
- `GET /api/server` and `PUT /api/server {"lan": bool}` as in the table. `PUT` with a body that has no boolean `lan` is 400. When network access is asked for and no address can be listened on, answer 409 and stay off. Switching on when already on changes nothing.
- The answer never contains the token.
- `ServerHandle::shutdown` closes the network listeners too.
- The program: `--lan` and `--no-lan`, shown in `--help`. With network access on, print each network address and one line of warning that the connection is not encrypted and anyone who can watch the network can take the token.

**B. Devices.**

- `PUT /api/projects/{p}/devices/{d}`, `DELETE .../devices/{d}` and `POST .../devices/{d}/check`, as in the table. The check calls `Runtime::check_device`, which another agent is implementing now.
- Creating or changing a card: a `device` must be `local` or one of the project's devices, else 404. `POST .../cards` accepts `device`. When a `PATCH` changes the device, stop the card's agent before saving.

`Runtime::check_device` panics with "not yet implemented" until the runtime agent finishes: if only the device test fails for that reason, wait three minutes and try again, up to eight times.

Change only `core/server/src/http.rs` and `main.rs` (private modules beside them are fine). Check: `cargo test -p aic-server --test http` (22 tests).

### Result of follow-up 5

The real machine address listing through `if-addrs` was not directly tested; the HTTP tests inject `127.0.0.2` with `lan_addrs`. The address filtering and enumeration code is used only by the real program.

```text
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
    Finished `test` profile [unoptimized + debuginfo] in 16.93s
     Running tests\http.rs (target\debug\deps\http-e8b5e352ae0042ed.exe)

running 22 tests
    Finished `dev` profile [unoptimized + debuginfo] in 0.22s
test a_token_made_by_the_server_is_long_and_random ... ok
test the_server_writes_where_it_can_be_found ... ok
test folders_can_be_listed_for_picking ... ok
test api_calls_need_the_token_and_the_ui_does_not ... ok
test projects_can_be_made_listed_and_changed ... ok
test a_card_in_use_cannot_be_removed ... ok
test cards_can_be_added_changed_and_removed ... ok
test card_files_plan_scripts_and_prompt ... ok
test importing_local_folders ... ok
test the_saved_choice_is_used_at_the_next_start_unless_an_option_says_otherwise ... ok
test models_over_http ... ok
test live_events_arrive_over_websocket ... ok
test the_check_command_saves_what_the_engine_sends ... ok
test devices_can_be_added_checked_used_and_removed ... ok
test the_program_explains_itself ... ok
test a_chat_over_http ... ok
test network_access_is_off_until_it_is_switched_on ... ok
test shutting_down_closes_the_network_listener_too ... ok
test a_project_without_git_can_get_it_later ... ok
test routes_that_need_no_input_take_no_body ... ok
test importing_from_a_git_address ... ok
test git_buttons_over_http ... ok

test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 19.46s
```

```text
   Compiling tempfile v3.27.0
   Compiling hyper v1.13.1
   Compiling tower v0.5.3
   Compiling tower-http v0.6.11
   Compiling hyper-util v0.1.22
   Compiling axum v0.8.9
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
   Compiling aic-cli v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\cli)
    Finished `test` profile [unoptimized + debuginfo] in 16.46s
     Running unittests src\main.rs (target\debug\deps\aic-9d7102a8f324f256.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\cli.rs (target\debug\deps\cli-89206d7b88784df6.exe)

running 7 tests
    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on build directory
    Finished `dev` profile [unoptimized + debuginfo] in 0.50s
test the_server_is_found_three_ways ... ok
test projects_and_cards_are_listed ... ok
test a_wait_can_run_out_of_time ... ok
test send_and_wait_gives_the_reply ... ok
test stop_ends_a_run_in_progress ... ok
test status_and_read ... ok
test mistakes_have_their_own_exit_codes ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.33s
```

## Follow-up 6 (lead agent, 2026-12-19)

Found by using the Devices dialog in a browser: a device ID with a space is refused with only "invalid device ID". Say what is allowed, in each of the 400 answers of `PUT /api/projects/{p}/devices/{d}`:

- the ID: "a device name may use only letters, digits, - and _, and cannot be local"
- the host: "the SSH host cannot be empty or start with -"
- the system: "the system must be linux or windows"

Statuses do not change. Check: `cargo test -p aic-server --test http` (22 tests).

### Result of follow-up 6

```text
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
    Finished `test` profile [unoptimized + debuginfo] in 12.77s
     Running tests\http.rs (target\debug\deps\http-e8b5e352ae0042ed.exe)

running 22 tests
   Compiling aic-pi v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\pi)
    Finished `dev` profile [unoptimized + debuginfo] in 2.14s
test a_token_made_by_the_server_is_long_and_random ... ok
test the_server_writes_where_it_can_be_found ... ok
test api_calls_need_the_token_and_the_ui_does_not ... ok
test folders_can_be_listed_for_picking ... ok
test projects_can_be_made_listed_and_changed ... ok
test a_card_in_use_cannot_be_removed ... ok
test cards_can_be_added_changed_and_removed ... ok
test card_files_plan_scripts_and_prompt ... ok
test importing_local_folders ... ok
test models_over_http ... ok
test the_saved_choice_is_used_at_the_next_start_unless_an_option_says_otherwise ... ok
test live_events_arrive_over_websocket ... ok
test the_check_command_saves_what_the_engine_sends ... ok
test the_program_explains_itself ... ok
test a_chat_over_http ... ok
test devices_can_be_added_checked_used_and_removed ... ok
test shutting_down_closes_the_network_listener_too ... ok
test network_access_is_off_until_it_is_switched_on ... ok
test a_project_without_git_can_get_it_later ... ok
test routes_that_need_no_input_take_no_body ... ok
test importing_from_a_git_address ... ok
test git_buttons_over_http ... ok

test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 23.65s
```

## Follow-up 7 (lead agent, 2026-12-19)

The human asked for a debug mode with a log that is easy to search. The flow file has a new step 8, "Write the debug log", with a table of events, and the program has a new option `--debug-dir DIR`; read both and [debug-log](../flows/debug-log.md). `core/server/tests/http.rs` has two new tests at its end and one new word in the help test. The log is `runtime.debug()` (an `aic_debug::DebugLog`; it does nothing when debug mode is off).

**In `http.rs`:**

- In `serve`, as soon as the token is known, call `debug.hide(&token)`. Only then log anything. Never put the token in a `msg` or in `data` yourself either.
- `server.start` once the listeners are up: `addr` is the address in `ServerHandle::addr` as text (`127.0.0.1:8793`), plus `lan`, `lan_urls`, `ui_dir`. `server.lan` when network access is switched. `server.stop` in `shutdown`.
- `http.request` for every `/api` call, from a layer outside the token check, so that a 401 is logged too. `data`: `method`, `path` (the address without the query), `status`, `ms`. For a status of 400 or above also `error`: the text of the `error` field of the answer; read the answer's body for it and put the same bytes back. Levels as in the table. Calls for the page's files are not logged.
- When the path is `/api/projects/{p}...`, the entry carries `{p}` as its project (even when no such project exists), except for `/api/projects/import`. When it goes on with `/cards/{c}`, it carries `{c}` as its card. Decode `%20` and the like.
- `http.ws_open` and `http.ws_close` for the live events; `git.action` in the git routes, with the project, the `action` and, when it failed, `error` at level `warn`.
- With debug mode off, the layer must do nothing but pass the request on.

**In `main.rs`:**

- `--debug-dir DIR`: start a log with `DebugLog::start(&dir, true)` and set it as the runtime's `options.debug` before the runtime is made. If it cannot be started, say why and exit with code 1. Say on stderr which folder is being written, as `debug log: <the run folder>`. Add the option to `--help`. `check` does not take it.

The card runtime writes its own entries and the engine files; another agent is doing that now. Until it is done, `debug_mode_logs_requests_and_never_the_token` fails at its last two lines only (the engine file `demo.main.jsonl`). If that is the only failure, wait three minutes and run again, up to eight times.

Change only `core/server/src/http.rs` and `main.rs` (private modules beside them are fine). Check: `cargo test -p aic-server --test http` (24 tests) and `cargo test -p aic-cli` (7 tests).

### Result of follow-up 7

```text
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
    Finished `test` profile [unoptimized + debuginfo] in 4.86s
     Running tests\http.rs (target\debug\deps\http-9a9d45ba2392bf02.exe)

running 24 tests
    Blocking waiting for file lock on build directory
test the_program_explains_itself ... ok
    Finished `dev` profile [unoptimized + debuginfo] in 2.49s
test a_token_made_by_the_server_is_long_and_random ... ok
test api_calls_need_the_token_and_the_ui_does_not ... ok
test folders_can_be_listed_for_picking ... ok
test the_server_writes_where_it_can_be_found ... ok
test projects_can_be_made_listed_and_changed ... ok
test a_card_in_use_cannot_be_removed ... ok
test cards_can_be_added_changed_and_removed ... ok
test card_files_plan_scripts_and_prompt ... ok
test importing_local_folders ... ok
test the_saved_choice_is_used_at_the_next_start_unless_an_option_says_otherwise ... ok
test shutting_down_closes_the_network_listener_too ... ok
test network_access_is_off_until_it_is_switched_on ... ok
test the_program_writes_a_debug_log_when_asked ... ok
test models_over_http ... ok
test live_events_arrive_over_websocket ... ok
test a_chat_over_http ... ok
test the_check_command_saves_what_the_engine_sends ... ok
test debug_mode_logs_requests_and_never_the_token ... ok
test devices_can_be_added_checked_used_and_removed ... ok
test a_project_without_git_can_get_it_later ... ok
test routes_that_need_no_input_take_no_body ... ok
test importing_from_a_git_address ... ok
test git_buttons_over_http ... ok

test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 36.38s
```

```text
   Compiling sync_wrapper v1.0.3
   Compiling hyper v1.13.1
   Compiling tower-http v0.6.11
   Compiling tower v0.5.3
   Compiling axum-core v0.5.6
   Compiling hyper-util v0.1.22
   Compiling axum v0.8.9
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
   Compiling aic-cli v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\cli)
    Finished `test` profile [unoptimized + debuginfo] in 15.75s
     Running unittests src\main.rs (target\debug\deps\aic-0dfe49ca65d2362e.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\cli.rs (target\debug\deps\cli-54983dafaa21688e.exe)

running 7 tests
    Blocking waiting for file lock on build directory
    Finished `dev` profile [unoptimized + debuginfo] in 6.30s
test projects_and_cards_are_listed ... ok
test the_server_is_found_three_ways ... ok
test stop_ends_a_run_in_progress ... ok
test send_and_wait_gives_the_reply ... ok
test a_wait_can_run_out_of_time ... ok
test status_and_read ... ok
test mistakes_have_their_own_exit_codes ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 14.43s
```

## Follow-up 8 (lead agent, 2026-12-19)

One change asked for by the human: the default port is 8790, not 8787. In `core/server/src/main.rs` change the default and the number in `--help`. A message about a port that cannot be used must name the port. `core/server/tests/http.rs` has a new test `the_default_port_is_8790`, and the help test now looks for `8790`.

The same test file has another new test, `a_failed_model_call_shows_in_the_status_and_the_events`. Nothing in your files needs to change for it: `CardStatus` has a new field `last_error` that the runtime agent is filling in now, and it reaches the page through the routes you already have. It fails until that agent is done. If it is the only failure, wait three minutes and run again, up to eight times; do not touch `runtime.rs`.

Change only `core/server/src/main.rs`. Check: `cargo test -p aic-server --test http` (26 tests).

### Result of follow-up 8

```text
   Compiling aic-server v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\server)
    Finished `test` profile [unoptimized + debuginfo] in 4.72s
     Running tests\http.rs (target\debug\deps\http-9a9d45ba2392bf02.exe)

running 26 tests
    Finished `dev` profile [unoptimized + debuginfo] in 0.28s
test a_token_made_by_the_server_is_long_and_random ... ok
test folders_can_be_listed_for_picking ... ok
test api_calls_need_the_token_and_the_ui_does_not ... ok
test projects_can_be_made_listed_and_changed ... ok
test a_card_in_use_cannot_be_removed ... ok
test cards_can_be_added_changed_and_removed ... ok
test the_server_writes_where_it_can_be_found ... ok
test card_files_plan_scripts_and_prompt ... ok
test importing_local_folders ... ok
test the_default_port_is_8790 ... ok
test the_saved_choice_is_used_at_the_next_start_unless_an_option_says_otherwise ... ok
test the_program_writes_a_debug_log_when_asked ... ok
test models_over_http ... ok
test live_events_arrive_over_websocket ... ok
test the_check_command_saves_what_the_engine_sends ... ok
test debug_mode_logs_requests_and_never_the_token ... ok
test a_failed_model_call_shows_in_the_status_and_the_events ... ok
test a_chat_over_http ... ok
test the_program_explains_itself ... ok
test devices_can_be_added_checked_used_and_removed ... ok
test shutting_down_closes_the_network_listener_too ... ok
test network_access_is_off_until_it_is_switched_on ... ok
test a_project_without_git_can_get_it_later ... ok
test routes_that_need_no_input_take_no_body ... ok
test importing_from_a_git_address ... ok
test git_buttons_over_http ... ok

test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 19.60s
```