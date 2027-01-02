# Plan: agent cards

Written 2026-12-19. Status at 16:00 that day: every phase is built, plus network access, the Devices setting, debug mode, and the changes that followed the human's first run against real Pi (model failures shown, waiting shown, a model picker for a large catalogue). On Windows, against the stand-in for Pi, 204 Rust tests and 81 UI tests pass, and the page was used by hand in a browser. Nothing has run against real Pi, on Linux, or over a real SSH connection; see "Not verified".

## Not verified

- **Real Pi, beyond a first chat.** The human ran the tool against real Pi and a gateway with 479 models on 2026-12-19: starting Pi, sending a message, streaming a reply and listing models all worked. That run found one fault, now fixed: a model call the gateway refused (404, 405) showed nothing at all (see the pi-engine flow's decisions). Tool calls, hand-offs between cards, notes and plans, and Pi's own retries have not been seen against real Pi. The shape of a failed reply (`stopReason: "error"`, `errorMessage`) is taken from the human's report of that run, not from a record I have read; a debug run (`run-debug.bat`) would settle it.
- **Linux.** The Linux-only code (ending a stuck agent and what it started; the owner-only mode on `server.json`) has never been compiled. WSL has Rust but no C compiler.
- **SSH.** The commands built for a remote device are tested as text. No remote shell has ever been given one. The Windows-remote forms are the least certain.
- **The gateway.** Whether it passes tool calls through is unknown.
- **The model picker with a real catalogue.** Its grouping, search and labels are tested with made-up gateway IDs, and the dialog was used by hand with the stand-in's two models. It has not been seen with the human's 479.
- **In the browser, not tried by hand:** the model popup, project settings, the new-project and import dialog, and stopping a run from the chat. They build and their API calls are tested, but nobody has clicked them. The Network, Devices and Card settings dialogs were tried by hand on 2026-12-19.
- **Network access from a second device.** Switching it on was tried for real on this machine: it listed the machine's four addresses, answered over one of them with the token and refused without, and closed them when switched off. It was reached only from this same machine, so whether the firewall lets another device in is not known. It also listens on every address the machine has, including those of virtual networks (WSL, a VPN); there is no way yet to pick one.
- **A device test over working SSH.** The Test button ran real `ssh` once, against a host name that does not exist, and showed SSH's error. It has not been run against a host that answers.
- **Restart after a drop, bringing remote files home, and remote scripts** were tested against a stand-in device that runs here, not over SSH.
- **How a real model follows the rules** for notes, plans, scripts and hand-off blocks. The fake Pi only repeats what it is sent.
- **Portable engine download.** The flow has been checked only with a stand-in install command. The tool has never downloaded the package from a real package registry.
- **GitHub Copilot token sign-in.** It is not known whether a token saved as an API-key entry is accepted for this provider. The engine docs list `COPILOT_GITHUB_TOKEN`, but the kind of GitHub token it accepts is not known.
- **Credential refresh.** It is not known when a running engine process re-reads its `auth.json` file.
- **Custom-provider credentials.** It is not verified that the engine takes a custom gateway's key from `auth.json`. If it does not, the fallback would be a literal `apiKey` in `models.json`; this is not chosen yet and would make that file a second secret file.
- **System certificates.** It is not verified that every Node.js release from 22.19 up knows `--use-system-ca`.
- **Linux.** None of the portable download, provider sign-in or system-certificate work has run on Linux.

## Goal

A web app where each card is one [Pi](https://docs.pi.dev/latest/rpc) agent session with its own system prompt, model and notes folder. One lead card assigns work to worker cards and receives their reports. The human watches every card in a compact view and can open any card to chat with it.

Cards may be used for coding or for other kinds of task, so the core assumes nothing about git or a programming language.

## What the human sets up

The human provides:

- Node.js 22.19 or newer on the core's device.
- Either the portable engine downloaded from the page, or an engine already installed on the core's device.
- A built-in provider token or a custom gateway address and token entered in the page, or an engine already configured with a provider.
- On every remote device where an agent runs, the engine installed and SSH access that works without a password prompt (key or agent). The tool still never sets up either one.

The Devices dialog has a Test button that runs `pi --version` on a device and shows what came back. The tool does not try to fix a device that fails.

## Version 1

Included:

- Projects created from the UI and kept under one default location on each system. A left sidebar lists them, grouped into folders, and switches between them (see "Project folder").
- A new project starts with one card, which works as an ordinary chat with an agent. More cards are added by the human, or by a lead once that is switched on, within a limit.
- Git buttons in the UI (commit, push, pull, fetch) that save and share a project's context and handover files, leaving the chats out.
- A command-line client with JSON output, so other tools and agents can give a card a task, check on it and read its results (see "Use by other tools").
- Cards defined in one config file: name, device, working folder, model, tools, system prompt, parent card.
- One Pi process per card.
- Compact view per card: name, model, status, current action, cost so far.
- Expanded view: the chat, tool calls collapsed to one line each, an input box, a stop button, settings with the system prompt.
- A model picker on each card: a popup listing the models Pi reports, with their full names (see "Model picker").
- Three sub-cards attached to each card, shown only when they have content: a plan card, an activity card and a scripts card (see "Sub-cards").
- One lead with workers: assign down, report up, fixed layout. The lead engages as many workers as the task needs, and all the workers it engages run at the same time.
- A notes folder per card: one compact file and one detailed file.
- Both remote setups, on Windows and Linux (see below).

Left out:

- Sub-leaders and messaging between equals.
- A draggable canvas and drawing connections by hand.
- A task tracker (Beads is the candidate when needed).
- Keeping workers from overwriting each other's files when they share a folder. See "Parallel work".
- One screen showing several backends at once.
- An MCP server. The command line comes first; see "Use by other tools".
- Storing secrets.

As of 2027-01-01 one kind of secret is stored: model-provider tokens in the portable engine's private auth file (see [provider-login](./flows/provider-login.md)). Nothing else is stored.

## Layout

```
core/    Rust, one package per part (see "Modules and what can be swapped"). No UI code.
ui/      React, TypeScript, Vite, shadcn/ui, assistant-ui. Talks to the core only through the API.
context/ This plan, the flow files (flows/) and the task briefs for sub-agents (tasks/).
```

The UI reaches the core only over HTTP and WebSocket, so a desktop shell can wrap both later without changing either.

## Modules and what can be swapped

Every part that might be replaced sits in its own package behind one small interface. Pi is the first example: it is one engine behind an engine-neutral interface, so a custom engine can replace it later, or run beside it.

| Part | Package | What it hides from the rest | Could be swapped for |
|---|---|---|---|
| Agent interface | `core/agent` | Nothing. It defines the tool's own commands and events: start, send, stop, list models, text, tool call, cost, settled | The fixed point everything else depends on |
| Pi engine | `core/pi` | Pi's command line, RPC records and session files | A custom engine, Copilot CLI, any ACP agent |
| Device | `core/host` | How a command is run and a file is read on a device | Local, SSH, WSL, a container |
| Storage | `core/store` | Project folders, config files and the event log on disk | A database |
| Version control | `core/vcs` | git commands | Another system, or none |
| Coordination | `core/coord` | How a lead assigns work and workers report | Tool calls or MCP in place of reply blocks |
| Debug log | `core/debug` | The files and line format of a debug run | A logging library, another layout, a remote collector |
| Server | `core/server` | HTTP and WebSocket; the only place that knows which implementations are in use | Desktop app messaging |
| Command line | `core/cli` | Nothing; a client of the server | An MCP server |
| UI: server client | `ui/src/api` | The transport | Desktop app messaging |
| UI: chat view | `ui/src/chat` | The chat library | Another chat library |
| UI: theme | `ui/src/theme` | Colours and fonts | Another theme |
| UI: cards and sub-cards | `ui/src/cards` | Nothing; they draw the tool's own events | A canvas, later |

Rules that keep this true:

- **One package, one interface.** Other packages use only what a package exports.
- **Engine knowledge stays in the engine's package.** Pi's flags and record shapes appear only in `core/pi`. Everything above it sees the tool's own events from `core/agent`.
- **Only the server wires things together.** No other package names a concrete implementation.
- **A card names its engine** in its config (`pi` today), so two engines can run side by side while one is being replaced.
- **The UI gets data as the tool's own shapes.** Only `ui/src/api` talks to the server, and only `ui/src/chat` imports the chat library.
- **Packages are created when a phase needs them,** not all at the start.

A limit to be honest about: an interface designed with only one engine in hand tends to fit that engine. The second engine will probably force changes to `core/agent`. The packages keep those changes in one place; they do not make the swap free.

## Planned but not built

Found on 2026-12-19 by reading this plan against the code. The plan's text below still describes them; the code does not do them.

- **Checking each device at startup** was planned and is now a Test button in the Devices dialog instead, so starting the core never waits on a machine that is switched off. A card whose engine cannot start still shows as failed with the reason when it is first used.
- **Holding a model change until a run ends.** "Model picker" says a change made during a run is applied when the run settles. The change is sent to the engine at once; what Pi does with it in the middle of a run is not known.
- **2027-01-01 — Provider and gateway sign-in server.** The `/api/providers` routes, `core/pi/src/auth.rs` and `core/pi/src/gateway.rs` are being added for API token-paste sign-in. The GitHub Copilot/Microsoft credential is accepted only as a pasted API token; no OAuth or terminal/browser login is started.

## Look and UI libraries

**Theme.** The default theme copies the Copilot agent window ("Dark 2026"). These values were read from the human's own window on 2026-12-19 and go in as CSS variables, so another theme can be added later without touching components:

| Use | Colour |
|---|---|
| Window and sidebar background | `#121314` |
| Chat and card background | `#191a1b` |
| Input background | `#202122` |
| Text | `#bfbfbf` |
| Secondary text | `#8c8c8c` |
| Link | `#48a0c7` |
| Accent (buttons) | `#297aa0`, with `#ffffff` text |
| Border | `#242526` |
| Input border | `#333536` |
| Focus ring | `#3994bcb3` |

On 2027-01-01 the human chose a light theme and a Light / Dark / System switch; the existing palette stays as the Dark theme (see [ui](./flows/ui.md)).

**What is copied.** The look and arrangement of the Copilot agent window: the left sidebar list, the chat thread, tool calls folded to one line, the input box, the model picker. The card canvas is our own and copies nothing. The Copilot name, logo and source code are not used; the UI is rebuilt to look alike.

**Libraries.**

| Need | Library | Why |
|---|---|---|
| Chat thread, streaming text, tool-call rows, input box | [assistant-ui](https://exa.ai/exapedia/react-chat-libraries) (MIT) | React building blocks made for assistant chats. It accepts a custom backend, so it can be fed from the core's event stream, and it renders one component per tool call. |
| State | zustand | Small, and assistant-ui's external-store runtime is made to be fed from a store like it. |
| Icons | lucide-react | Comes with shadcn/ui. |
| Card canvas, later | React Flow | Only when dragging and drawing connections are added. |

shadcn/ui, assistant-ui and zustand are installed and in use. React Flow is not installed.

## System prompt popup

Each card has a button that opens its system prompt in a popup, where the human can read and edit it.

- **Shows everything the tool tells the agent:** the card's own prompt, which is editable, and below it, read-only, the rules the tool adds about notes, the plan file and scripts.
- **Does not show the engine's own built-in prompt.** Pi adds its default prompt itself, and the docs show no way to read it back.
- **Saving** writes the card's `prompt.md`. Pi takes its system prompt only when it starts, so the tool restarts the card's Pi process on the same session, which keeps the chat. It does this at once when the card is idle, and after the run settles when it is busy.
- **Add or replace.** By default the card's prompt is added to the engine's built-in one. A switch in the popup makes it replace the built-in prompt.

## Model picker

Each card shows its model, and clicking it opens a popup.

- **The list comes from Pi.** The core asks the card's running Pi for its configured models with `get_available_models`, starting the card first when it is stopped. `pi --list-models` is not used, because its output format has not been read (see the pi-engine flow). The popup then shows exactly the models Pi can use on that device. The tool keeps no model list of its own.
- **Not from the gateway directly, in version 1.** The gateway can list its models too, but the core would then need the gateway's address and key, which the tool is meant never to hold. A model the gateway offers but Pi is not configured for could not be run by a card anyway. Asking the gateway is a later option if Pi's list turns out to be too short.
- **Long names fit.** The popup shows each model's full name and provider, one per row, with a search box. The card itself shows a shortened name, with the full one on hover.
- **Choosing a model** saves it to the card's config and switches the running session with `set_model`.
- **Only while idle.** A change made during a run is applied when the run settles. Whether Pi accepts `set_model` in the middle of a run is not known.
- **A note in the popup** says that switching model in the middle of a chat can raise cost, as the Copilot picker does.

## Project folder

The human creates a project in the UI by giving it a name. The core keeps every project under one default location per system, which a setting can change:

- Windows: `%USERPROFILE%\.aic\projects\<project>\`
- Linux: `~/.aic/projects/<project>/`

The core lists the projects it finds there, with their names and cards. The UI shows them in a left sidebar, with a mark on any project that has a card running, and switching projects does not stop the cards in the others. One running core serves all of them. Each project folder holds:

```
<project>/
  project.json       name, group, cards, devices, limits
  scripts/<name>/    reusable scripts shared by every card
  cards/<card>/      prompt.md, notes.md, notes-detail.md, plan.md, scripts/<name>/
  chats/<card>/      Pi's session files and the core's event log
  work/              default working folder, used when a card names no other
  .gitignore         written by the tool; ignores chats/ and work/
```

- **Groups in the sidebar.** Each project can carry a group name. The sidebar shows one collapsible folder per group with its projects inside, as the Copilot agent window does, and projects with no group under their own heading. When a project is created the group defaults to the name of its working folder, and the human can change it.
- **A group is only a label.** Projects stay side by side on disk whatever their group, so moving a project to another group moves no files and breaks no git remote. The folder name on disk is the project's fixed ID; the name shown in the UI can be changed freely.
- **Chats are saved.** Pi writes its session file there through `--session-dir`, and the core keeps its numbered event log beside it. Reopening the project restores each card's chat.
- **Context and handover are plain text.** The config file, system prompts and notes can be committed to git and carried to another machine. The chats are ignored by git.
- **The working folder is separate.** Each card names the folder its agent works in, such as a code repo. The tool writes nothing into that folder; all its own files stay in the project folder.
- **The plan file** is part of handover, since it holds what is left to do, so git keeps it.
- **Git buttons** save and share a project; see "Saving with git".
- **Git is optional.** Without git on the device the git buttons are switched off with a reason shown, and everything else works.
- **A card on another device** keeps its card folder and Pi session files under the same default location on that device. The core's event log, which holds the chat as shown, is always on the core's device. Save copies a remote card's context files back first, once the SSH device exists.

## Creating or importing a project

The sidebar's "new project" form offers three ways in, all on the core's device:

| Choice | The human gives | What happens |
|---|---|---|
| New | A name, and optionally a group and a working folder | An empty project is made in the default location with one card |
| From a local folder | A folder path, typed or picked from a simple folder list the core serves | See below |
| From a git address | An address such as a GitHub URL | The repo is cloned, then treated like a local folder |

What a local folder or a cloned repo becomes depends on what is in it:

- **It holds a `project.json`:** it is a project made by this tool, such as one saved from another machine. It is copied into the default location, or cloned straight there, with its cards, prompts, notes, plans and scripts. Chats do not come along, since git ignores them.
- **It does not:** it is ordinary work, such as a code repo. A new project is made with that folder as its working folder, and the group defaults to the folder's name. The folder itself is left where it is and nothing is written into it.

- **Where a cloned code repo goes:** a folder the human names, defaulting to a `repos` folder beside the projects. After cloning, the tool runs no further git commands in it.
- **Login for cloning** is the device's own git setup, as for push.
- **A name already taken** in the default location is refused, and the human is asked for another.

## Saving with git

A project may or may not use git. When it does, its folder is its own repo, separate from every other project. The repo holds the context files only: config, prompts, notes, plans and scripts. Chats and the default working folder are ignored.

- **At creation:** the project form has a git option, on by default, which runs `git init` in the new folder. The human can switch it off to skip git.
- **The remote address is optional.** The form has a field for it, such as a GitHub address. It can be left empty and filled in later in the project's settings.
- **Turned on later:** a project created without git can have it switched on from its settings.
- **Without a remote,** commit works and push, fetch and pull are switched off.

| Button | Does |
|---|---|
| Commit | Shows the changed files, takes a message the human can edit, and commits them |
| Push | Pushes to the project's remote |
| Fetch | Fetches, then shows how far the project is ahead of or behind the remote |
| Pull | Brings in the remote's commits, only when that needs no merge |

- **The tool never picks a remote.** It uses only the address the human typed.
- **Login is the device's own git setup** (credential manager or SSH key). The tool stores no passwords or tokens.
- **Pull is refused while a card in the project is running,** because it changes prompts, notes and plans under the agents.
- **No merge screen.** If the local and remote histories have both moved, pull stops and shows git's message. The human sorts it out in a terminal.
- **Errors are shown as git reports them:** a rejected push, a failed login, a missing remote.
- **A project from another machine** is brought in with "From a git address" in the new-project form; see "Creating or importing a project".
- **Never touches a working folder's git history.** These buttons act on the project folder only.
- **Risk:** agents write the notes and scripts, and could write a secret into them. The commit step lists every file so the human sees what will be pushed, and nothing is pushed without the push button.

## Two remote setups

Both are supported, and they can be combined.

| | A: backend on the remote | B: core here, Pi on the remote |
|---|---|---|
| Where the core runs | On the remote device | On the human's device |
| Where Pi runs | Same device as the core | On the remote, started with `ssh <host> pi --mode rpc` |
| How the browser reaches the core | An SSH port forward to `localhost` | Directly on `localhost` |
| If the connection drops | Agents keep working; the UI catches up on reconnect | The running agent stops; the core restarts it on the same session |
| Needed on the remote | Pi, and the core built for that system | Pi only |

What this requires of the design:

- **A card names its device.** `local`, or an SSH host from the config file. The core starts Pi the same way in both cases, since Pi's RPC is plain stdin and stdout.
- **Every event is numbered and logged by the core.** After a reconnect the UI asks for everything after the last number it saw.
- **Each card has a fixed Pi session ID.** Restarting Pi with the same `--session-id` continues the conversation. Work in progress at the moment of a drop is lost.
- **The core listens on `localhost` only, with an access token, unless network access is switched on** (see "Opening the page from another device"). Anyone who reaches it can run shell commands through the agents. SSH supplies login and encryption for remote use.
- **Pi is given file paths, never free text, on the command line.** Shell quoting differs between Linux, `cmd` and PowerShell. The core copies files to a remote device with `scp`.
- **Each device entry states its system.** That picks the command form and the shell tool Pi uses (`bash` or `powershell`).
- **Card files live on the card's device,** under the default location described in "Project folder".
- **The config file and event log live in the project folder,** on the core's device.

### Choosing where a card runs

This is setup B from the page, and it is per card, not per window: one project can have a card here and another on a server.

- **Devices dialog.** A project keeps a list of other machines: a name, the SSH host (anything `ssh` accepts, including a name from `~/.ssh/config`), the system (Linux or Windows) and, when needed, the command that starts Pi there. "This machine" is always in the list and cannot be removed.
- **Test button.** Runs Pi's `--version` on the machine through the same path a card would use, and shows the answer or the error. It is the quickest way to find a wrong host name, a missing key or a missing Pi.
- **Card settings.** A card's device is chosen when it is added and can be changed later. Changing it stops the card's agent; the next message starts it on the new machine. The chat shown on the page stays, because the core keeps it. Pi's own memory of the conversation is on the old machine and does not move, so the agent starts fresh there, with its notes file copied only if the human commits first.
- **Nothing is installed on the other machine.** Unlike an editor's remote server, the core copies no program there. It writes the card's small text files (system prompt, notes, plan) under `~/.aic` on that machine and starts the Pi that is already installed.
- **A machine cannot be removed while a card is set to it.**

### Opening the page from another device

Three ways, from safest to least:

| Way | How | What protects it |
|---|---|---|
| Same device | Open the printed address | Only programs on that device can reach it |
| SSH port forward | `ssh -L 8790:127.0.0.1:8790 user@that-device`, then open the same address here | SSH login and encryption |
| Network access | Switch it on with `--lan` or the Network button, then open `http://<that device's address>:8790/?token=...` | The token only. The connection is not encrypted |

Network access is off in a new install. It is meant for a home or lab network the human trusts. On a shared or office network, anyone who can watch the traffic can take the token and then run commands through the agents, so the SSH way is the one to use there. HTTPS is not built.

## How assign and report work

The lead ends a reply with a marked block naming a worker and a task. The core reads the block from the finished message, sends the task to that worker as a prompt, and waits until the worker settles. It then sends the worker's last reply back to the lead as a new message. A malformed block gets an error message back to the lead instead.

This replaces the earlier idea of a small CLI that the lead runs from its shell. In setup B the lead's shell is on another device and cannot reach the core, and a reply block needs nothing installed there.

Limits in version 1: a worker cannot assign, and the core stops a chain after a set number of assignments.

### Parallel work

Every card is its own Pi process, and all cards work at the same time. The core never makes one card wait for another. The human can chat with several at once.

- **In parallel:** every assignment in a lead's reply starts its worker straight away, so three assignments mean three workers running together.
- **In sequence:** the lead assigns one, waits for that report, then assigns the next.
- **Only when required.** The lead decides how many workers a task needs and which of the two ways fits.
- **Reports arrive as they finish.** Each report goes to the lead when its worker settles, with a count of workers still running. If the lead is busy, the report is queued with Pi's `follow_up` command and delivered when the lead's current run ends.
- **Through the lead.** Workers do not message each other directly in version 1; what one worker learns reaches another through the lead. Direct messages between cards would use the same block mechanism and are left for later.
- **A cap.** At most a set number of cards run at once; see "Who adds cards, and the limits".
- **Known issue, left for later:** two workers writing in the same folder can overwrite each other. Version 1 does nothing about it, not even a warning. The right fix depends on the kind of work (a git worktree per worker suits code only), so it is decided once real use shows what is needed.

### Who adds cards, and the limits

- **The human** adds a card from the UI at any time.
- **A lead** can add worker cards itself once the human switches that on for the project. It is off in a new project. The lead asks with a marked block in its reply, the same way it assigns work, naming the card, its system prompt, model and tools.
- **Two limits:** how many cards a project may have, and how many may run at once. A request past a limit is refused, and the lead is told why.
- **Recommended values** are worked out from the device's processor count, and shown beside the setting. Memory is not measured yet (see the project-store flow). The human can edit them. How much memory one Pi process uses is not known yet, so the first values are cautious guesses to be corrected after the first real run.
- **What the limits do not cover:** the gateway's own rate limits and cost. Agents mostly wait on the gateway, so that may bind before the device does.
- Cards a lead created are marked as such, and the human can remove them.

## How tasks are tracked

Version 1 has no separate tracker and installs nothing for it.

- **Assignments:** the core already routes every assignment and report, so it records each one: lead, worker, task text, status (sent, working, reported, failed) and times. The UI shows this list.
- **A card's own steps:** a plan file in its card folder, kept by the agent as a checklist with three states: todo, doing and done. It is the card's only todo list; the notes files hold no todo items.
- **Larger planning:** stays in Jira.

### Plan card

Each agent card has a plan card attached to it, so the human can see what that agent intends to do and how far it has got.

- **Shows:** the checklist from the plan file and when it last changed. A worker's plan card also shows the assignment it is working on. A lead's also shows the assignments it has made and their status.
- **Refresh:** the core re-reads the plan file after each turn of that card's agent and when its run settles. Each new version goes into the core's numbered event log, so a reconnecting UI gets it like any other event.
- **Whole list each time:** the agent rewrites the whole plan file on every change, with each item holding its text and status. The last version wins, so there are no partial edits to merge. This copies the shape of the `todo_write` tool in the [DeepSeek harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/todo/README.md).
- **View only in version 1.** The human changes a plan by telling the card in chat, so the human and the agent never write the same file.
- **Not guaranteed:** the agent keeps the file because its system prompt says to, and it may forget. The last-changed time shows when a plan has gone stale.
- **Loose format:** if the file does not read as a checklist, the card shows it as plain text.

## Sub-cards

Each agent card can have three sub-cards attached: the plan card above, an activity card and a scripts card. A sub-card appears the first time it has something to show, and the human can hide it again.

### Scripts card

Lists the reusable scripts a card can call, so work done once is not redone from scratch.

- **Built on Pi's skills.** A script is a folder holding the script file and a `SKILL.md` with its name, what it does and how to call it. Pi follows the [Agent Skills](https://docs.pi.dev/latest/skills) format and loads such folders through `--skill`.
- **How the agent uses it.** At start Pi puts each script's name, description and path in the agent's prompt. The agent reads the `SKILL.md` when a task matches and runs the script from its shell.
- **How scripts get there.** The agent saves one when it writes something worth reusing, because its system prompt says to. The human can also add one by hand.
- **Two places.** `scripts/` in the project is shared by every card, and `scripts/` in a card's folder is private to it.
- **Shows:** each script's name and description, and its contents on request. View only in version 1.
- **Any language.** The tool does not care whether a script is shell, Python or something else; the device must have what the script needs.
- **Limits:** a new script reaches other cards the next time they start, since Pi reads the list at startup. A card on another device sees only the scripts in its own working folder there. A script written on one system may not run on the other.
- **Later:** a button for the human to run a script, using Pi's `bash` command, which `abort_bash` can stop.

### Activity card

Lists the tool calls the card's agent has made, newest first, so the human can see what is running.

- **Shows:** each shell command or other tool call, whether it is running, finished or failed, how long it took, and live output while it runs. The data comes from Pi's `tool_execution_start`, `tool_execution_update` and `tool_execution_end` events.
- **Stop:** stops the card's whole run with Pi's `abort` command, which also ends the running command. Pi's docs show no way to stop one command and let the agent carry on. `abort_bash` exists, but it is documented for commands the client starts, not for the agent's own.
- **Not known:** whether Pi can leave a command running in the background, such as a server. If it cannot, a command that never ends holds the agent until it is stopped.

Beads is added when tasks must outlive a session, depend on each other, or need epics and bugs. It has to be installed on every device where agents run.

## Use by other tools

Other tools and agents (Copilot, Claude Code, a script, a CI job) can drive the tool: give a card a task, check on it and read what it did.

**Command line first, MCP later.** Both would be thin clients of the same HTTP API the UI uses, so nothing in the core is built twice.

| | Command line | MCP server |
|---|---|---|
| Who can use it | Anything with a shell | Agents that speak MCP |
| Cost to the calling agent | Nothing until it runs a command | Its tool descriptions sit in the agent's prompt on every request |
| Setup for the caller | None on the same device | Each agent must be configured with the server |
| Works over SSH | Yes | Needs extra setup |
| Finding the commands | A skill file, or `--help` | Built in |

The command line is the cheaper of the two for the caller and needs no setup, so it is in version 1. An MCP server is added when an agent without a shell needs the tool.

Commands, all with `--json`:

| Command | Does |
|---|---|
| `aic projects` | Lists projects |
| `aic cards <project>` | Lists a project's cards with status and current action |
| `aic send <project> <card> <message>` | Gives a card a task. With `--wait`, returns when the card settles and prints its last reply |
| `aic status <project> <card>` | Status, current action, plan items, running tool calls, cost |
| `aic read <project> <card>` | The card's last reply, or with `--since <n>` every event after number `n` |
| `aic stop <project> <card>` | Stops the card's run |

- **No setup on the same device.** When the core starts it writes its address and access token to a file in the default location, readable only by the same user. The command line reads that file.
- **Another device:** the address and token are passed as options or environment variables, usually through an SSH port forward.
- **A skill file** describing these commands is at [skills/aic/SKILL.md](../skills/aic/SKILL.md), so an agent can learn them without being told. It was promised here from the start and written only on 2026-12-19 at 13:30, when the human asked where the doc for other agents was. No other agent has been pointed at it yet.
- **Risk:** whatever can run this command on the device can make agents run shell commands there. The token file's permissions are the only guard.

## Plugins and extending the tool

The tool has no plugin system of its own in version 1. Nothing is loaded into the core or the page at run time. What can be added today, and how:

| To add | How today | State |
|---|---|---|
| A command or script agents can reuse | A script folder with a `SKILL.md`, in the project (shared) or in one card. See "Scripts card". | Built |
| A new tool for agents: an MCP server, a Pi extension, a Pi package | Install or configure it in Pi on the device, the way Pi's own docs describe. The tool starts Pi without switching off its extensions, MCP servers, skills or prompt templates, so every card started on that device gets them. | Not built by us and not tested; it is Pi's own behaviour |
| Fewer tools for one card | The card's tool list, which becomes Pi's `--tools`. | Built; only settable through the API, not in the page |
| Project instructions for agents | An `AGENTS.md` or `CLAUDE.md` in the card's working folder. Pi reads them itself; the tool does not pass `--no-context-files`. | Pi's own behaviour, not tested |
| A different agent engine | A new package that implements the `Engine` and `Agent` traits of `core/agent`, wired in by the server. A card names its engine. | The interface is built; Pi is the only engine; adding one means rebuilding the core |
| Another program driving the tool | The `aic` command or the HTTP API. | Built |

Limits to know:

- **An extension that asks the human a question gets no answer.** Pi sends such requests to its client; the tool passes them on as ordinary events and does not reply (see the pi-session flow), so that request waits for ever.
- **Everything Pi has configured applies to every card on that device.** There is no way yet to give one card an extension or MCP server and not another, other than the tool list.
- **The page does not show what a card has.** Which extensions and MCP servers Pi loaded is not listed anywhere in the UI.
- **The page itself cannot be extended.** A new kind of sub-card or panel means changing the UI code.

What a plugin concept of the tool's own could be. None of these is chosen or built:

1. **Stay with Pi's.** Document it, and add a read-only list on each card of the extensions, MCP servers and skills Pi reports. Smallest step; no new mechanism.
2. **Plugins per project or per card.** A `plugins` list in the config, passed to Pi as `--extension` and `--skill` paths and MCP settings, so one card can have what another does not. Needs the extension dialog to be answered in the card.
3. **Plugins for the tool itself.** Extra sub-cards, extra engines or extra API routes loaded at run time. The largest by far, and the earlier decision was to leave the plugin mechanism out because it is most of the cost of an agent harness.
## Pi facts this relies on

All from Pi's docs, read 2026-12-19. None has been run.

- `pi --mode rpc` reads one JSON command per line on stdin and writes responses and events on stdout ([RPC mode](https://docs.pi.dev/latest/rpc)).
- Records are split on LF only; a client that stops reading stdout can stall Pi.
- Commands used: `prompt`, `steer`, `follow_up`, `abort`, `clear_queue`, `get_state`, `get_messages`, `get_available_models`, `set_model` ([RPC commands](https://docs.pi.dev/latest/rpc-commands)).
- Events used: `message_update` (text and tool-call deltas, cumulative usage and cost), `message_end`, `tool_execution_start` and `tool_execution_end`, `agent_settled`, retry and compaction events ([event stream](https://docs.pi.dev/latest/json)).
- `agent_settled`, not `agent_end`, means Pi will do nothing more on its own.
- Flags used: `--model`, `--tools`, `--append-system-prompt <path>`, `--skill <path>`, `--session-id`, `--session-dir`, and `--system-prompt <path>` when a card replaces Pi's prompt ([command line](https://docs.pi.dev/latest/cli)).
- The working folder is the folder Pi is started in.
- Closing stdin asks Pi to shut down in an orderly way.

## Flow files

Per [AGENTS.md](../AGENTS.md), each part gets a flow file in [flows/](./flows/), written before its code. These are the files that exist:

| Flow file | Covers | Used by |
|---|---|---|
| `pi-session.md` | Start one Pi process, send commands, read and number events, stop it | All others |
| `fake-pi.md` | The stand-in for Pi that tests and the UI run against | Tests, UI demo |
| `host-launch.md` | Run a command and read or write a file on a device, local or over SSH | `card-runtime` |
| `project-store.md` | Projects, cards, card files, scripts and the event log on disk | `card-runtime`, `server-api` |
| `pi-engine.md` | Pi behind the engine-neutral agent interface | `card-runtime` |
| `debug-log.md` | In debug mode, the files of one run and the shape of each line | `card-runtime`, `server-api` |
| `card-runtime.md` | Start and stop cards, log and send their events, keep status, refresh plans, carry out hand-offs | `server-api` |
| `server-api.md` | The HTTP and WebSocket API, import, and the `aic-server` program | UI, command line |
| `engine-install.md` | Human-requested portable engine download, status, removal and command resolution | UI, `server-api`, `pi-engine` |
| `provider-login.md` | List token-based providers, save or remove a token, and keep credentials private | UI, `server-api`, `pi-engine` |
| `project-git.md` | Commit, push, fetch and pull a project's context files; clone for an import | UI |
| `cli.md` | The command-line client: list, send, status, read, stop | Other tools and agents |
| `ui.md` | The page: sidebar, cards, chat, sub-cards, popups, git panel | The human |
| `assign-and-report.md` | Lead assigns, worker reports | Lead cards |
| `assign-and-report.md` (steps 1 to 3) | The text of hand-off blocks, reports and the rules agents are given | `card-runtime` |

## Phases

Estimates are guesses for agent-written code with a human review stop per phase.

| Phase | Result | Days |
|---|---|---|
| 1. Pi session and fake Pi | The core starts a session, sends a prompt and reads events, against the fake | 1 |
| 2. Core API and projects | Create and list projects, config file, saved chats, event log, reconnect, token, serving the UI, the command-line client | 2.5 |
| 3. One card and sidebar | Project sidebar, compact view, expanded chat, settings with system prompt | 1.5 |
| 4. Sub-cards and notes | Plan card, activity card with stop, scripts card, compact and detailed notes | 2 |
| 5. Git buttons and import | Commit, push, fetch, pull; a project from a local folder or a git address | 1.5 |
| Milestone 1 check | One card used as an ordinary chat harness with real Pi on the human's other system; fix what differs from the docs | 1 to 2 |
| 6. Lead and workers | Assign and report with workers running at the same time; a lead adding cards; the limits; fixed layout | 2 |
| 7. SSH device | Start Pi over SSH, restart on a drop, copy files | 1.5 |
| 8. Final check | The other system and both remote setups | 1 to 2 |

Total: 14 to 16 working days. The two checks are the least certain.

Milestone 1 is phases 1 to 5: the single card, usable on its own. Workers and the SSH device come after it has been used on real work.

Phases 1 to 6 can be built and tested on this machine, on Windows, against the fake Pi. Phases 3 to 5 need Node.js here. Phase 7 needs an SSH server, which WSL can provide once set up (see "This machine").

## Models and sub-agents

The agent the human talks to writes the flow files and the tests. Sub-agents write the code, one per flow, on the model named in that flow file.

| Sub-agent | Writes | Model |
|---|---|---|
| pi-session | The RPC client: process, framing, commands, events | `mai-code-2` |
| fake-pi | The test stand-in that replays records from the docs | `mai-code-2-flash` |
| host-launch | Local and SSH command building, file copy | `mai-code-2` |
| core-api | Server, projects, config file, event log, git buttons | `mai-code-2-flash` |
| ui-card | Sidebar, card, chat, settings, sub-cards | `mai-code-2-flash` |
| assign-and-report | Reply-block parsing, routing, limits | `mai-code-2` |
| reviewer | Reads each phase's diff for bugs | default review agent |

Run in parallel: fake-pi with pi-session, and ui-card with core-api.

### How a sub-agent is given work

Each task has a brief in [tasks/](./tasks/), written from [the template](./tasks/_template.md). The brief, its flow file and [AGENTS.md](../AGENTS.md) are all a model needs, so any model can pick a task up, including part-way through.

1. The lead agent writes the flow file, the tests and the brief. The brief names the files to touch, the exact interface the tests use, the rules, and the command that proves the task is done.
2. The sub-agent writes its own steps into the brief and stops. No code yet.
3. The lead agent checks those steps against the flow file and approves or corrects them.
4. The sub-agent writes the code, ticking its steps, then pastes the real test output into the brief.
5. The sub-agent writes a handover note: what is done, what is left, what surprised it.

Two sub-agents working at once never share a file. Shared files, such as the package manifest, are changed by the lead agent.

The human chose MAI Code 2 and MAI Code 2 Flash, both 50% off. Copilot Fusion was the first choice, but the agent has no model of that name to start and would not guess.

If a part fails its tests twice on `mai-code-2-flash`, it moves to `mai-code-2`. If it fails twice there, the agent stops and reports to the human instead of picking another model on its own.

## Testing without Pi

- The fake Pi is a small Rust program that reads commands on stdin and replays the records shown in Pi's docs, including a slow stream, a tool call, an error and an unexpected exit.
- Every core test runs against the fake.
- **The first real test is on the human's other system,** where Pi, the gateway and the build tools are already set up. The tool is built here and taken there as source, with one command to build and start it.
- **The agent cannot see that system.** So the core has a `check` command that starts Pi, sends one small prompt and saves every raw record Pi sends to a file. The human brings that file back, and it is used to correct the fake and the code.
- The SSH device is tested as far as the commands it builds until WSL has an SSH server; after that it is run for real against WSL.
- The fake is written from the docs, so it shares any misreading of them. Phase 7 exists to find those.

## This machine

Checked 2026-12-19.

| | Windows | WSL (Ubuntu 26.04, stopped by default) |
|---|---|---|
| Rust | yes; a test project built and ran | no |
| C compiler | yes (the MSVC toolchain the Rust build used) | no |
| Node.js | yes, since 11:58 on 2026-12-19; not on the PATH of shells started before that | no |
| Pi | no | no |
| SSH client and `scp` | yes | yes |
| SSH server | no | no |
| git | yes | yes |

WSL can stand in for the Linux device and for a remote device. What each test needs, installed by the human:

| To test | Install |
|---|---|
| UI build (phase 3) | Node.js on Windows |
| Core on Linux, against the fake Pi | Rust and a C compiler (`build-essential`) in WSL |
| Setup B: core on Windows, Pi over SSH | An SSH server (`openssh-server`) in WSL, with key login from Windows |
| Setup A: core in WSL, browser on Windows | The same Rust install in WSL |
| Real Pi on Linux | Node.js and Pi in WSL, configured for the gateway |
| Real Pi on Windows | Node.js and Pi on Windows, configured for the gateway |

Windows as an SSH target still needs a second Windows device, or an SSH server on this one.

## Risks and unknowns

- **Not confirmed:** Pi's licence, the Node.js version it needs, and that the gateway passes tool calls through.
- **Pi asks no permission before running tools.** Its docs list permission gates as something an extension adds. Each card's `--tools` list is the only limit in version 1, so a lead can be made read-only but a worker with a shell can run anything.
- **Starting Pi on Windows.** If Pi is installed as a `.cmd` file it has to be started through `cmd`, so the Pi command is a setting per device.
- **Windows as an SSH target** has had the least thought and no testing.
- **Pi changes.** The protocol is read from the latest docs; the installed version may differ.

## Open questions

- How well MAI Code 2 and MAI Code 2 Flash write Rust and React. The tests and the move-up rule are the guard.
- How much memory one Pi process uses, which the recommended card limits depend on.
- Whether the tool needs a plugin concept beyond Pi's own, and which of the three options under "Plugins and extending the tool".

## Decisions

- 2026-12-19 [active] Use Pi as the agent and build only the UI and the connection layer. A Rust agent loop is reconsidered only if Pi's RPC, licence or Node.js requirement blocks us.
- 2026-12-19 [must] UI code and core code stay separate and meet only at the HTTP and WebSocket API, because a desktop app may wrap them later.
- 2026-12-19 [must] The backend can be on the same device or a different one. Both remote setups (A and B) and both systems (Windows and Linux) are supported.
- 2026-12-19 [replaced] The tool does not install or configure Pi, the gateway or SSH. The human does that; the tool assumes it and reports clearly when something is missing.
- 2027-01-01 [must] The tool downloads a portable engine only when the human presses the button. It still never sets up SSH. The human chose a local, explicit download rather than a startup requirement or a remote install.
- 2027-01-01 [must] The tool stores model-provider tokens only in owner-only files in the portable engine's private agent folder. A token is never returned by an API, logged, put in an event, `project.json` or git, or passed on a command line.
- 2027-01-01 [active] The page signs in to a custom OpenAI-compatible gateway by taking its address and token, then listing its models. The human chose this because their main model source is their own gateway with several hundred models.
- 2027-01-01 [active] The page has Light, Dark and System theme choices, with the existing "Dark 2026" palette as Dark. The human chose a light option and the operating-system choice on 2027-01-01.
- 2027-01-01 [active] User Chat is read-only apart from creating a worker card through the one server-owned action. The human chose this boundary because a text prompt cannot safely promise actions that the server does not carry out.
- 2027-01-01 [active] Card and lead system prompts say only what the tool actually does, and nothing more, following [assign-and-report](./flows/assign-and-report.md) steps 3a to 3c. The human chose truthful, bounded prompts to remove unsupported promises.
- 2027-01-01 [must] The engine's product name is not shown in the page, in the output and help of `aic-server` and `aic`, in Windows scripts' messages, in README.md or in skills/aic/SKILL.md. Crate, file, binary and code names keep it, because internal names are not user-facing.
- 2027-01-01 [active] For this batch, sub-agents write the flow files and tests, and the lead agent only orchestrates and checks them. The human asked for that on 2027-01-01; this differs from the AGENTS.md model rule that says the lead writes them.
- 2026-12-19 [active] The gateway is OpenAI-compatible.
- 2026-12-19 [active] Keep the flow-file rules in [AGENTS.md](../AGENTS.md): each part stops for approval before code is written.
- 2026-12-19 [active] Assignments are a marked block in the lead's reply, not a CLI, so nothing is installed on the agent's device.
- 2026-12-19 [replaced] Code is written by the discounted models first, moving up to a stronger model only after two failed test runs. Proposed by the agent from the human's model list; not yet confirmed.
- 2026-12-19 [replaced] Copilot Fusion writes all the code. Chosen by the human for its 30% discount.
- 2026-12-19 [active] MAI Code 2 Flash writes the simpler parts and MAI Code 2 the harder ones. Chosen by the human after the agent could not start anything named Copilot Fusion.
- 2026-12-19 [active] Each card's todo list is a plan file shown on a plan card attached to it. It is view only for the human in version 1, to keep one writer per file.
- 2026-12-19 [replaced] Cards can run in parallel, but only when required: a lead's assignments run in order unless it marks them parallel.
- 2026-12-19 [must] All cards work at the same time, and the core never makes one wait for another. "Only when required" is the lead's choice of how many workers to engage, not a setting in the core.
- 2026-12-19 [active] Workers run in sequence or in parallel, and the lead chooses per task.
- 2026-12-19 [must] Cards are not only for code. The core must not depend on git or on any programming language.
- 2026-12-19 [active] Workers overwriting each other's files in a shared folder is a known issue, deliberately left until real use shows what to do about it.
- 2026-12-19 [replaced] A project is one folder chosen by the human. A new project starts with one card that works as an ordinary chat; more cards are optional.
- 2026-12-19 [active] Projects are created in the UI and kept under one default location per system, so there is one place for all project data. A left sidebar lists them and switches between them. A new project starts with one card.
- 2026-12-19 [active] The tool writes nothing into a card's working folder. Its own files stay in the project folder.
- 2026-12-19 [active] The UI has commit, push, fetch and pull buttons for a project's context files. Each project is its own git repo, so these never touch a working folder's history. The plan file is kept in git.
- 2026-12-19 [active] Git is optional per project. Creating a project runs `git init` unless the human skips it, and the remote address can be given then or later. A project is never pushed unless the human presses push.
- 2026-12-19 [active] A card is added by the human, or by a lead once the human switches that on. Limits come from the device's resources as recommended values the human can edit.
- 2026-12-19 [replaced] Flow files are approved one milestone at a time.
- 2026-12-19 [active] From 11:20 on 2026-12-19 the human waived the approval stop for the rest of this build: flow files are still written before tests and code, but the agent does not wait for approval.
- 2026-12-19 [replaced] The chat view is written by hand inside `ui/src/chat` for version 1. A chat library (assistant-ui first) can replace it behind that boundary; it was not adopted now because its current API could not be checked here.
- 2026-12-19 [replaced] The UI is plain HTML, CSS and JavaScript modules with no build step and no packages, in place of React, TypeScript and Vite. Node.js was never installed on this machine, so a React build could be neither run nor tested here, and the human asked for the work to continue without questions. The module boundaries from "Modules and what can be swapped" are kept (`api`, `state`, `chat`, `cards`, `theme`), so React or a chat library can replace a part later. A side effect is that no device needs Node.js to build the tool. What is lost: type checking, and a component library.
- 2026-12-19 [active] The UI is React with TypeScript and Vite, using shadcn/ui for common parts and assistant-ui for the chat, with zustand for state. The human installed Node.js at 11:58 and asked for React, a maintained chat component, and shadcn. No code had been written for the no-build UI.
- 2026-12-19 [active] The tool is built here and first tested with real Pi on the human's other system, which already has everything installed.
- 2026-12-19 [active] Chats are saved in the project folder and ignored by git. Context and handover files are plain text that git can keep.
- 2026-12-19 [active] The plan and activity sub-cards show only when they have content, and can be hidden.
- 2026-12-19 [active] Build the single card first and use it, then add workers, then the SSH device.
- 2026-12-19 [active] Reusable scripts are Pi skills kept in the project folder, not a new mechanism, and are listed on a scripts card.
- 2026-12-19 [active] The default theme and the look of the chat copy the Copilot agent window; the card canvas is our own. Chat is built on an existing library (assistant-ui first), not from scratch.
- 2026-12-19 [active] Sub-agents work from task briefs that stand on their own. A sub-agent writes its own steps first, the lead agent checks them, and only then is code written.
- 2026-12-19 [active] Other tools use the tool through a command line with JSON output, built on the same API as the UI. An MCP server comes later, on that same API.
- 2026-12-19 [active] Projects are grouped in the sidebar by a group label kept in each project's config. Grouping changes nothing on disk.
- 2026-12-19 [must] Every part that might be replaced is its own package behind one interface. Pi is one engine behind an engine-neutral agent interface, and its flags and record shapes appear nowhere else.
- 2026-12-19 [active] A card's system prompt is read and edited in a popup on the card.
- 2026-12-19 [active] Other machines are added per project in a Devices dialog and chosen per card, with "this machine" as the default. The human asked for a setting like an editor's remote picker. It is per card and not per window because a lead here with workers elsewhere is a use the plan already supports.
- 2026-12-19 [must] The tool installs nothing on another machine. It writes only a card's text files under `~/.aic` there and starts the Pi the human installed.
- 2026-12-19 [must] The page can be reached from other devices on the network only after the human switches that on. It is off in a new install, and both the program and the page warn that the connection is not encrypted. This replaces "the core listens on `localhost` only" as an absolute rule.
- 2026-12-19 [active] Debug mode is chosen at start (`--debug-dir`, or `run-debug.bat`) and writes one folder per run: every entry in `all.jsonl`, only warnings and errors in `errors.jsonl`, and each card's exchange with its engine in its own file. The human asked for a log an AI can search instead of reading whole; the details are in the debug-log flow. It is a new package, `core/debug`, because it fits none of the others.
- 2026-12-19 [active] After the first run against real Pi, the page was changed to make a model's trouble visible at a glance: a failed call is an error row with the provider's words, a Change model button and a Retry button; a slow model shows "Waiting for the model…" with the seconds and a Stop button; Pi's retries stand out; the collapsed card shows the last failure instead of "Ready". The human's review of that run listed these, and they are in the ui flow, steps 14 to 17.
- 2026-12-19 [active] The model picker is built for a gateway catalogue of hundreds of models: grouped by route, searchable, with a free-only switch, favourites, recent models, and a mark on models whose last call failed. These are kept in the browser, not on the server, so they are per browser and not shared between devices.
- 2026-12-19 [active] A card shows its model at the bottom right as route and model name, so two accounts with the same model do not look alike. Asked for by the human.
- 2026-12-19 [active] A project can be created new, from a local folder, or from a git address. A folder holding a `project.json` is imported as a project; any other folder becomes the working folder of a new project.
- 2026-12-19 [active] Reuse before building: Beads for tasks and git worktrees for parallel work, when version 1 shows they are needed.
- 2027-01-01 [active] Node.js 22.19 or newer must already be present on the core's device. Grid checks and reports it; downloading a portable Node.js is not built.
- 2027-01-01 [active] Local engine resolution is the human's `--engine-command`, then the installed portable copy, then the command on PATH. Existing PATH and remote-device setups keep working.
- 2027-01-01 [active] The portable copy uses `<root>/engine/agent` as its agent directory. It does not read a gateway from the user's ordinary agent directory; the page configures custom gateways in the isolated folder instead.
- 2027-01-01 [active] Cards on another device use that device's installed engine and credentials. Grid does not copy or install the portable engine there.
- 2027-01-01 [active] Portable-engine download and provider sign-in are available through the page and HTTP API only. The `aic` client gets no install or sign-in commands.
- 2027-01-01 [must] Everything that knows the package name, package command, auth file, provider IDs, environment variables or credential shape stays in `core/pi`.
- 2027-01-01 [active] A separate git worktree for a task is optional and chosen per task, never required. Tasks are not always coding tasks, and a working folder is not always a git repository. This fits the "Parallel work" section, which already says a worktree per worker suits code only. Nothing in the tool creates a worktree today.
- 2027-01-01 [active] Provider and custom-gateway sign-in uses API token paste and is built on the server. The human chose GitHub Copilot/Microsoft credentials and custom gateways as opaque tokens; no OAuth or terminal login is started. The provider dialog saves credentials in the portable engine's private agent folder and reports only non-secret status.
