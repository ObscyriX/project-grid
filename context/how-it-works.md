# How Grid works

This is a short tour in plain words. For exact routes, rules and implementing files, read [the flows](flows/).

## The idea

You work with AI agents through **cards**. A card has its own chat, model, system prompt, notes, plan and working folder. Use one card as an ordinary assistant, or give a lead card several worker cards.

The page watches all the cards on a canvas. You can open any card to read its conversation or send it another message.

Each project also has a separate **User Chat**. It is a control view for questions about the project and for creating a worker. It is not a repository agent and has no tools. The **Tasks** tab shows work, plans and assignments without making extra model calls.

## The pieces

```text
you, in a browser
       |
    the page
       |
    the server
       |
    agent engine, once per working card
       |
    model provider or gateway
```

The page draws the state and sends user actions to the server.

The server keeps projects, card sessions, events, notes and plans. It starts and stops agent processes, carries out hand-offs and serves the built page.

The agent engine sends messages to the chosen model. When the model asks to use tools, the engine performs those tool calls with the permissions of the process that started it. Grid translates and records the resulting events.

For a local card, a human `--engine-command` wins first. A ready portable copy under Grid's data root is next. The engine command on PATH is last. Remote cards use the engine configured on their own device.

## The portable engine

Grid can download a pinned portable engine from **Settings → Agent engine**. The human must have Node.js 22.19 or newer and npm. Opening the status or starting the server does not download anything. The download begins only after the human presses the button and the server accepts the install request.

The runtime goes to `<root>/engine/runtime`. Its settings live separately in `<root>/engine/agent`.

That separation matters. The portable engine does not see the provider or gateway settings of an engine already installed on PATH. Provider sign-in from the page is not built yet, so configure providers in the engine itself and be careful before making the portable copy become the preferred local engine.

Removing the portable runtime keeps the separate agent settings. Re-installing therefore does not clear them. Nothing is installed or removed on a remote device.

## A card turn

When you send a card a message:

1. The server starts the card's agent if it is not already alive.
2. The card receives its chosen model, reasoning effort, tools, working folder, system prompt and relevant skill folders.
3. The engine receives the message and begins a run.
4. The server numbers every event as it arrives: text, thinking, tools, usage, model errors and state.
5. The event log is saved, sent to the live page connection and folded into the card view.
6. A settled run becomes idle. A stopped agent or a crash has the matching stopped or failed state.

The numbered log lets the page reconnect and ask for everything after its last number. A page reload does not lose completed events.

## A lead and its workers

A lead is a card with worker cards below it. The server adds hand-off rules to that card's system prompt. The lead can write a marked `aic-assign` block naming one worker and a self-contained task.

Several blocks in one finished lead reply start at the same time. The rules tell the lead to give parallel workers non-overlapping files, or separate worktrees. Ordered work needs one assignment, a report, and then the next assignment.

A fresh assignment clears the worker's chat session. It keeps the worker's notes, detailed notes, plan and scripts.

When a worker settles, the server sends its report to the lead as an ordinary message. The report says how many sibling workers are still running. A worker's response is never searched for new assignment blocks, so a worker cannot hand work onward.

A lead may make 20 assignments by default before a human message resets the count. This is a hand-off limit, not a task retry rule.

## What each card keeps

The server gives every card paths for these plain files:

- `prompt.md` — the card's own instruction text;
- `notes.md` — short purpose, state, decisions, reasons and next step;
- `notes-detail.md` — dated detailed findings;
- `plan.md` — a checklist for multi-step work;
- shared and private `scripts` folders;
- local project `memory.md`, when present.

The generated card rules tell the agent to read and maintain these files. They are useful hand-over files, but the runtime cannot force a model to update them correctly.

The server also keeps the assembled `system-prompt.md`, the numbered card event log and the engine session data. A fresh card session clears chat history but keeps the hand-over files.

## Project memory and shared scripts

Project memory holds durable facts and decisions for local cards. Shared scripts belong to the project. A card's own scripts belong only to that card. The card rules tell local cards where both script folders are.

Remote cards do not automatically receive a copy of the local project's memory. Their notes, detailed notes and plan can be brought home before a Git action.

## User Chat

Project User Chat threads live separately from card sessions. They are stored as project chat JSON files and remain available after the panel is hidden or the browser reconnects.

The server gives User Chat:

- a bounded snapshot of card identity, state, errors, plans and project memory;
- a short system prompt;
- no agent tools.

User Chat may explain that snapshot and create a worker card through a valid server-owned action. It cannot run shell or file tools, edit repository code, change a card, stop a card, reset a card or wait for work. Use cards for execution.

The **Tasks** tab reads card state and saved assignments. It does not make another model call.

## Settings and themes

The machine-wide Settings menu has:

- **Appearance** — Light, Dark or System;
- **Agent engine**;
- **Provider sign-in**;
- **Network access**.

Appearance is saved in the browser. A new browser starts on System.

The Project menu contains project actions and Project devices. It keeps project settings separate from settings of the machine running Grid.

## Approval requests and repeated tools

Approval mode is global for the current server process. It starts in automatic mode and a mode change is not restored after a server restart.

The runtime receives a `ToolStarted` event after the engine has begun the tool call. When a policy asks for a human decision, Grid records an approval request. A rejection aborts the current run. An approval is therefore not a gate that prevents the tool from starting.

Eight identical tool calls in a row trigger the loop guard and abort the run.

## Where things are saved

The Grid root is `AIC_HOME`, or `.aic` in the user's home folder. It contains:

- `server.json`, for the current server address and token;
- `server-settings.json`, for the network choice;
- `engine/runtime` and `engine/agent` for the optional portable copy;
- `projects/<project>/project.json` and each card's files;
- `projects/<project>/chats` for project chats and card sessions;
- project and card scripts.

A project's configured working folder is separate from those metadata files. That working folder is where an agent runs and can edit files. A default project working folder is created under the project's Grid folder, but a human can choose another location.

## Remote cards

The server can start a card on a configured remote device through SSH. The engine must already be installed there, and SSH must work without a password prompt. Grid does not install the engine or store a password.

The remote card receives its instructions and hand-over files under the remote user's `.aic` project tree. If the remote process ends unexpectedly, Grid tries to start it again after 2, 5 and 10 seconds. The run that was in progress is lost, but the session is reused.

## Network access

By default, the server listens on loopback. **Settings → Network access** can also open each current IPv4 network address.

This connection is plain HTTP. The access token, page data and messages are not encrypted. Anyone who can observe the network can take the token and run commands through the agents. Use SSH port forwarding when the network is not fully trusted.

## Models, waiting and failure

The model picker starts from the models reported by the card's engine. A failed model call remains visible on the card with the provider's own text until the next run begins.

While a run waits for its first response, the page counts the wait and offers Stop. The finished page view keeps token and speed information.

An agent run can fail, stop or time out. A card model failure does not mean the agent process itself has died. The card's state and last error tell the two cases apart.

## Debugging

Start `aic-server` with `--debug-dir DIR`. Each run gets:

- `errors.jsonl`;
- `all.jsonl`;
- one `engine/<project>.<card>.jsonl` file per card that starts.

The access token is hidden. Other agent inputs and outputs are not, so keep the folder private. Start with `errors.jsonl`, then search the other files by project, card or event name.

## Other tools

`aic` gives shell tools and other agents a command-line client. It can list projects and cards, send and read messages, add cards, change prompts and models, reset or stop runs, manage media, wait for a whole project, and drive User Chat.

It cannot start the server, create a project, switch network access or call page-only settings. The complete contract is in [the aic skill](../skills/aic/SKILL.md).

## What has and has not been proven

A real engine has completed one first chat, streamed a reply and listed a large model catalogue. That run found and fixed one failed-model display problem.

The following have not been proven:

- real-engine tool calls, card hand-offs, notes, plans and engine retries;
- real-engine behaviour for a failed reply shape;
- building or running the Linux-only code;
- a real SSH session, especially remote Windows forms;
- whether a gateway passes tool calls;
- the model picker with the full real catalogue;
- several page dialogs and stop controls by hand;
- a browser on a second device through network access;
- a device Test against an SSH host that answers;
- remote restart, file sync and scripts over real SSH;
- that real models follow the generated rules;
- the portable engine against a real package registry download;
- the accepted form of one provider's stored token;
- when a running process re-reads changed credentials;
- whether a custom provider key in the portable settings file is accepted;
- system-certificate handling on every Node.js 22.19-or-newer release;
- portable download, provider and certificate work on Linux.

Provider sign-in is a separate limit: it is not merely unverified; its server routes are blocked and not built. The page entry currently cannot work.
