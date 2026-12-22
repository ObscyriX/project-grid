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
| `GET /api/system/resources` | Cross-platform (Windows & Linux) snapshot of this machine: `{"cpu_percent", "ram_used_bytes", "ram_total_bytes", "disk_used_bytes", "disk_total_bytes", "net_rx_bytes_per_sec", "net_tx_bytes_per_sec"}`. Uses a persistent `System` + `Networks` sampler on server state so CPU % reflects real delta usage rather than a single cold sample (100%). |
| `GET /api/fs?path=` | `{"path", "parent", "dirs": [names]}`; the home folder when no path is given |
| `GET /api/projects` | `[{"id","name","group","running","cards":[{"id","name","parent","model","state"}]}]` |
| `POST /api/projects` | Body `{"name","group"?,"working_dir"?,"git"?,"remote"?}`. Creates a project; `git` (default true) runs `git init`; `remote` sets the address. Returns the project. |
| `POST /api/projects/import` | Body `{"path"}` or `{"url","dest"?}`. See step 4. Returns the project. |
| `GET /api/projects/{p}` | `{"project", "status": {card: CardStatus}, "assignments": [...]}` |
| `PATCH /api/projects/{p}` | Any of `name`, `group`, `working_dir`, `remote`, `lead_can_add_cards`, `limits`. Returns the project. |
| `PUT /api/projects/{p}/devices/{d}` | Body `{"host", "os", "engine_command"?}`. Adds the device `d`, or replaces it. `os` is `linux` or `windows`. Returns the project. 400 for an ID that is empty, is `local`, or has characters other than letters, digits, `-` and `_`; for a host that is empty or starts with `-`; or for an unknown `os`. |
| `DELETE /api/projects/{p}/devices/{d}` | Removes the device. 204. 409 while a card is set to it. |
| `POST /api/projects/{p}/devices/{d}/check` | Checks that the engine answers on the device; `d` may be `local`. Returns `{"ok", "engine", "error"}`. |
| `POST /api/projects/{p}/cards` | Body `{"name","model"?,"tools"?,"parent"?,"device"?,"thinking"?}`. Returns the card. The device follows the same rule as in `PATCH`. `thinking` is one of `off`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max` (anything else is 400); omitted or null is the engine's default. |
| `PATCH /api/projects/{p}/cards/{c}` | Any of `name`, `model`, `tools`, `parent`, `working_dir`, `device`, `replace_system_prompt`. Returns the card. A `device` must be `local` or one of the project's devices (404 otherwise). Changing the device stops the card's agent first; it starts on the new device with the next message. |
| `PUT .../cards/{c}/thinking` | Body `{"thinking": "off"|"minimal"|"low"|"medium"|"high"|"xhigh"|"max"|null}`. Sets the card's reasoning effort; null returns to the engine's default. Unknown words are 400. Returns `{"ok": true}`. |
| `DELETE /api/projects/{p}/cards/{c}` | Stops the card and removes it. 204. Refused with 409 for the project's only card and for a card that has workers. |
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
| `GET .../cards/{c}/system-prompt` | `{"text"}`: the whole prompt the agent is given |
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
   - Does: refuses `/api` calls without the right token, then carries out the route in the table through the runtime, the store or git. A route that needs no input (`start`, `stop`, `abort`, and the git routes other than `commit`) accepts a request with no body and no content type. The thinking route checks the level and goes through the [card runtime](./card-runtime.md) step 7, so a running agent switches at once. Store and runtime errors map to the statuses above: not found to 404; a taken name, a reached limit or a card in use to 409; invalid input to 400.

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

7. **The program** — `core/server/src/main.rs` (`main`)
   - In: `aic-server [--port N] [--root DIR] [--ui DIR] [--lan | --no-lan] [--debug-dir DIR] [--engine-command CMD...]`, or `aic-server check ...`.
   - `--debug-dir DIR` switches debug mode on: a [debug log](./debug-log.md) for this run is started under `DIR`, repeated on the console, and the program says on stderr which folder it writes to.
   - Does: builds the store (root from `--root`, else the default) and the runtime with the Pi engine, serves on `127.0.0.1`, and also on the device's network addresses when network access is on (port 8790 unless given), writes `server.json` in the root, prints the address with the token, and with network access on also prints each network address and a warning that the connection is not encrypted, and stops every card on Ctrl+C. `--engine-command` replaces `pi`, which is how the fake Pi is used for a demo.
   - `aic-server check [--engine-command CMD...] [--model M] [--out FILE]` starts the engine directly, sends one short prompt, writes every raw record it receives to the file (`pi-check.jsonl` by default), one per line, and exits 0 when the run settled. It exists so a first run against real Pi can be compared with what the fake Pi sends.
   - `aic-server --help` (or `-h`) prints every option, the default port and the `check` command, and exits 0. An option it does not know is a message pointing to `--help` and exit code 2.
   - Fails: a message and exit code 1 when the port is taken or the engine does not start.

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

9. **Scripts for Windows** — `build.bat`, `run.bat`, `run-debug.bat`, `clean.bat`, in the repo's root
   - `run-debug.bat [demo] [options of aic-server]` is `run.bat` with `--debug-dir` set to the folder `logs` beside the script.
   - `build.bat` builds the core (`cargo build --release`) and the page (`npm install`, `npm run build` in `ui`). It adds Node.js from its usual folder when it is not on the PATH, and refuses while `aic-server` is running, because the program file is then locked.
   - `run.bat [demo] [check] [options of aic-server]` starts the built program with the built page. It picks the engine command itself: nothing extra when `pi.exe` is on the PATH, `cmd /c pi` when Pi is a `.cmd` file, and the stand-in for Pi with `demo`. `demo` also keeps its projects in `%TEMP%\aic-demo`, so they never mix with real ones. An `--engine-command` or `--root` given by the human wins. `run.bat check --model NAME` runs the first-run check with the same engine command.
   - `clean.bat` removes `target`, `ui\node_modules` and `ui\dist`, which `build.bat` makes again. It refuses while `aic-server` is running.
   - Fails: each says what is missing (Rust, Node.js, Pi, or the build) and exits 1.
   - These were written by the lead agent, not a sub-agent, and have no automated tests; they were run by hand on 2026-12-19.

## Tests

- `core/server/tests/http.rs`: the token; the UI files; projects, cards, chat, thinking levels, files, models, git, import and folder listing over HTTP; live events over WebSocket; `server.json`; switching network access on and off, its addresses, and that it is remembered; the `check` command against the fake Pi; in debug mode, requests logged with their status, failures in the error file, and the token in no file; and the program started with `--debug-dir`.

## Decisions

- 2026-12-19 [replaced] The server listens on `127.0.0.1` only. Anyone who reaches it can run commands through the agents; SSH port forwarding is how another device reaches it.
- 2026-12-19 [must] The server listens on `127.0.0.1` only unless the human switches network access on, with `--lan` or from the page. It is off in a new install. The human asked for the option so the page can be opened from another device on the same network without SSH.
- 2026-12-19 [active] Network access is plain HTTP. The token and every chat cross the network unencrypted, so anyone who can watch that network can take the token and run commands on the device through the agents. The page and the program both say so where the option is switched on. HTTPS is not built.
- 2026-12-19 [active] The default port is 8790, changed from 8787 at the human's request. `--port` still overrides it.
- 2026-12-19 [must] Addresses returned by the API never include the token. The page adds its own token when it shows an address to copy.
- 2026-12-19 [must] The token comes from the system's random source, never from the time or the process ID. It is the only thing between a local program and the agents' shells.
- 2026-12-19 [active] The UI is served without a token so the page can load; it reads the token from its address (`?token=`) and uses it for every API call.
- 2026-12-19 [active] Only the prompt file can be written through the API. Notes and plans belong to the agent, so there is one writer per file.
