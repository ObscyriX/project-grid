# Task: m6-04-engine-install

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [engine-install](../flows/engine-install.md) (steps 4 to 11), [pi-engine](../flows/pi-engine.md) (step 1), [server-api](../flows/server-api.md) (the three `/api/engine` routes, steps 7 and 9)
**Depends on:** m6-03-user-chat-core

Read this brief, the flow files above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

The tool can download the agent engine itself, as a portable copy under its own data folder, when the human presses a button in the page. The server reports the engine's status, installs it, removes it, and uses it to run local cards when no engine command was given on the command line. The server starts even when no engine is present, so the page can offer the download.

## Background

Until now the human had to install the engine and have it on the PATH. The engine is the npm package `@earendil-works/pi-coding-agent`, version 1.12.0 today, which needs Node.js 22.19 or newer and whose `package.json` has the entry `"bin": {"pi": "dist/bundle/cli.js"}`. On the human's machine a plain `npm install` fails behind a company proxy with `UNABLE_TO_GET_ISSUER_CERT_LOCALLY` and succeeds when Node is started with `--use-system-ca`. The page side is already built: the dialog calls `GET /api/engine`, `POST /api/engine/install` and `DELETE /api/engine` and polls the status.

## Files

Create or change only these:

- `core/agent/src/lib.rs`: the engine-neutral shapes and traits the flow names (`EngineStatus`, `EngineInstallResult`, `EngineAdministration`, `EngineLaunch`, `EngineLaunchResolver`).
- `core/pi/src/install.rs` (new), `core/pi/src/lib.rs`, `core/pi/src/engine.rs`: the Node.js check, the pinned install into a staging folder, the proof of the installed copy, removal, and resolving which command starts a local card.
- `core/server/src/runtime.rs`, `core/server/src/http.rs`, `core/server/src/main.rs`: the three routes, one install at a time, refusing removal while a local card runs, the resolution order, `--engine-install-command`, and starting without an engine.
- `run.bat`, `run-debug.bat`, `build.bat`: only what step 9 of the server-api flow says.

Do not touch:

- Any test file. The tests are written before you start; if one looks wrong, stop and say so.
- Provider sign-in and gateways: task m6-05. Do not create `core/pi/src/auth.rs` or `gateway.rs`.
- `README.md` and `skills/`: task m6-11 rewrites the documents.
- Any flow file, anything under `ui/`.

## Interface

The tests written for this task are the interface: `core/pi/tests/install.rs` (new), the resolution cases in `core/pi/tests/pi_engine.rs`, and the engine cases in `core/server/tests/http.rs` and `runtime.rs`. The JSON shapes are in the server-api route table; the page already reads them.

## Rules

- Nothing is downloaded at start-up, on a status read or on a card start. Only an accepted `POST /api/engine/install` starts an install.
- The install command is `install --ignore-scripts --prefix <staging folder> @earendil-works/pi-coding-agent@<pinned version>` run through a replaceable command, so tests use a stand-in and never the network. Never `-g`, never a version range.
- The install's environment has `NODE_OPTIONS` containing `--use-system-ca`. Certificate checks are never switched off: no `strict-ssl=false`, no `NODE_TLS_REJECT_UNAUTHORIZED`.
- The portable engine is started as `node <absolute path of the file named by the "bin" entry in the installed package.json>`, read from that file, never through the `.cmd` or shell shim.
- A failed install never damages a copy that was ready. Removal deletes only the runtime folder and keeps `<root>/engine/agent`.
- Resolution for a local card: a command given by the human wins; otherwise a ready portable copy; otherwise the command on the PATH, as today. A card on another device is never given the local portable copy. The portable copy runs with `PI_CODING_AGENT_DIR=<root>/engine/agent`.
- The package name, file names, version, environment variable and command line live only in `core/pi`. `core/server` sees the neutral shapes.
- Text a user reads says "engine" or "agent engine". In an error from the install, replace only the package's and the engine's name with "the engine" and keep the rest; the full raw text goes to the debug log.
- Existing behaviour keeps working: every existing test passes, and `--engine-command` behaves as before.
- Format only your own files (`rustfmt <file>`); never `cargo fmt`.

## Out of scope

- Downloading Node.js. Updating an installed copy automatically. Installing anything on a remote device.

## Check

Run from the repo root:

```
cargo test --workspace
```

Done means every test passes, with `test result: ok` for every test binary and no `FAILED` line.

## Your plan

<Sub-agent: list your steps as a checklist, then your questions and anything in this brief that looks wrong. Write no code yet.>

- [x] Add the engine-neutral serializable status/result types and the administration and launch-resolution traits in `core/agent/src/lib.rs`, exactly as fixed by the tests.
- [x] Add `core/pi/src/install.rs` and exports in `core/pi/src/lib.rs`. Keep the three steady-state directories under `<root>/engine/` as `runtime/` (the verified copy), `agent/` (isolated settings/sign-ins, never removed), and `.installing/` (staging only). Before each accepted install, remove a stale staging directory; create a fresh `.installing/`; run the package command only against that prefix; validate the pinned package version, package `bin` metadata, safe relative entry path and `node <absolute staging entry> --version`; and leave `runtime/` untouched on install, command, metadata, entry or verification failure. On success, move an existing `runtime/` to a transient sibling backup, rename `.installing/` to `runtime/`, and delete the backup; if either move fails, restore the previous runtime and clean or preserve staging only for rollback/diagnosis. Thus a ready copy remains usable after every failed install, including a failed replacement.
- [x] Find `node` and the package manager from `PATH`: default vectors are `node`/`npm` on Linux and `node`/`npm.cmd` on Windows. Start `npm.cmd` as a process with argument-vector elements (the Rust `Command` Windows batch-file launch path), never by joining a shell command string or interpolating the prefix into a quoted command line. `--engine-install-command` and `PiPortableEngine::with_commands(root, node_command, install_command)` replace the complete commands, so stand-in vectors such as `powershell.exe ... -File <script>` run unchanged and no test reaches the network.
- [x] Enforce the exact install arguments `install --ignore-scripts --prefix <root>/engine/.installing @earendil-works/pi-coding-agent@1.12.0`. Start it with captured stdout/stderr and `NODE_OPTIONS` equal to the user's existing value plus a whitespace-separated `--use-system-ca` token when absent. Remove `NODE_TLS_REJECT_UNAUTHORIZED` from the child environment, pass no `strict-ssl=false` argument or npm setting, and explicitly test/retain the existing negative assertions so the implementation proves certificate checks were not disabled.
- [x] Make `PiPortableEngine` status/install/remove use a shared in-process state: `status` only observes (Node check plus package/runtime state) and never installs; install publishes `installing`, and terminal `ready`/`failed` remains available to a later `GET` rather than disappearing into the completed task. At the server boundary atomically gate the operation state so only one install/removal is admitted, return 409 for another operation, and cache the background task's terminal status. Removal deletes only `runtime/`, refuses while an install or a local running/starting agent exists, and leaves `agent/`.
- [x] Implement safe, pinned metadata helpers: `PORTABLE_ENGINE_VERSION`, `check_node`, `verify_install` and `portable_entry`; parse the installed `package.json` `bin` entry, reject absolute, parent-traversing or escaping paths, and construct an absolute entry below `engine/runtime/node_modules/@earendil-works/pi-coding-agent`. The installer and verifier always use the supplied node-command vector, while a portable launch intentionally resolves to `node <absolute entry>` and never a `.cmd`/`.bin` shim.
- [x] Implement `PiEngine::resolve_launch`. Resolution in one place is: configured human/remote-device command, then verified portable copy for a local target, then `pi` on PATH. `Runtime::start_locked` passes the card's local/remote flag plus the relevant configured command, the User Chat path calls it with `is_local=true`, and `check_device` calls it with the target device flag; the resulting command and env enter `AgentSpec` unchanged. A remote card/check never receives the local portable command or `PI_CODING_AGENT_DIR`; only the portable local launch receives that variable pointing at `<root>/engine/agent`.
- [x] Preserve all existing launch behavior: a non-empty `--engine-command` still wins and is passed exactly as before, the PATH fallback remains `pi`, `launch.rs` continues building Pi flags/tools, and `session.rs` continues starting the resolved program with no package-specific knowledge. Start the normal server and `check` resolution with an empty configured command when the human gave none, so an absent engine cannot abort startup; a later local card start resolves PATH/portable and reports the neutral "agent engine is not installed or is not on PATH" start failure.
- [x] Wire `RuntimeOptions.engine_administration` and `engine_launch_resolver`, plus `Runtime::engine_status/install_engine/remove_engine`, into `Runtime::new`, card starts, User Chat, and device checks. `with_pi(Vec<String>)` keeps non-empty values as the human command and test injection API; the real server registers `PiPortableEngine` and `PiEngine` against the store root.
- [x] Add authenticated GET/POST/DELETE engine routes in `core/server/src/http.rs` with 200/202/204 and 409/500 mapping, no package or secret text in responses, and a 202 response whose status is already `installing`.
- [x] Update `core/server/src/main.rs` and the three allowed Windows scripts for `--engine-install-command`, help/usage wording, no-install-at-start, the same resolution for `check`, and startup with no engine. On normal/failing child install output, sanitize only the concrete package and engine names to "the engine" while retaining the remainder (including `UNABLE_TO_GET_ISSUER_CERT_LOCALLY`); send the unmodified captured stdout/stderr through an optional generic diagnostic callback owned by `PiPortableEngine` so the server's `DebugLog` receives the raw text without widening the fixed public administration result.
- [x] Run the targeted file formatting only, then `cargo test --workspace`; require every test binary/doc test to report success with no `FAILED`. Keep all pre-existing test files unchanged: `core/agent/tests/contract.rs`; `core/cli/tests/{cli,help}.rs`; `core/coord/tests/coord.rs`; `core/debug/tests/debug.rs`; `core/host/tests/host.rs`; `core/store/tests/store.rs`; `core/vcs/tests/vcs.rs`; all existing `core/pi/tests/{fake_pi,framing,launch,pi_engine,pi_session,translate}.rs`; and `core/server/tests/{approvals,http,runtime}.rs`. Also satisfy every already-written new engine case in `core/pi/tests/install.rs` and the existing http/runtime files; no new additional test appears unsatisfiable.

### Questions / possible inconsistencies

- The fixed `EngineInstallResult` carries only sanitized `EngineStatus`, so it has no raw stderr field. The plan uses an optional Pi-internal diagnostic callback wired by `main` (not a trait-shape change) to put raw installer text in `DebugLog`; please correct this if the lead intends another raw-log channel.
- Replacing a non-empty directory is not a single atomic rename on Windows or POSIX. The plan therefore uses the transient sibling backup described above; the approved steady-state layout remains `runtime`, `.installing`, and `agent`, but rollback needs that short-lived backup. Please correct this if no temporary backup directory is allowed.
- I found no contradiction in the written test contracts and no new written test I believe cannot be met. The server must distinguish “no configured human command” from the old default `["pi"]`; the tests explicitly define a non-empty `engine_commands` entry as human/configured, so my plan will represent the real no-override case as empty/absent and perform PATH fallback in the resolver.

## Review of plan

Approved. Answers to the two questions and two notes.

1. Raw install output. Yes: an optional diagnostic callback inside `core/pi`, wired by `main` to the debug log, is the right channel. Nothing raw goes into `EngineStatus` or any HTTP response. If the debug log is off, the raw text is dropped.

2. Replacing the runtime folder. Yes: a short-lived sibling backup is acceptable. Name it so it is plainly temporary (for example `.runtime-old`), restore it when the swap fails, and remove any stale one at the start of the next install. The steady-state layout stays `runtime`, `agent` and `.installing`.

3. Removing `NODE_TLS_REJECT_UNAUTHORIZED` from the install's environment is right, so a value the user has set cannot switch certificate checks off for the download.

4. The install can take a minute or more on a slow link. Give the install command a generous time limit (ten minutes) after which it is stopped and the status becomes `failed` with a plain message; do not block the HTTP handler while it runs.

## Result

Command: `cargo test --workspace --no-fail-fast`

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.28s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.14s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.59s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.51s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.21s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.93s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.68s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 47 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 18.91s
test result: ok. 43 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.42s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.43s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 19.34s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

There was no `FAILED` line. The command exited 0.

## Handover

- Done: engine-neutral contracts, portable install/staging/rollback/verification/removal, Node and launch resolution, secure installer environment and diagnostic sanitization, asynchronous one-at-a-time administration, all three authenticated HTTP routes, runtime integration for local cards/User Chat/device checks, no-engine startup and Windows script wording.
- Left: none for this brief. No test or flow file was changed.
- Surprised by: the existing `RuntimeOptions::with_pi(Vec<String>)` ambiguity was the main integration hazard; the real program now uses an empty vector to mean no human override, while tests and existing explicit commands keep their old non-empty meaning.
- Default commands on Windows are `node` and `npm.cmd`; on Linux they are `node` and `npm`. The install command is passed as an argument vector to Rust `Command`, so `npm.cmd` is not assembled through a quoted shell string.
- Folder layout is `<root>/engine/.installing/`, `<root>/engine/runtime/`, `<root>/engine/agent/`, plus a short-lived rollback sibling `<root>/engine/.runtime-old/` during replacement. Removal preserves `agent/`.
- A human must have Node.js 22.19+ and npm installed to download the portable engine. They do not need an engine installed for `aic-server` to start; a local card without a portable copy still needs either a human-configured command or a PATH engine.
