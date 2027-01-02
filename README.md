# Grid

Grid is a local web app for running AI agents as cards. Each card has its own chat, model, system prompt, notes and plan. A lead card can give work to worker cards and receive their reports.

Grid has three useful entry points:

- the page, for projects, cards, User Chat and Tasks;
- `aic-server`, for the server behind the page;
- `aic`, for a script or another agent that drives a running server.

Read [How it works](context/how-it-works.md) for a plain-language tour and [Using Grid](context/using-grid.md) for practical advice. [The plan](context/plan.md) records the decisions and what has not yet been verified.

## What you need

- Rust, to build the server and command line.
- Node.js 22.19 or newer and npm, to build the page and to download the optional portable agent engine.
- Git, only if you want Grid's commit, push, fetch and pull actions.
- An agent engine for each device where cards run. Locally you may use an engine already installed on PATH, give an explicit command, or download Grid's portable copy.
- A provider or gateway configured in that engine, or provider sign-in through Grid's page for the portable copy.

Grid does not install anything on a remote device.

## Set up the engine and providers

Choose one local engine setup.

### Use an engine you already have

Install and configure the agent engine outside Grid, then make sure its normal command works in a new command prompt. Grid uses the existing provider and gateway settings from that engine.

You can override its command for one server run:

```text
target\release\aic-server.exe --ui ui\dist --engine-command <your-command-and-arguments>
```

On Windows, a human-selected command may include `cmd /c` when the installed command requires it.

### Download the portable copy

Start Grid, open **Settings → Agent engine**, and press **Download engine**. Nothing is downloaded at server start, a status read, a card start, or from a script. Only this button, or the install API it calls, starts the download.

The page checks for Node.js 22.19 or newer. npm runs the download into `<root>/engine/.installing`, verifies the installed copy, and then makes it `<root>/engine/runtime`. A successful copy is pinned by Grid. The page can show missing, downloading, ready, outdated or failed states and can remove or re-install the copy.

**Important:** the portable engine uses its own settings folder at `<root>/engine/agent`. It does not read the settings of an engine installed on PATH. If you rely on an already configured engine, do not download the portable copy until you are ready to copy or recreate that engine's provider settings in `engine/agent`.

Grid resolves a local card's engine in this order:

1. a human `--engine-command`;
2. a ready portable copy under `<root>/engine/runtime`;
3. the engine command on PATH.

Once a portable copy is ready, it therefore takes precedence over PATH for local cards. A remote card always uses that remote device's configured command or PATH; it never uses the local portable copy.

The portable download has been checked with a stand-in install command. It has not yet downloaded the package from a real registry.

### Providers and gateways

Open **Settings → Provider sign-in** to paste an API token for a built-in provider or to save an OpenAI-compatible custom gateway. Grid uses token paste only; it does not start browser OAuth or a terminal login. Saving and replacing a credential affects the portable engine only.

Custom gateways can be edited, refreshed to discover their current models, or removed from the same page. Grid stores these settings only in the portable engine's private `<root>/engine/agent` folder. Removing the portable runtime keeps them.

These actions do not restart or reconfigure a running card. A future local card sees the saved state; if a card that is already running does not observe a changed provider or model list, restart that card. Remote cards keep using the provider setup on their own device.

## Build on Windows

```text
build.bat
run.bat
run.bat demo
run.bat check --model <known-model>
run-debug.bat
clean.bat
```

`build.bat` builds the core, installs the page packages and builds the page. It needs Rust, Node.js and npm. It stops a running `aic-server.exe` before building.

`run.bat` starts the release server with the built page. `run.bat demo` uses the stand-in engine and keeps its projects in `%TEMP%\aic-demo`. `run.bat check --model <known-model>` runs the first-run check. `run-debug.bat` starts the same server with debug output in `logs\`. `clean.bat` removes build output.

Options accepted by the server can follow `run.bat`, for example:

```text
run.bat --port 9000 --lan
```

## Build on another system

```sh
cargo build --release
cd ui
npm install
npm run build
cd ..
```

The package downloads from Cargo and npm require network access during the build.

## Run

```sh
target/release/aic-server --ui ui/dist
```

On Windows:

```text
target\release\aic-server.exe --ui ui\dist
```

The server prints an address such as:

```text
http://127.0.0.1:8790/?token=<token>
```

Open that complete address in a browser. The token is the access secret: anyone who has it can send commands through the server's agents. Treat it like a password.

`aic-server --help` shows:

| Option | Meaning |
|---|---|
| `--port N` | Listening port; default 8790. |
| `--root DIR` | Grid data folder; otherwise `AIC_HOME` or `.aic` in the home folder. |
| `--ui DIR` | Built page folder, normally `ui/dist`. |
| `--lan` | Also listen on this device's network addresses. |
| `--no-lan` | Listen on loopback only. |
| `--debug-dir DIR` | Write a searchable debug log under `DIR`. |
| `--engine-command CMD...` | Explicit command for the local agent engine. |
| `--engine-install-command CMD...` | Replace the portable-engine install command. This is mainly for tests and controlled environments. |

The same command has a check sub-command:

```text
aic-server check [--engine-command CMD...] [--model M] [--out FILE]
```

The output default is `engine-check.jsonl`. The check uses the same local engine resolution as normal server start.

## Use the page

Create or open a project from the left sidebar. Each new project starts with a **Main** card. The canvas shows lead cards above their workers. Click a card to open its full chat, plan, activity and scripts.

The project toolbar has:

- **Add card**;
- **Media**, **Refresh**, and **Git**;
- the **Project** menu, with **Memory**, **Clone**, **Project settings**, **Project devices**, **Reset status**, and **Reset chats**.

The canvas controls show **Auto-arrange**, **Fit cards** and **Reset view**. The cards are placed from their parent relationships. **Auto-arrange** currently fits the arranged cards in view rather than saving a different arrangement.

The right-side panel has **User Chat** and **Tasks**. User Chat is project-wide. It can inspect card status, errors and plans from a read-only snapshot, and it can create a worker card. It cannot run shell or file tools, edit repository code, change a card, stop a card or reset a card. The Tasks tab shows active work, plans and assignments.

Machine-wide **Settings** contains:

- **Appearance** — Light, Dark or System. System follows the operating system and is the default for a new browser.
- **Agent engine** — download, remove or re-install the portable local engine.
- **Provider sign-in** — save or remove built-in provider tokens and manage custom OpenAI-compatible gateways for the portable engine.
- **Network access** — switch access from other devices on or off and copy the current addresses.

## Choose a model

Open a card's model picker and choose a model that the active engine reports. The picker shows provider-qualified names, search, favourites and recent choices. A provider or model failure appears in the chat with its own message.

Project User Chat has its own saved model and thinking setting. Its model defaults to the Main card's model.

## First-run check

Grid has had one real-engine first conversation, streaming reply and model-list request. That does not prove every tool call or hand-off shape.

Before relying on a real engine, run:

```text
target\release\aic-server.exe check --model <known-model> --out engine-check.jsonl
```

Or on Windows:

```text
run.bat check --model <known-model>
```

The check sends one short prompt and records every raw engine record it receives. It exits 0 only after the agent settles.

## Try the stand-in

On Windows:

```text
run.bat demo
```

Or start the release server directly with `target/release/fake-pi` as `--engine-command` (`target\release\fake-pi.exe` on Windows). The stand-in has these models:

| Model | Behaviour |
|---|---|
| `scenario:echo` | Repeats the message. |
| `scenario:tool` | Makes a tool call, then replies. |
| `scenario:slow` | Produces a long reply that can be stopped. |
| `scenario:error` | Returns a model error. |
| `scenario:retry` | Fails temporarily, retries and replies. |
| `scenario:wait` | Waits eight seconds before replying. |

## Where data is kept

Grid's data root is `AIC_HOME`, or `.aic` in the user's home folder:

```text
.aic\
  server.json
  server-settings.json
  engine\
    runtime\
    agent\
  projects\<project>\
    project.json
    work\
    cards\<card>\
      prompt.md
      notes.md
      notes-detail.md
      plan.md
      system-prompt.md
      scripts\
    chats\
    scripts\
    memory.md
```

`server.json` contains the current address and access token, so the CLI can find the running server. `server-settings.json` keeps the network-access choice. Card and project chat session files live below `chats\`.

The project can have a separate configured working folder. That is the folder where an agent runs and can edit files. Grid's `.aic` project folder holds its metadata and hand-over files; it is not a promise that the agent cannot edit the working folder.

A remote card keeps its working instructions, notes and plan under that remote user's `.aic` tree. Grid brings some of those files home before a Git commit.

## Network access

Open **Settings → Network access**. The switch is off for a new install. With it on, Grid listens on the device's current network addresses as well as loopback and the dialog lists addresses with this page's token.

This is plain HTTP. Anyone who can watch the network can read the token, chats and commands. Use a trusted network only. For an untrusted network, prefer an SSH port forward:

```sh
ssh -L 8790:127.0.0.1:8790 user@server-device
```

SSH provides login and encryption; the Grid server stays on the remote device's loopback address.

## Agents on another device

Remote devices are project settings. Open **Project → Project devices**.

1. Make sure `ssh <host>` works from the server device without a password prompt and that the agent engine works there.
2. Add the device's short ID, SSH host, operating system and optional engine command.
3. Press **Test**.
4. Pick that device in **Add card** or in a card's settings.

The server writes the card's instructions and hand-over files on the remote device and starts the existing engine through SSH. It installs nothing. A dropped remote agent is restarted up to three times on the same session, after delays; a reply in progress can be lost.

Real SSH and remote-file behaviour have been tested only with stand-ins, not a working remote host.

## Debug mode

Start the server with:

```text
run-debug.bat
```

or:

```text
aic-server --ui ui/dist --debug-dir logs
```

Each run creates `logs/run-<date>-<time>/`. `logs/latest.txt` names the newest run.

| File | Contents |
|---|---|
| `errors.jsonl` | Failures and errors; start here. |
| `all.jsonl` | Requests, card state, hand-offs and other server events. |
| `engine/<project>.<card>.jsonl` | Exact launch, engine traffic and exit for that card. |
| `README.md` | The event names and search examples. |

The logs hide the server access token, but they include what agents read and write. Keep them private and delete old runs when they are no longer useful.

## Command line

`aic` is a client of a running server. On the same device it reads the address and token from `AIC_HOME/server.json`, or `.aic/server.json` in the home folder. `AIC_SERVER` and `AIC_TOKEN`, or `--server` and `--token`, can override discovery.

Examples:

```text
target\release\aic.exe projects
target\release\aic.exe cards <project>
target\release\aic.exe send <project> <card> "Describe the fault" --wait --json
target\release\aic.exe wait <project> --timeout 1200 --json
target\release\aic.exe read <project> <card> --json
target\release\aic.exe chat list <project> --json
```

`aic` can add cards, but it cannot create a project or start the server. `aic --help` lists its commands and options. Read [the aic skill](skills/aic/SKILL.md) for every command, JSON shape and exit code.

## Tests

```text
cargo test --workspace
cd ui
npm test
```

## Project documents

| File | Purpose |
|---|---|
| [context/plan.md](context/plan.md) | What Grid is, the decisions, the current status and what is not verified. |
| [context/how-it-works.md](context/how-it-works.md) | Plain-language explanation. |
| [context/using-grid.md](context/using-grid.md) | Practical advice for one card, leads and workers. |
| [context/flows/](context/flows/) | One behaviour path per part, with the files that implement it. |
| [context/tasks/](context/tasks/) | Task briefs and results. |
| [skills/aic/SKILL.md](skills/aic/SKILL.md) | Complete command-line instructions for another AI agent. |
| [AGENTS.md](AGENTS.md) | Rules for changing this repository. |
