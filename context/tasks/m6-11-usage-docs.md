# Task: m6-11-usage-docs

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [server-api](../flows/server-api.md) (step 10), [cli](../flows/cli.md), [engine-install](../flows/engine-install.md), [provider-login](../flows/provider-login.md), [project-chats](../flows/project-chats.md), [ui](../flows/ui.md)
**Depends on:** m6-10-ui-cards-chat. Started early at the human's request on 2027-01-01, while m6-04 (engine download) is still being coded. m6-05 (provider and gateway sign-in) is BLOCKED by the human for now.

Read this brief, the flow files above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write the documents only after the plan is marked approved.

## Goal

A person who has never seen the tool can set it up and use it well from the documents alone, and another AI agent can drive it from the skill file alone. Every instruction in them is true for the code as it is after tasks m6-01 to m6-10.

## Background

The human asked on 2027-01-01 whether the usage documents, the skill file and a "best way to use this tool" guide were up to date. They were not. Found that day: `skills/aic/SKILL.md` documents no `aic chat` command, says an agent cannot create cards although it lists `aic card-add`, and tells the agent to poll `aic cards` every 20 to 30 seconds although it also lists `aic wait`; `README.md` says nothing of the Settings menu, the engine download, provider and gateway sign-in, the themes or the User Chat, and repeats that another agent cannot create cards; `context/how-it-works.md` names the engine product in 15 lines and describes the page as it was.

## What is and is not built (read before writing)

- Built and verified: tasks m6-01, m6-02, m6-03, m6-06 to m6-10. Check the code for what they did.
- Being coded now by another agent: the engine download (m6-04), in `core/`. Describe it as the engine-install flow says, in its own short section, and begin that section with the line `<!-- lead: confirm against the code once m6-04 is verified -->`. Do not read half-written code under `core/pi/src/install.rs` as fact.
- NOT built, blocked by the human: provider sign-in and custom gateways on the server (m6-05). The page has a "Provider sign-in" entry in Settings, but its server routes do not exist, so it shows an error. The documents must say plainly that signing in from the page is not available yet, and must not describe it as working.
- The consequence a reader must be told, in the README and in `using-grid.md`: providers and the gateway are still set up in the engine itself. An engine already installed and configured keeps working as before. A downloaded portable engine keeps its own settings folder (`engine/agent` under the data folder) and does not see that configuration; and once a portable copy is ready, local cards use it in preference to the engine on the PATH. So until sign-in is built, a human who relies on an installed, configured engine should not download the portable one, or must put the engine's own settings files into that folder by hand.

## Files

Create or change only these:

- `README.md`: set-up and running as they are now (Node.js, the engine already installed or the download from the page with the warning above, how providers are configured today, choose a model, the first-run check), where data is kept including the engine folder, the page's Settings and Project menus, the themes, remote devices, the command line.
- `skills/aic/SKILL.md`: every `aic` command that exists, with its `--json` shape and exit codes; the correct sequence for a lead and its workers using `aic wait`; what an agent may and may not do, stated once and consistently.
- `context/how-it-works.md`: the same tool in plain words, as it is now, without the engine's product name.
- `context/using-grid.md` (new), linked from the README: how to use the tool well. See "Rules".

Do not touch:

- Any code, test or flow file, `context/plan.md`, the task briefs.

## Interface

None. These are documents.

## Rules

- Say only what is true. Check each command, option, route, menu name and file path against the code before writing it (`core/cli/src/main.rs`, `core/server/src/main.rs`, the page under `ui/src`). If something is described in a flow but not in the code, leave it out and list it in your handover.
- Do not name the underlying engine product in prose. A binary's file name may appear where a command needs it.
- `context/using-grid.md` is practical advice in short sections, each saying what to do and why: when one card is enough and when a lead with workers helps (separable work only); giving parallel workers non-overlapping files; starting a fresh session per task and keeping notes, plans and shared memory; what the User Chat is for and what it cannot do; approvals (a rejected tool call aborts the run; it is not a gate before the tool starts); watching token use and the hand-off cap; using debug mode to find a fault; driving the tool from another agent with the skill file; keeping the access token and provider tokens safe, and that network access is unencrypted.
- End `using-grid.md` with a section "What has not been proven", taken from "Not verified" in `context/plan.md`, in plain words.
- Plain words, short sentences, British spelling, the same voice as the existing README. No marketing language.

## Out of scope

- Changing behaviour to match a document. If a document and the code disagree and the code looks wrong, say so in the handover.

## Check

Run from the repo root:

```
cargo run -q -p aic-cli -- --help
cargo run -q -p aic-server -- --help
```

Done means every command and option named in `README.md` and `skills/aic/SKILL.md` appears in that help output (or is a documented sub-command of `aic chat` or `aic media`), and no document names the engine product in prose. The lead agent checks this by search.

## Your plan

### Document outlines

- [x] **README.md â€” `# Grid` and opening**
  - Introduce Grid in plain words as the page, server and `aic` command; explain cards and link to the guide and architecture documents without naming the underlying engine product.
- [x] **README.md â€” `## Set up`**
  - List Rust, Node.js 22.19 or newer, git when wanted and an engine choice: an installed/configured engine or the explicit portable download.
  - Explain the verified `<root>/engine/runtime` download, without a lead-confirm comment, and warn that its separate `<root>/engine/agent` settings folder will not see a PATH engine's provider configuration; check the complete local-card precedence in code.
  - Say plainly that **Provider sign-in** in Settings is not available yet and opens an error; providers and gateways must still be configured in the engine itself, so do not download the portable copy if an existing configured engine must keep working unless its settings are copied into `engine/agent`.
- [x] **README.md â€” `## Build on Windows` / `## Build`**
  - Keep the working `build.bat`, `run.bat`, `run.bat demo`, `run-debug.bat` and `clean.bat` commands and give the equivalent Rust/UI build commands.
- [x] **README.md â€” `## Run`**
  - Show the server command, token-bearing URL, `target\release`/`target/release` examples and the safety warning for the access token.
  - Document every server option from the checked help: `--port`, `--root`, `--ui`, `--lan`, `--no-lan`, `--debug-dir`, `--engine-command`, and `--engine-install-command`, with the `check` command and `--model`/`--out`.
- [x] **README.md â€” `## First-run check and demo`**
  - State accurately that one real-engine first chat was run, deeper real-engine behaviour is unverified, and show `aic-server check --model ... --out ...`; retain the stand-in scenarios as a separate demo.
- [x] **README.md â€” `## Use the page`**
  - Describe the Grid sidebar, card canvas, Add card, the right-side **User Chat** and **Tasks** tabs, and the Light/Dark/System appearance choices.
  - Name Settings entries exactly as **Appearance**, **Agent engine**, **Provider sign-in**, **Network access**, and name the Project menu/toolbar entries exactly as **Memory**, **Clone**, **Project settings**, **Project devices**, **Reset status**, **Reset chats**, **Media**, **Refresh**, **Git**, **Add card**, **Auto-arrange**, **Fit cards**, and **Reset view**.
- [x] **README.md â€” `## Where data is kept`**
  - Correct the tree for `server.json`, `server-settings.json`, projects/cards, project User Chat JSON, the working folder, and the portable `engine/runtime` and `engine/agent`; say agents can edit their configured working folder.
- [x] **README.md â€” `## Network access and remote devices`**
  - Put network access under Settings, explain plain HTTP and token risk, and put remote devices under the Project menu's Project devices; an existing engine and passwordless SSH are required remotely.
- [x] **README.md â€” `## Debug mode`**
  - Keep the debug folder/files and explain `--debug-dir` from `core/server/src/main.rs`, including that secrets should still be treated as sensitive because agent inputs and outputs are logged.
- [x] **README.md â€” `## Command line and another agent`**
  - Show representative `aic` commands, state that `aic` can create cards but not projects or start the server, and link both `skills/aic/SKILL.md` and `context/using-grid.md`.
- [x] **README.md â€” `## Project documents and tests`**
  - Retain the links to plan, how-it-works, flows, tasks and tests, and use British spelling and the existing short, practical voice.

- [x] **skills/aic/SKILL.md â€” `# Purpose and boundary`**
  - Say that the skill drives a running Grid server; it may list projects/cards, send/read/stop/reset them, set prompts/models, add worker/root cards, use media, wait, and operate User Chat threads. It may not create projects, start the server, switch LAN access, or make the unbuilt page provider sign-in work. Mutating actions still require the user's instruction.
- [x] **skills/aic/SKILL.md â€” `## Find the server`**
  - Document precedence and exit 3: explicit `--server`/`--token`, then `AIC_SERVER`/`AIC_TOKEN`, then `server.json` under `AIC_HOME` or `.aic`; never print the token.
- [x] **skills/aic/SKILL.md â€” `## Commands and JSON`**
  - Build the full command table from `core/cli/src/main.rs`, with these rows in order:
    1. `aic projects` -> server project list;
    2. `aic cards <project>` -> `[{id,name,parent,model,state,action}]`;
    3. `aic send <project> <card> <message>` -> `{"ok":true}`;
    4. `aic send ... --wait [--timeout SECONDS]` -> `{"reply","state","seq","error"}`;
    5. `aic status <project> <card>` -> status plus `plan`;
    6. `aic read <project> <card>` -> `{"reply"}`;
    7. `aic read ... --since N [--include-deltas] [--limit M] [--raw]` -> events, default 50 and compact tool output unless raw;
    8. `aic media <project> [--set DIR]` -> `{"dir","items":[{name,path,kind,size_bytes}]}`;
    9. `aic media <project> add <name> <file>` -> saved ` {name,path,kind,size_bytes}` shape;
    10. `aic media <project> rm <path>` -> current source prints `removed: <path>` even when `--json` is present;
    11. `aic wait <project> [--timeout SECONDS]` -> `{"project","settled":true,"cards":{id:state}}`;
    12. `aic card-add <project> <name> [--parent ID] [--model M]` -> new card;
    13. `aic prompt-set <project> <card> <text>` -> `{"ok":true}`;
    14. `aic model-set <project> <card> <provider/id>` -> `{"ok":true}`;
    15. `aic reset <project> <card>` -> card status;
    16. `aic stop <project> <card>` -> card status;
    17. `aic chat list <project>` -> thread summaries;
    18. `aic chat new <project> [title]` -> new thread;
    19. `aic chat read <project> <chat> [--limit N] [--no-thinking]` -> thread;
    20. `aic chat send <project> <chat> <message>` -> updated thread (and persisted thread on a server failure);
    21. `aic chat rename <project> <chat> <title>` -> updated thread;
    22. `aic chat model-set <project> <chat> <provider/id|default>` -> updated thread;
    23. `aic chat thinking-set <project> <chat> <level|default>` -> updated thread;
    24. `aic chat stop <project> <chat>` -> `{"aborted":true|false}`;
    25. `aic chat context <project> <chat>` -> `{"system_prompt","snapshot"}`;
    26. `aic chat delete <project> <chat>` -> `{"ok":true}`.
  - Explain the checked global/options forms `--help`, `--json`, `--wait`, `--timeout`, `--server`, `--token`, and command-specific options without claiming unsupported create-project/server commands.
- [x] **skills/aic/SKILL.md â€” `## One card`**
  - Show list, choose by ID, send one self-contained brief, use `--wait` and `--timeout`, then use status/read on timeout.
- [x] **skills/aic/SKILL.md â€” `## A lead and its workers`**
  - Correct the sequence: send to the lead with `--wait` and keep `seq`; run one `aic wait <project> --timeout ... --json` rather than polling `aic cards`; then read the lead's final reply, using `aic read ... --since <seq>` when the full later event trail is needed.
  - Explain that the first `--wait` ends when the lead hands out work, while project `wait` ends when no card reports `running`.
- [x] **skills/aic/SKILL.md â€” `## Exit codes` and `## Care`**
  - Keep 0/1/2/3/4/5 with the checked source messages; say timeout leaves work running and model failure is not retried in a loop; keep tokens and destructive calls private and authorised.

- [x] **context/how-it-works.md â€” `## The idea`**
  - Explain cards, Main/lead and workers, plus the separate project User Chat, without the engine product name.
- [x] **context/how-it-works.md â€” `## The pieces`**
  - Use **page â†’ server â†’ agent engine â†’ model provider** and state that the page/server coordinate, while the engine performs model/tool calls; include the portable-copy and PATH/override distinction without provider-sign-in claims.
- [x] **context/how-it-works.md â€” `## A card turn`**
  - Follow the runtime: start if needed, send, record numbered events, stream them, settle idle/failed/stopped and recover on reload.
- [x] **context/how-it-works.md â€” `## A lead and workers`**
  - Explain `aic-assign`, parallel starts, ordinary report messages, fresh sessions and the 20-assignment cap with human reset; do not promise ordering the runtime cannot enforce.
- [x] **context/how-it-works.md â€” `## What a card keeps`**
  - Describe prompt, notes, detailed notes, plan, scripts and project memory as instructions given to agents, not as behaviour magically enforced.
- [x] **context/how-it-works.md â€” `## User Chat and the Tasks tab`**
  - State from `project_assistant_prompt` and `EMPTY_STATE_COPY` that User Chat can inspect supplied status/errors/plans/memory and create a worker; it cannot run tools, edit files or change/stop/reset cards.
- [x] **context/how-it-works.md â€” `## Settings, engine and providers`**
  - List the four Settings entries, the theme choices, explicit engine download, and the current provider-sign-in limitation and separate portable settings folder.
- [x] **context/how-it-works.md â€” `## Where things are saved`**
  - Separate Grid metadata, saved project threads and card state from the configured working folder; include `engine/runtime` and `engine/agent`.
- [x] **context/how-it-works.md â€” `## Remote work and network access`**
  - Explain remote agents, passwordless SSH, automatic remote reconnect attempts and unencrypted LAN access from the flows and current UI labels.
- [x] **context/how-it-works.md â€” `## When runs or models fail`**
  - Cover model errors, waiting, retry/stop controls, eight repeated tool calls, the 20 hand-off cap, and the truthful approval hook (a rejection aborts; it is not a pre-start gate).
- [x] **context/how-it-works.md â€” `## Debugging and command line`**
  - Explain debug records and `aic`, including where `aic` has less authority than the page.
- [x] **context/how-it-works.md â€” `## What has and has not been proven`**
  - Keep the brief's distinction: the first real-engine chat/list-model run happened, but the Plan's deeper real-engine, tool, gateway, SSH, Linux, model-rule, portable-download and certificate items remain unverified.

- [x] **context/using-grid.md â€” `# Use one card or a team`**
  - Advice: use one card unless work is genuinely separable; fact: lead rules and runtime make a lead useful only when several independent tasks can be handed off (`core/coord/src/lib.rs`, `assign-and-report.md`).
- [x] **context/using-grid.md â€” `## Keep parallel work apart`**
  - Advice: give parallel workers non-overlapping files or separate worktrees; fact: this is a [must] rule emitted by `lead_rules_with_devices`.
- [x] **context/using-grid.md â€” `## Start fresh, keep the hand-over`**
  - Advice: start a new session for each unrelated task and keep self-contained notes/plans/shared memory; fact: fresh assignments clear only chat and `card_rules` tells agents to maintain `notes.md`, `notes-detail.md`, `plan.md`, scripts and shared memory.
- [x] **context/using-grid.md â€” `## Use User Chat for control, cards for work`**
  - Advice: ask User Chat for status/errors/plans and worker creation, but send repository/tool work to cards; fact: the project prompt has a read-only snapshot and only `aic-new-card` (`core/coord/src/lib.rs`, `project-chats.md`).
- [x] **context/using-grid.md â€” `## Treat approval as abort, not a gate`**
  - Advice: do not assume an approval request prevents a tool from starting; a rejection aborts the run, so inspect the result; fact: `runtime.rs` receives `ToolStarted` first and only then launches the asynchronous approval request.
- [x] **context/using-grid.md â€” `## Watch tokens and hand-offs`**
  - Advice: watch card token/cost status and keep assignments under the cap; fact: status records input/output tokens and cost, `max_chain` defaults to 20, and eight identical tool calls abort (`core/server/src/runtime.rs`, `core/coord/src/lib.rs`).
- [x] **context/using-grid.md â€” `## Debug from the first fault`**
  - Advice: reproduce with `--debug-dir`, start at `errors.jsonl`, then search card/engine/handoff entries; fact: `core/server/src/main.rs` enables `DebugLog` and card/runtime logs.
- [x] **context/using-grid.md â€” `## Drive Grid from another agent`**
  - Advice: give the external agent `skills/aic/SKILL.md`, use IDs and `--json`, and use `aic wait` for lead/worker completion; fact: the checked CLI implements these commands and shapes.
- [x] **context/using-grid.md â€” `## Keep secrets and the network safe`**
  - Advice: protect the server token and engine/provider credentials and prefer SSH for remote access; fact: the token reaches agents' shell authority, LAN traffic is unencrypted HTTP, and the server prints a warning (`core/server/src/main.rs`, `ui/src/shell/App.tsx`, `ui.md`).
- [x] **context/using-grid.md â€” `## Choose the engine copy deliberately`**
  - Advice: keep an installed configured engine when it is the working source, or consciously prepare the portable engine's isolated folder; fact: portable resolution comes after an explicit `--engine-command` and before PATH, with its own `engine/agent` settings (`engine-install.md`).
- [x] **context/using-grid.md â€” `## What has not been proven`**
  - Advice: treat the listed limitations as open work rather than product guarantees; fact: translate every bullet in `context/plan.md`'s "Not verified" into short plain words, distinguishing already blocked/unbuilt provider sign-in from merely unverified behaviour.

### Wrong or out-of-date statements in today's documents

- [x] **README â€” product and engine wording**
  - â€œaic: agent cardsâ€, repeated page/engine references to the old brand, and concrete engine-product prose in several examples are out of date. Use **Grid** and **agent engine**; the current UI says `Grid` and the server/CLI help is engine-neutral (`ui/src/shell/Sidebar.tsx`, `ui/src/cards/Board.tsx`, `core/server/src/main.rs`, `core/cli/src/main.rs`).
- [x] **README â€” installation boundary**
  - â€œThe tool starts and drives that engine, and does not install or configure itâ€ is incomplete. The checked server/UI expose an explicit portable download, although provider sign-in is not built (`core/server/src/main.rs`, `core/server/src/http.rs`, `ui/src/shell/App.tsx`).
- [x] **README â€” Node.js**
  - â€œNode.js ... is not needed to run the toolâ€ is wrong for the portable engine. Current intent requires Node.js 22.19+ for that copy while the server checks/install wiring is in `core/server/src/main.rs` and the engine-install flow.
- [x] **README â€” local engine requirement**
  - â€œThe agent engine [must be] installed ... on every deviceâ€ is no longer the whole local setup. A local portable copy can be downloaded; remote cards still need an existing engine (`core/server/src/main.rs`, `ui/src/shell/EngineInstallDialog.tsx`, `ui/src/shell/DevicesDialog.tsx`).
- [x] **README â€” server options**
  - The options table omits `--engine-install-command` and the `check` usage with `--model` and `--out`; the checked help run and `core/server/src/main.rs` include them.
- [x] **README â€” engine settings and location**
  - â€œThe core starts the engine as you would from a shell, so whatever makes [the binary] work makes it work hereâ€ misses the portable engine's isolated `engine/agent` folder and its precedence over PATH (`engine-install.md`, `core/server/src/main.rs` resolution wiring).
- [x] **README â€” data tree and write boundary**
  - The current tree has no portable engine folders and calls card storage `chats/<card>`, while project-scoped User Chat is `<project>/chats/<thread>.json`; and â€œnothing is written into the folders your agents work inâ€ is false because the configured working folder is exactly where agents can edit (`project-chats.md`, `card-runtime.md`, `core/coord/src/lib.rs`).
- [x] **README â€” Settings location**
  - â€œPress Network at the foot of the sidebarâ€ is wrong. Network access is **Settings â†’ Network access** in the application strip (`ui/src/shell/App.tsx`).
- [x] **README â€” Project devices**
  - â€œPress Devicesâ€ omits the real entry point. It is **Project â†’ Project devices** in the project toolbar (`ui/src/cards/Board.tsx`).
- [x] **README â€” page capabilities**
  - The README omits the current User Chat/Tasks panel, the Settings and Project menus, themes, portable engine UI and page-side first-run choices; those are present in `ui/src/shell/MainChatDrawer.tsx`, `App.tsx`, `Board.tsx` and `ui/src/state/theme.ts`.
- [x] **README â€” proof status**
  - â€œThe tool has so far been run only against a stand-inâ€ is wrong. `context/plan.md` records a real first chat, streaming reply and model listing; it records the remaining gaps separately in â€œNot verifiedâ€.
- [x] **README â€” external-agent permission and command range**
  - â€œThe agent cannot create ... cardsâ€ is false because `aic card-add` exists, and the example omits all `aic chat`/media sub-commands and wait-for-project command (`core/cli/src/main.rs` and the successful `aic --help` run).
- [x] **SKILL â€” agent scope**
  - â€œA card is one coding agentâ€ is too narrow; Grid cards are general task agents, and â€œyou cannot create cardsâ€ is directly false (`card-add` in `core/cli/src/main.rs`).
- [x] **SKILL â€” page equivalence**
  - The CLI description says only list/give task/wait/read, but the checked CLI also adds cards, changes prompts/models, resets/stops, manages media and drives all User Chat threads (`core/cli/src/main.rs`).
- [x] **SKILL â€” missing command table**
  - The table omits `media add`, `media rm`, and every `aic chat` sub-command; it also gives no exact `chat read --limit/--no-thinking` forms (`core/cli/src/main.rs`, `aic --help`).
- [x] **SKILL â€” Media Viewer scope**
  - It says image/audio/video/PDF only; the current server/client list supports HTML/HTM and text (`md`, `txt`, `json`, `csv`, `log`, `xml`) too (`cli.md`, `server-api.md`, `command_media`).
- [x] **SKILL â€” waiting for a lead**
  - Polling `aic cards` every 20â€“30 seconds contradicts the next available tool. The correct sequence is `send --wait`, `aic wait <project>`, then read the lead (`core/cli/src/main.rs`).
- [x] **SKILL â€” general safety wording**
  - â€œCards cost the user money per messageâ€ is too absolute; models may be free or billed differently. Keep the real care rule: avoid duplicate runs and unnecessary polling, especially because tokens and elapsed work are tracked (`command_status`, runtime usage fields).
- [x] **HOW â€” engine product name and install story**
  - The diagram and prose name the underlying engine repeatedly and say the human always installs/configures it. Use â€œagent engineâ€; a portable local copy is an explicit alternative, while provider setup still happens outside the page today (`core/server/src/main.rs`, `engine-install.md`, `provider-login.md`).
- [x] **HOW â€” page scope**
  - The plain-language page tour omits User Chat, Tasks, Settings, themes and the portable-engine screen, all present in `App.tsx`, `MainChatDrawer.tsx`, `Board.tsx` and `theme.ts`.
- [x] **HOW â€” storage and repository boundary**
  - â€œNothing is written into the folder your agents work inâ€ is false. Grid writes metadata under its root, but the agent is explicitly started in the project's/default or configured working folder and may edit it (`card-runtime.md`, `core/coord/src/lib.rs`).
- [x] **HOW â€” chat separation**
  - It treats every chat as a card chat and omits the distinct `<project>/chats/<thread>.json` User Chat. The code keeps that control plane separate and gives it no tools (`project-chats.md`, `core/coord/src/lib.rs`, `ui/src/state/projectChat.ts`).
- [x] **HOW â€” remote wording**
  - â€œThere are two ways, and both use SSHâ€ is immediately contradicted by the later LAN option. Say there are two server/agent placements and a separate, optional unencrypted LAN page route (`server-api.md`, `ui/src/shell/App.tsx`).
- [x] **HOW â€” instructions versus guarantees**
  - â€œThe agent reads [notes] before each taskâ€ and related strong language should be â€œthe generated card rules instruct it toâ€; the runtime supplies the paths and rules but does not enforce model behaviour (`core/coord/src/lib.rs` `card_rules`, `context/plan.md` Not verified).
- [x] **HOW â€” CLI scope**
  - â€œaic lets another program do what you do on the pageâ€ overstates it. It can drive the listed HTTP operations, but cannot create projects, start the server or use every page setting (`core/cli/src/main.rs`).
- [x] **HOW â€” proven state**
  - â€œEverything ... only a stand-inâ€ and the three-item conclusion are outdated/incomplete. The real-engine first conversation is recorded, and `context/plan.md` lists more remaining checks including gateway tools, Linux, SSH, model compliance, portable download and certificates.

### Flow claims missing from the checked code

- [x] **Provider sign-in and gateways**
  - `provider-login.md` and the provider routes in `server-api.md` describe work that is not present: `core/server/src/http.rs` has no `/api/providers` or gateway routes. The dialog and client exist, so the Settings entry shows a server error. Leave provider sign-in/custom gateway operation out as a working feature.
- [x] **Approval gate timing and default**
  - `approvals.md` describes an action gate and an Assisted default, but `Runtime` creates `ApprovalGate` in `Auto`, receives `ToolStarted` before requesting approval, and only acts on a rejection by aborting; the tool is not held before it starts (`core/server/src/runtime.rs`). The documents will describe only that truthful behaviour.
- [x] **Approval mode persistence**
  - `approvals.md`/`server-api.md` say the selected mode is persisted in `server-settings.json`, but the route currently only calls in-memory `ApprovalGate::set_mode` (`core/server/src/http.rs`); omit persistence claims.
- [x] **Auto-arrange**
  - `ui.md` says **Auto-arrange** changes the fixed card layout and **Fit cards** only fits the view, but both Board handlers currently call `fitCards`; cards are always arranged by the render tree (`ui/src/cards/Board.tsx`). Do not claim the missing distinct arrange operation.
- [x] **Dependency DAG enforcement**
  - `assign-and-report.md`'s decision says dependency cycles are rejected, but `validate_dependencies` is only called by tests; no runtime/store/HTTP path enforces it (`core/coord/src/lib.rs`, `assign-and-report.md` open question). Leave dependency guarantees out of the usage guides.

### Questions / issues with the brief

- [x] The brief's â€œDo not touch ... task briefsâ€ conflicts with AGENTS.md and this same brief's required Plan/Code/Result/Handover edits. I interpret it as â€œdo not edit other task briefsâ€; only this brief will be updated.
- [x] `aic --help` promises `--json` prints exactly one JSON value, but `command_media` prints `removed: <path>` as plain text even with `--json`. I plan to document the actual exception in the table and flag it in the handover; please correct that plan if the lead instead wants the flow promise documented.
- [x] The approval UI and flows expose modes, but the current runtime default/hook/persistence disagree as listed above. I plan to keep the usage advice to the narrower, checked rule â€œa rejection aborts the run; this is not a pre-start gateâ€ and ask the lead to resolve the flow/code disagreement separately.
- [x] The portable-engine code is now final; the write phase will verify it directly, and both requested help commands already succeeded without a wait/source fallback.

## Review of plan

Approved. Answers and one change of circumstance.

1. Yes: "do not touch the task briefs" means the other briefs. You edit this one.

2. `aic media ... rm` with `--json`. Document what the code does: say in the table that this one sub-command prints a plain line even with `--json`. List it in your handover as a fault for the lead to report; do not describe the promised behaviour as if it were true.

3. Approvals. Yes: keep to the checked rule (a rejected tool call aborts the run; it is not a gate before the tool starts; the mode starts as automatic and is not kept across a restart). Leave the flow and code disagreement to the lead.

4. Change of circumstance: the engine download task (m6-04) is now finished and verified, so its code is final. Check the engine section against the code like everything else (`core/pi/src/install.rs`, `core/pi/src/engine.rs`, `core/server/src/main.rs`, `core/server/src/http.rs`, the engine dialog `ui/src/shell/EngineInstallDialog.tsx`, `run.bat`) and do NOT add the `<!-- lead: confirm ... -->` comment. State what a human needs (Node.js 22.19 or newer and npm), where the copy goes, that nothing is downloaded until the button is pressed, the order in which the engine is chosen for a local card, and that it has only been run against a stand-in, never a real download. The warning about the portable copy's separate settings folder stays, prominently.

5. Provider sign-in stays described as not available yet.

## Result

Both checks exited 0. Real output:

```text
$ cargo run -q -p aic-cli -- --help
aic - client for the AI card server

Commands:
  aic projects                         List projects and card counts
  aic cards <project>                  List cards and their states
  aic send <project> <card> <message>  Send a message to a card
  aic status <project> <card>          Show card status, costs, tools, and plan
  aic read <project> <card>            Read the card's last reply
  aic read <project> <card> --since N  Read logged events after sequence N
  aic read ... --include-deltas      Include thinking_delta and text_delta events
  aic read ... --limit N             Cap returned events (default: 50)
  aic read ... --raw                 Do not truncate large tool outputs
  aic media <project> [--set DIR]    Show or set the Media Viewer folder and list files
  aic media <project> add <name> <file>
                                     Write a media/HTML/text file into the Media Viewer folder
  aic media <project> rm <path>      Remove a file from the Media Viewer folder
  aic card-add <project> <name> [--parent ID] [--model M]
                                     Create a new card in the project
  aic prompt-set <project> <card> <text>
                                     Write a card's system prompt
  aic model-set <project> <card> <provider/id>
                                     Set a card's model
  aic reset <project> <card>         Start a fresh session (keeps notes, plan, scripts)
  aic wait <project> [--timeout S]   Wait until no card in the project is running
  aic stop <project> <card>            Abort the card's run and keep the agent running
  aic chat list <project>              List User Chat threads
  aic chat new <project> [title]       Create a User Chat thread
  aic chat read <project> <chat>       Read messages and thinking from a User Chat thread
  aic chat send <project> <chat> <msg> Send a message to a User Chat thread
  aic chat rename <project> <chat> <t> Rename a User Chat thread
  aic chat model-set <p> <chat> <m>    Set a User Chat thread's model (or 'default')
  aic chat thinking-set <p> <chat> <l> Set a User Chat thread's thinking level (or 'default')
  aic chat stop <project> <chat>       Abort an active run on a User Chat thread
  aic chat context <project> <chat>    Show User Chat system prompt and snapshot
  aic chat delete <project> <chat>     Delete a User Chat thread

Options:
  --help, -h             Print this help
  --json                 Print exactly one JSON value
  --wait                 Wait for send to settle (default timeout: 600 seconds)
  --timeout SECONDS      Set the wait timeout
  --since N              Read events after sequence N
  --include-deltas       Include thinking_delta and text_delta events in --since
  --no-thinking          Omit saved thinking text in 'aic chat read'
  --server URL           Use this server address
  --token TOKEN          Use this access token

Server:
  1. --server and --token options
  2. AIC_SERVER and AIC_TOKEN environment variables
  3. server.json in AIC_HOME or .aic in the home folder

Exit codes:
  0  Success
  1  Server refused the request
  2  Usage error
  3  Server could not be reached or no server was found
  4  Wait timed out
  5  The card's model call failed during a wait
```

```text
$ cargo run -q -p aic-server -- --help
Usage:
  aic-server [--port N] [--root DIR] [--ui DIR] [--lan | --no-lan] [--debug-dir DIR] [--engine-command CMD...] [--engine-install-command CMD...]
  aic-server check [--engine-command CMD...] [--model M] [--out FILE]

Options:
  --port N                  Listening port (default 8790)
  --root DIR                Store root (default: the aic store root)
  --ui DIR                  Built UI folder
  --lan                     Allow other devices on the network to connect
  --no-lan                  Listen only on loopback
  --debug-dir DIR           Write a searchable debug log under DIR
  --engine-command CMD...   Command used to start the agent engine
  --engine-install-command CMD...
                            Command used to install the portable agent engine
  --model M                 Model for the check command
  --out FILE                JSONL output for the check command (default: engine-check.jsonl)
  -h, --help                Show this help

Examples:
  aic-server --engine-command agent-engine
  aic-server --engine-command cmd /c agent-engine
```

## Handover

Done:

- Rewrote `README.md`, `skills/aic/SKILL.md` and `context/how-it-works.md`.
- Added `context/using-grid.md` and linked it from the README.
- Checked the engine download, UI menus, CLI/server help, runtime approval and hand-off behaviour, and the blocked provider routes before writing.
- Kept the underlying engine product name out of document prose.
- Both required checks passed with exit 0.
- Model that wrote the documents: `mai-code-2`.

Left:

- Lead review and final search for any command/option and product-name regression.
- The lead should report the known faults and flow/code disagreements below in the relevant work stream.

Faults and flow-versus-code disagreements:

- `aic media rm <path> --json` prints `removed: <path>` as plain text, despite the general JSON promise. Checked in `core/cli/src/main.rs`.
- Provider sign-in and custom-gateway flows/routes are not present in the server; only the engine routes and an unserved UI entry/client exist. Checked in `core/server/src/http.rs` and `ui/src/shell/ProviderLoginDialog.tsx`.
- Approval timing differs from `context/flows/approvals.md`: `ToolStarted` is received and the tool is already underway before the asynchronous approval is created; rejection aborts the run. Checked in `core/server/src/runtime.rs`.
- The runtime starts approval mode as automatic, while `ApprovalGate::default` and the flow describe assisted mode. Checked in `core/server/src/runtime.rs` and `core/server/src/approvals.rs`.
- Approval-mode changes are only in memory; the route does not persist `server-settings.json` as the flow says. Checked in `core/server/src/http.rs` and `core/server/src/approvals.rs`.
- The UI flow says Auto-arrange chooses layout, but both **Auto-arrange** and **Fit cards** call the same `fitCards` function. Checked in `ui/src/cards/Board.tsx`.
- Dependency-cycle validation exists only in `validate_dependencies`; no store, HTTP or runtime path calls it for card dependencies. Checked in `core/coord/src/lib.rs`.

Surprised by:

- The final engine download is complete, but the CLI still has the one plain-text `media rm --json` exception.
- The page's provider and approval interfaces are ahead of the corresponding server behaviour.

