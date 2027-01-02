# Flow: server-api

**Purpose:** Give the UI, the command line and any other tool one HTTP and WebSocket API over the card runtime, the store and git.
**Starts at:** The program `aic-server`, or `serve` called by a test.
**Ends with:** JSON answers, a live event stream, and the built UI served as files.
**Model:** mai-code-2

Code: `core/server/src/http.rs` (routes) and `core/server/src/main.rs` (the program). This is the only place that wires the engine, device, store and git packages together.

Every route under `/api` needs the access token, as `Authorization: Bearer <token>` or `?token=<token>`. Errors are `{"error": "<text>"}` with status 400 (bad input), 401 (no or wrong token), 404 (not found), 409 (cannot be done now: a name taken, a limit reached, nothing to commit, no remote, a card running) or 500.

| Route | Does |
|---|---|
| `GET /api/health` | `{"ok": true}` |
| `GET /api/server` | `{"lan": bool, "port": n, "local_url": "...", "lan_urls": ["..."]}`: whether other devices on the network can reach the server, and the addresses to open. The addresses do not carry the token. |
| `PUT /api/server` | Body `{"lan": bool}`. Switches network access on or off at once and remembers it for the next start. Returns the same shape as `GET`. |
| `GET /api/limits/recommended` | `{"max_cards", "max_running"}` for this device |
| `GET /api/system/resources` | Machine totals on Windows and Linux: `{"cpu_percent", "ram_used_bytes", "ram_total_bytes", "disk_used_bytes", "disk_total_bytes", "net_rx_bytes_per_sec", "net_tx_bytes_per_sec"}`. It uses persistent `System` + `Networks` samplers; it is separate from Running's per-process aggregation. |
| `GET /api/running[?metrics=true]` | Machine-wide `RunningSnapshot` for Shells, Background, Engines and the last 100 finished commands. The default poll is structural; `metrics=true` refreshes per-process CPU and memory only for the open page. Exact shape and bounds are in [running-view](./running-view.md), step 3. |
| `POST /api/running/processes/{id}/stop` | No body. Rescans one Grid-tracked Background root and its tracked descendants, then stops every still-matching process. Exited members and reused PIDs are skipped. Returns 204; an unknown ID returns 404; inability to end a matching process returns 500 with the remaining count. A raw PID is never accepted. |
| `GET /api/engine` | `{"state":"missing\|installing\|ready\|outdated\|failed","required_version":"...","installed_version":"...|null","node":{"ok":bool,"version":"...|null","minimum":"22.19.0","error":"...|null"},"error":"...|null"}`. No install is started. See [engine-install](./engine-install.md). |
| `POST /api/engine/install` | No body. Starts one explicit portable-engine install and returns the same status with 202. 409 while an install or removal is already running. |
| `DELETE /api/engine` | No body. Removes the portable runtime but keeps its isolated agent folder and saved provider sign-ins. 204. 409 while an install is running or any local card's agent is running. |
| `GET /api/providers` | `[{"kind":"builtin\|gateway","id":"opaque id","name":"display name","address":"http(s)://..."|null,"signed_in":bool,"model_count":n|null}, ...]`. No token or credential detail is returned. See [provider-login](./provider-login.md). |
| `GET /api/prompts` | The global prompt catalog. See [prompts](./prompts.md), step 6. |
| `PUT /api/prompts/{key}`, `DELETE /api/prompts/{key}` | Save or reset one global editable section. |
| `GET /api/projects/{p}/prompts` | The prompt catalog resolved for project `p`. |
| `PUT /api/projects/{p}/prompts/{key}`, `DELETE /api/projects/{p}/prompts/{key}` | Save or reset one project editable section. |
| `PUT /api/providers/{id}/credential` | Body `{"token":"..."}`. Saves or replaces that provider's token. Returns `{"id","name","signed_in":true}`. 400 for an empty token, 404 for an unknown provider and 409 when the portable engine is not installed. |
| `DELETE /api/providers/{id}/credential` | No body. Removes one provider token and returns 204. 404 for an unknown provider. A missing credential is already removed. |
| `POST /api/providers/gateways` | Body `{"name":"display name","address":"http(s)://host/v1","token":"..."}`. Fetches one model list, creates one gateway and returns `201 {"kind":"gateway","id":"opaque id","name","address","signed_in":true,"model_count":n}`. |
| `PUT /api/providers/gateways/{id}` | Body `{"name":"display name","address":"http(s)://host/v1","token":"..."}`. Edits the name/address/credential, refetches models and returns the same gateway shape. 404 for an unknown gateway. |
| `POST /api/providers/gateways/{id}/refresh` | No body. Re-fetches models with the stored token and returns the gateway shape. 404 for an unknown gateway; 409 when no stored credential exists. |
| `DELETE /api/providers/gateways/{id}` | No body. Removes the custom provider from `models.json` and its auth entry. 204. 404 for an unknown gateway. |
| `GET /api/fs?path=` | `{"path", "parent", "dirs": [names]}`; the home folder when no path is given |
| `GET /api/projects` | `[{"id","name","group","running","cards":[{"id","name","parent","model","state"}]}]` |
| `POST /api/projects` | Body `{"name","group"?,"working_dir"?,"git"?,"remote"?}`. Creates a project; `git` (default true) runs `git init`; `remote` sets the address. Returns the project. |
| `POST /api/projects/import` | Body `{"path"}` or `{"url","dest"?}`. See step 4. Returns the project. |
| `GET /api/projects/{p}` | `{"project", "status": {card: CardStatus}, "assignments": [...]}` |
| `PATCH /api/projects/{p}` | Any of `name`, `group`, `working_dir`, `remote`, `lead_can_add_cards`, `limits`. Returns the project. |
| `DELETE /api/projects/{p}` | Aborts the project's active User Chat turns and waits for in-flight turn handlers, stops every card, then deletes the whole project folder through the store. Irreversible; the working folder is untouched. No body. 204; 404 for an unknown project; 409 when a User Chat turn will not stop within 20 s; 500 when the folder cannot be removed. See step 11. |
| `PUT /api/projects/{p}/devices/{d}` | Body `{"host", "os", "engine_command"?}`. Adds the device `d`, or replaces it. `os` is `linux` or `windows`. Returns the project. 400 for an ID that is empty, is `local`, or has characters other than letters, digits, `-` and `_`; for a host that is empty or starts with `-`; or for an unknown `os`. |
| `DELETE /api/projects/{p}/devices/{d}` | Removes the device. 204. 409 while a card is set to it. |
| `POST /api/projects/{p}/devices/{d}/check` | Checks that the engine answers on the device; `d` may be `local`. Returns `{"ok", "engine", "error"}`. |
| `POST /api/projects/{p}/cards` | Body `{"name","kind":"ai"\|"runner","model"?,"tools"?,"parent"?,"device"?,"thinking"?}`. Omitted `kind` is `ai`. Returns the card; runner rejects model/tools/thinking. |
| `PATCH /api/projects/{p}/cards/{c}` | Any of `name`, `model`, `tools`, `parent`, `working_dir`, `device`. Returns the card. A `device` must be `local` or one of the project's devices (404 otherwise). Changing the device stops the card's agent first; it starts on the new device with the next message. For compatibility, a legacy `replace_system_prompt` field is accepted and ignored. |
| `PUT .../cards/{c}/thinking` | Body `{"thinking": "off"|"minimal"|"low"|"medium"|"high"|"xhigh"|"max"|null}`. Sets the card's reasoning effort; null returns to the engine's default. Unknown words are 400. Returns `{"ok": true}`. |
| `DELETE /api/projects/{p}/cards/{c}` | Stops the card and removes it. 204. Refused with 409 for the only card, a parent, unfinished targeted tasks, or a waiting task's required session. |
| `GET\|POST /api/projects/{p}/task-groups` and `GET /api/projects/{p}/task-groups/{g}` | Task group shapes, listing, archive and restore from [task queue](./task-queue.md). |
| `GET\|POST /api/projects/{p}/tasks`, `GET\|PATCH /api/projects/{p}/tasks/{t}` | Exact task create/edit shapes, `source:"page"\|"cli"\|"ai"`, and stable task JSON from [task queue](./task-queue.md). |
| `POST /api/projects/{p}/tasks/{t}/{cancel,done,retry,skip}` | Applies transitions. Done on running work is 409. Stop/cancel gives failed with `stopped by you`. |
| `GET /api/projects/{p}/questions`, `GET /api/projects/{p}/questions/{q}`, `POST /api/projects/{p}/questions/{q}/answer` | Durable question and answer shapes from [question cards](./question-cards.md). |
| `POST .../cards/{c}/start`, `/stop`, `/abort`, `/new-session` | Returns the card's status. `/new-session` clears the chat session while keeping notes, plan and scripts on disk. |
| `POST /api/projects/{p}/reset-status` | Clears stopped/failed/aborted task status (`detail`, `last_error`, `last_reply`, `action`) on non-running cards and clears stale open assignments without touching chat history or files. Returns `{"ok": true, "cards": [ids]}`. |
| `POST /api/projects/{p}/reset-chats` | Resets every card's chat session in the project (`new_session`), keeping notes, plan and scripts on disk. Returns `{"ok": true, "cards": [ids]}`. |
| `POST .../cards/{c}/message` | Body `{"text"}`. 202 once the message is accepted. |
| `GET .../cards/{c}/status` | CardStatus |
| `GET .../cards/{c}/events?since=n[&include_deltas=true|false][&limit=m]` | The logged events after number `n`. `include_deltas` defaults to `true`; when `false`, `thinking_delta` and `text_delta` events are omitted. `limit` caps the returned tail so closed cards stay fast to load. |
| `GET /api/approvals` | Lists pending human-in-the-loop approvals across all projects (see [approvals](./approvals.md)). |
| `POST /api/approvals/{id}/decide` | Body `{"decision":"allow"|"allow_similar"|"reject","reason"?}`. Resolves a pending approval. |
| `PUT /api/settings/approval-mode` | Body `{"mode":"auto"|"assisted"|"manual"}`. Sets global approval mode. |
| `GET /api/projects/{p}/memory` | Returns shared project `memory.md` (`{"text"}`). |
| `POST /api/projects/{p}/memory/promote` | Body `{"text","target":"project"|"card","card"?}`. Appends curated snippet to shared memory or card notes. |
| `GET /api/projects/{p}/resources/{id}` | Streams image/audio/video artifact with safe path validation (see [resources](./resources.md)). |
| `GET /api/projects/{p}/media[?dir=PATH]` | Lists image, audio, video, PDF, HTML (`html`, `htm`), and text (`md`, `txt`, `json`, `csv`, `log`, `xml`) files in `dir` (defaults to saved `media_dir`, else `working_dir`/`work/`). |
| `PUT /api/projects/{p}/media-dir` | Body `{"dir": "PATH"|null}`. Saves the project's Media Viewer folder path in `project.json` so CLI, AI cards, and UI stay in sync. |
| `GET /api/projects/{p}/media/file?path=PATH` | Streams a media file with proper MIME type (rejects unsupported extensions with 400). |
| `POST /api/projects/{p}/media/file` | Body `{"name", "content", "dir"?}`. Writes a supported media/HTML/text file into the project's media folder so AI cards and tools can publish outputs directly. |
| `DELETE /api/projects/{p}/media/file?path=PATH` | Deletes a media file inside the project's allowed folders (204). |
| `POST /api/projects/{p}/cards/{c}/attachments` | Body `{"name", "content_base64"}`. Saves uploaded file (up to 20 MB) into `work/attachments/` and returns `{name, path, mime, size_bytes}`. |
| `GET /api/templates`, `POST /api/templates` | Lists or saves reusable `Main + workers + prompts + dependency edges` workflow templates. |
| `POST /api/projects/{p}/clone-template` | Imports a project from an existing project *without* chat/context history (keeps workers, refined prompts, and flow graph). |
| `PUT /api/projects/{p}/cards/{c}/position` | Body `{"x": number, "y": number}`. Persists canvas coordinates for free/auto-arranged layout. |
| `GET .../cards/{c}/files/{name}` | `{"text"}` for `prompt`, `notes`, `notes-detail` or `plan` |
| `PUT .../cards/{c}/files/prompt` | Body `{"text"}`. Only the prompt can be written. |
| `GET .../cards/{c}/system-prompt` | `{"text"}`: the whole Grid-owned prompt appended to the engine's own prompt; the engine's own text cannot be shown |
| `GET .../cards/{c}/plan` | `{"text", "items"}` |
| `GET .../cards/{c}/scripts` | The card's scripts, read from the card's device |
| `GET .../cards/{c}/models` | The models the card's engine reports |
| `PUT .../cards/{c}/model` | Body `{"provider","id"}` |
| `GET /api/projects/{p}/git` | `{"available", "is_repo", "branch", "remote", "changed", "ahead", "behind"}` |
| `POST /api/projects/{p}/git/{init,commit,push,fetch,pull}` | `commit` takes `{"message"}` and returns `{"hash"}`; the others return the git status. |
| `GET /api/ws` | WebSocket. Sends every logged event of every card as `{"project","card","seq","at_ms","event"}`. |
| anything else | A file from the UI folder, or its `index.html`. No token needed. |

## Steps

1. **Start** — `core/server/src/http.rs` (`serve`), exported through `core/server/src/lib.rs`, which only declares the modules and re-exports their public names
   - In: the runtime, an address, and optionally a token, a UI folder and an info folder.
   - Does: listens on the address. When no token is given, makes one from 32 bytes of the system's random source, written as 64 hex characters. When an info folder is given, writes `server.json` there as `{"url": "http://<address>", "token": "<token>"}`, readable by the owner only on Linux.
   - Out: a handle with the real address and the token.
   - Fails: an error text when the address cannot be used.

2. **Check the token and answer** — `core/server/src/http.rs` (`router`, the route handlers)
   - In: one authenticated API request.
   - Does: refuses `/api` calls without the right token, then carries out the route in the table through the runtime, the store or git. A route that needs no input (`start`, `stop`, `abort`, engine install/remove and the git routes other than `commit`) accepts a request with no body and no content type.
   - The prompt routes validate through [prompts](./prompts.md), step 6. The thinking route checks its level through the [card runtime](./card-runtime.md), step 7. Store and runtime errors keep the normal JSON error shape and statuses.
   - Running snapshot and opaque stop routes call [running-view](./running-view.md). Shell updates use the existing WebSocket; there is no second running stream.
   - Task routes call the task runtime. `source` is stored metadata, not an authentication claim: page, CLI and AI callers all hold the same token. The server resolves card names to IDs before the store sees a task.
   - Not found is 404; a taken name, reached limit or card in use is 409; bad input is 400. The provider save handler never logs or returns the body.
   - Gateway bodies are accepted only for their named routes. Their `address` is trimmed and validated as HTTP or HTTPS without embedded credentials; only name, address and model count are returned. Gateway 401/403 is 400 with the gateway's refusal text after token redaction.
   - Out: the route's JSON, stream or empty answer.
   - Fails: authentication, validation, store, runtime and gateway errors use `{"error":"..."}` at the status in the table.

3. **Git routes** — `core/server/src/http.rs` (`git_*`)
   - Does: acts on the project's own folder through [project-git](./project-git.md). Before a commit it brings home the notes and plans of cards on other devices (`Runtime::sync_remote_files`); when a device cannot be reached the commit still goes ahead and the answer carries a `warnings` list saying which files may be out of date. Setting `remote` on a project that is a repo also sets git's `origin`. `pull` is refused with 409 while any card of the project has an agent running. `NothingToCommit`, `NoRemote` and `NotARepo` are 409; other git failures are 400 with git's message.

4. **Import** — `core/server/src/http.rs` (`import_project`)
   - In: a local folder path, or a git address.
   - Does: a folder holding a `project.json` is imported through the store. Any other folder becomes the working folder of a new project named after the folder, with the folder name as its group. A git address is cloned first: into the projects folder under the project's ID when the clone holds a `project.json` (so the project keeps its git history and remote), otherwise into `dest`, or `<root>/repos/<name>` when no `dest` is given, and then treated as an ordinary folder.
   - Fails: 404 when the path does not exist; 409 when the name is taken; 400 with git's message when the clone fails.

5. **Network access** — `core/server/src/http.rs` (`server_info`, `set_lan`), `core/server/src/main.rs`
   - In: the `--lan` option when the program starts, the setting remembered from last time, or the switch in the page.
   - Does: with network access off, the server listens on `127.0.0.1` only. With it on, it also listens on each IPv4 network address the device has at that moment, on the same port, so a browser on another device of the same network can open `http://<this device's address>:<port>/?token=<token>`. The token is still required for every call. Switching it from the page takes effect at once and does not disturb pages that are already open: the listener on `127.0.0.1` stays as it is, and only the network listeners are added or closed. The choice is saved in `server-settings.json` in the store's root and used at the next start; `--lan` or `--no-lan` on the command line wins for that run and is saved too.
   - `lan_urls` lists `http://<address>:<port>` for each address being listened on; loopback and link-local addresses of the device are left out. It is empty while network access is off. An address the device gets later (a new network) is picked up the next time the option is switched on or the server starts.
   - Fails: 409 when none of the network addresses can be listened on (for example the port is taken there); network access then stays off.

6. **Live events** — `core/server/src/http.rs` (`ws`)
   - Does: sends each event from `Runtime::subscribe` as one JSON text message. A page that reconnects reads what it missed with the `events?since=` route.

7. **The program** — `core/server/src/main.rs` (`main`, `server`, `check`, `print_help`)
   - In: `aic-server [--port N] [--root DIR] [--ui DIR] [--lan | --no-lan] [--debug-dir DIR] [--engine-command CMD...] [--engine-install-command CMD...]`, or `aic-server check ...`.
   - `--debug-dir DIR` switches debug mode on: a [debug log](./debug-log.md) for this run is started under `DIR`, repeated on the console, and the program says on stderr which folder it writes to.
   - Does: builds the store (root from `--root`, else the default) and the engine-neutral runtime, registers the concrete engine and administration implementation, serves on `127.0.0.1`, and also on the device's network addresses when network access is on (port 8790 unless given), writes `server.json` in the root, prints the address with the token, and with network access on also prints each network address and a warning that the connection is not encrypted, and stops every card on Ctrl+C.
   - Shutdown asks no question. Each engine gets its normal grace; a timed-out forced stop ends its full tree. Then the server prints surviving tracked Background roots, closes and exits.
   - Engine command resolution for a local card is: a human `--engine-command`, then an installed portable engine, then the command on PATH. `--engine-install-command` replaces the package command used by the install job, so a test uses a stand-in and no network. Startup reads neither a provider token nor the install network and starts no install.
   - `aic-server check [--engine-command CMD...] [--model M] [--out FILE]` starts the engine directly, sends one short prompt, writes every raw record it receives to the file (`engine-check.jsonl` by default), one per line, and exits 0 when the run settled. It exists so a first run against real Pi can be compared with what the fake Pi sends.
   - The check command uses the same local resolution, agent directory and install command wording as normal startup. It is not a command for installing or signing in.
   - `aic-server --help` (or `-h`) prints every option, the default port, the `check` command and `--out FILE` with `engine-check.jsonl` as its default, and exits 0. User-visible help and messages call it the "engine" or "agent engine". An option it does not know is a message pointing to `--help` and exit code 2.
   - Fails: a message and exit code 1 when the port is taken or the engine does not start. Server startup still succeeds when no engine is installed, so the page can offer Download engine.

8. **Write the debug log** — `core/server/src/http.rs`; the log is the runtime's (`Runtime::debug`), a [debug log](./debug-log.md)
   - Does: in debug mode, hides the access token in the log before anything else, then writes the entries in the table. With debug mode off it writes nothing. What the cards do is logged by the [card runtime](./card-runtime.md), step 14.

   | Event | Level | When | `data` |
   |---|---|---|---|
   | `server.start` | info | The server is listening | `addr`, `lan`, `lan_urls`, `ui_dir` |
   | `server.lan` | info | Network access is switched on or off | `lan`, `lan_urls` |
   | `server.stop` | info | The server is shutting down | |
   | `http.request` | error for 500 and above; warn for 400 and above; info for other calls that change something; debug for a `GET` | An `/api` call was answered | `method`, `path`, `status`, `ms`, and `error` (the answer's error text) for 400 and above |
   | `http.ws_open`, `http.ws_close` | debug | A page connects to or leaves the live events | |
   | `git.action` | info; warn when it failed | A git route ran | `action`, `error` |

   - `path` is the address without what follows `?`. When the address names a project, or a project and a card, the entry carries them as `project` and `card`. Calls for the page's own files are not logged.
   - Process-attachment failure is logged without command output. Running command and output tails are not copied into this log.

9. **Scripts for Windows** — `build.bat`, `run.bat`, `run-debug.bat`, `clean.bat`, in the repo's root
   - `run-debug.bat [demo] [options of aic-server]` is `run.bat` with `--debug-dir` set to the folder `logs` beside the script.
   - `build.bat` builds the core (`cargo build --release`) and the page (`npm install`, `npm run build` in `ui`). It adds Node.js from its usual folder when it is not on the PATH, and refuses while `aic-server` is running, because the program file is then locked.
   - `run.bat [demo] [check] [options of aic-server]` starts the built program with the built page. It passes an explicit command only for `demo` or a human `--engine-command`; otherwise the server applies the normal resolution. It no longer refuses to open the page when no PATH engine is present. `demo` keeps its projects in `%TEMP%\aic-demo`, so they never mix with real ones. An `--engine-command`, `--engine-install-command` or `--root` given by the human wins. `run.bat check --model NAME` runs the first-run check with the same command resolution.
   - `clean.bat` removes `target`, `ui\node_modules` and `ui\dist`, which `build.bat` makes again. It refuses while `aic-server` is running.
   - All messages say "engine" or "agent engine"; they do not name the concrete package. Fails: each says what is missing (Rust, Node.js 22.19+, the agent engine, or the build) and exits 1.
   - These were written by the lead agent, not a sub-agent, and have no automated tests; they were run by hand on 2026-12-19.

10. **Use the engine name only inside its package** — `core/pi/src/engine.rs`, `core/pi/src/error.rs`, `core/pi/src/launch.rs`, `core/pi/src/session.rs`, `core/pi/src/translate.rs`, `core/pi/src/bin/fake-pi.rs`, `core/cli/src/main.rs`, `README.md`, `skills/aic/SKILL.md`
   - Does: keeps provider and model error text word for word, so the page still shows the provider's own explanation. In the engine's own notices and other errors, only the engine's and package's name is replaced by "the engine"; the rest stays unchanged. Engine package names, commands and raw records remain in the debug log.
   - Does: `README.md` explains the local download, Node.js prerequisite, token sign-in and remote setup without naming the package. `skills/aic/SKILL.md` remains engine-neutral when it describes `aic` output.
   - Out: no concrete engine name from the page, `aic-server`, `aic`, the Windows scripts or the two user-facing documents.
   - Fails: a raw internal record is not sent to normal UI or CLI output. Its original text is available in the debug log, while the visible error keeps all useful wording except the engine's own name.

11. **Delete a project** — `core/server/src/http.rs` (`delete_project`), `core/server/src/runtime.rs` (`abort_project_chats`, `begin_chat_turn`, `chat_turns_in_flight`, `ChatTurnGuard`)
    - In: `DELETE /api/projects/{p}`, no body.
    - Does: loads the project so an unknown ID is 404 before anything is touched. A User Chat turn handler begins with a `ChatTurnGuard` from `begin_chat_turn` — both message routes take one, the streaming route moves it into its task — and holds it until the turn's result is saved, so a turn counts as in flight from before its engine starts. The route then aborts registered turns with `abort_project_chats`, which scans `active_chats` by project because the map is private, and loops until `chat_turns_in_flight` reaches zero, aborting again on every pass so a turn that registers after the first abort is caught. It stops every card with the runtime's existing `stop_project`, then removes the whole project folder through [project-store](./project-store.md), step 10. Nothing else on disk is touched: the working folder, an external media folder, git remotes and card folders on remote devices stay.
    - Out: 204.
    - Fails: 404 for an unknown project; 409 when a turn handler is still in flight after 20 s; 500 when the folder cannot be removed — a sharing violation then means something outside the tracked turns holds a file. The route takes no confirmation body: the access token guards it and the confirmation is the page's (see [ui](./ui.md), step 6). An aborted turn's later write to the deleted folder fails and the turn reports its error. A turn that starts after the last in-flight check can still touch the folder; the page closes the project before the human can send there, so this race is not reachable from the page.

## Tests

- `core/server/tests/http.rs`: the token; UI files; projects, cards and legacy prompt PATCH; prompt catalogs and mutations from [prompts](./prompts.md); chat, thinking levels, files, models, providers and custom gateways (create, edit, refresh and remove through a local stand-in), portable-engine status/install/remove with a stand-in command, git, import and folder listing over HTTP; live events over WebSocket; the exact all-project Running shape, structural versus `metrics=true` sampling, `tracking` and child counts, opaque Background tree stops where exited/reused members are skipped, unknown ID 404 and remaining-member 500; `server.json`; switching network access on and off, its addresses, and that it is remembered; the `check` command against the fake engine; gateway and provider secrets absent from responses, project files and logs; in debug mode, requests logged with their status, failures in the error file, no command output from Running, and the server token in no file; and the program started with `--debug-dir`.
- `core/server/tests/http.rs`: task/group/question routes, exact source values, manual-done 409 while running, stop as `stopped by you`, question closure without an answer, stale attempts, and card-removal refusal with blocking task IDs.
- `core/cli/tests/help.rs`: `aic --help` and normal errors use "engine" or "agent engine" and no concrete engine name.
- `core/server/tests/http.rs`: project delete stops a running card and aborts an active User Chat turn before removal, returns 204, removes the project folder, 404s an unknown project, and leaves the working folder and files outside it untouched.
- `core/server/tests/runtime.rs`: `abort_project_chats` settles every active turn of a project, returns how many were active, and returns 0 when none are.

## Decisions

- 2026-12-19 [replaced] The server listens on `127.0.0.1` only. Anyone who reaches it can run commands through the agents; SSH port forwarding is how another device reaches it.
- 2026-12-19 [must] The server listens on `127.0.0.1` only unless the human switches network access on, with `--lan` or from the page. It is off in a new install. The human asked for the option so the page can be opened from another device on the same network without SSH.
- 2026-12-19 [active] Network access is plain HTTP. The token and every chat cross the network unencrypted, so anyone who can watch that network can take the token and run commands on the device through the agents. The page and the program both say so where the option is switched on. HTTPS is not built.
- 2026-12-19 [active] The default port is 8790, changed from 8787 at the human's request. `--port` still overrides it.
- 2026-12-19 [must] Addresses returned by the API never include the token. The page adds its own token when it shows an address to copy.
- 2026-12-19 [must] The token comes from the system's random source, never from the time or the process ID. It is the only thing between a local program and the agents' shells.
- 2026-12-19 [active] The UI is served without a token so the page can load; it reads the token from its address (`?token=`) and uses it for every API call.
- 2026-12-19 [replaced] Only the prompt file can be written through the API. Notes and plans belong to the agent, so there is one writer per file. The wording is replaced below because the new provider-credential route writes an auth entry outside the project; card-file rules are unchanged.
- 2027-01-01 [active] The prompt is still the only card file writable through the API. The separate provider-credential routes write only to the portable engine's private auth file.
- 2027-01-01 [active] A local engine command is resolved in this order: human override, installed portable copy, then PATH. Cards on another device are unchanged and never use the core device's portable copy.
- 2027-01-01 [must] No route read or server start downloads an engine. Downloading starts only when the human calls the explicit install route from the page.
- 2027-01-01 [must] A provider token is write-only at the API boundary. Responses report sign-in state only, and the route never returns, logs or emits it.
- 2027-01-01 [must] Package-specific words are absent from the page and from the user-visible output and help of `aic-server`, `aic`, and the Windows scripts.
- 2027-01-01 [must] Custom-gateway HTTP and the `models.json` shape stay inside `core/pi`. The API exposes only opaque provider state, address and model count, never the gateway token.
- 2027-01-01 [active] The check command's default output file is `engine-check.jsonl`, renamed from `pi-check.jsonl` because the old name was user-visible. `--out FILE` still overrides it.
- 2027-01-01 [must] Prompt routes own prompt catalog and override writes. A legacy `replace_system_prompt` PATCH member is accepted but ignored.
- 2027-01-01 [must] Running is snapshot plus existing WebSocket events. Process stop accepts only an opaque registry ID and never a caller-supplied PID.
- 2027-01-01 [replaced] A reused tracked process identity made Background stop fail with 409.
- 2027-01-01 [must] Background stop skips gone and reused members, stops all still-matching members, and returns 500 only when matching members remain after the stop.
- 2027-01-01 [must] Task routes are the only task writer. `source` is diagnostic provenance, not a security boundary, because every caller holds the same token.
- 2027-01-02 [active] Project delete stops running cards and aborts active User Chat turns before removing the folder, like card delete stops its card. The route takes no confirmation body: the access token already guards it, and the typed confirmation belongs to the page.
- 2027-01-02 [active] The human directed that the lead agent write the project-delete steps of this flow itself, because the MAI Code models named in this file's header are not configured on this machine. This applies to the project-delete steps only.
