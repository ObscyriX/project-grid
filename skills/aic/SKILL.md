---
name: aic
description: Drive cards and project User Chat in a running Grid server, from the command line. Use when the user asks you to give work to a card, add a card, check progress, collect a result, manage media, or operate a User Chat thread.
---

# Use Grid from the command line

`aic` is a client of a running Grid server. A project contains cards. A card is one agent session with its own model, chat, prompt, notes, plan and working folder.

Use this skill only for work the user asked you to do. It can list, create and change cards, but it cannot create a project or start the server. Do not switch network access or attempt provider sign-in from the command line; provider sign-in is not built on the server yet.

## Before you start

The server must already be running. On the same device, `aic` finds it in this order:

1. `--server URL` and `--token TOKEN`;
2. `AIC_SERVER` and `AIC_TOKEN`;
3. `server.json` in `AIC_HOME`, or `.aic/server.json` in the user's home folder.

If a command exits with code 3, tell the user the server cannot be found or reached and stop. Do not print the token and do not save it in a file.

`<project>`, `<card>` and `<chat>` are IDs, not display names. Get them with `aic projects`, `aic cards` and `aic chat list`.

`aic` may not be on PATH. In this repository its release command is `target/release/aic` on Unix-like systems and `target\release\aic.exe` on Windows.

## Commands and JSON

Add `--json` when another agent or script will read the answer. Except for `aic media rm`, noted below, successful commands print one JSON value.

| Command | What it does | With `--json` |
|---|---|---|
| `aic projects` | Lists project IDs, names, groups, card counts and running state | The server's project list, with nested cards |
| `aic cards <project>` | Lists one project's cards and live state | `[{"id","name","parent","model","state","action"}]` |
| `aic send <project> <card> <message>` | Sends a message and returns at once | `{"ok":true}` |
| `aic send <project> <card> <message> --wait [--timeout SECONDS]` | Waits until that run settles, the card stops or the card fails | `{"reply","state","seq","error"}`; `seq` is the settling event |
| `aic status <project> <card>` | Shows state, action, cost, tokens, running tools, plan and the last model error | The card status plus a `plan` list |
| `aic read <project> <card>` | Reads the last reply | `{"reply"}` |
| `aic read <project> <card> --since N [--include-deltas] [--limit M] [--raw]` | Reads logged events after N; deltas are omitted by default, the default limit is 50, and tool output is truncated at 400 characters unless `--raw` | The event envelopes |
| `aic media <project> [--set DIR]` | Shows or sets the project's Media Viewer folder, then lists supported files | `{"dir","items":[{"name","path","kind","size_bytes"}]}` |
| `aic media <project> add <name> <file>` | Reads a local text, HTML or media file and saves it in the project's Media Viewer folder | `{"name","path","kind","size_bytes"}` |
| `aic media <project> rm <path>` | Removes a file inside an allowed Media Viewer folder | This sub-command currently prints the plain line `removed: <path>` even with `--json` |
| `aic wait <project> [--timeout SECONDS]` | Waits until no card in the project is `running` | `{"project","settled":true,"cards":{<id>:<state>}}` |
| `aic card-add <project> <name> [--parent ID] [--model M]` | Creates a root card, or a worker when `--parent` is given | The new card |
| `aic prompt-set <project> <card> <text>` | Replaces the card's own prompt file | `{"ok":true}` |
| `aic model-set <project> <card> <provider/id>` | Sets a card model | `{"ok":true}` |
| `aic reset <project> <card>` | Starts a fresh session while keeping notes, plan and scripts | The card status |
| `aic stop <project> <card>` | Aborts the active run, waits briefly for it to settle and leaves the agent available | The card status |
| `aic project-delete <project>` | Deletes the whole project; the server stops its cards first. The working folder is untouched. Irreversible | `{"ok":true}` |
| `aic chat list <project>` | Lists User Chat threads, newest updated first | The thread summaries |
| `aic chat new <project> [title]` | Creates a User Chat thread | The new thread |
| `aic chat read <project> <chat> [--limit N] [--no-thinking]` | Reads one thread; `--limit` returns its tail and `--no-thinking` omits saved thinking | The thread |
| `aic chat send <project> <chat> <message>` | Sends one User Chat message and waits for the saved result | The updated thread |
| `aic chat rename <project> <chat> <title>` | Renames a thread | The updated thread |
| `aic chat model-set <project> <chat> <provider/id\|default>` | Sets the thread model, or restores its default | The updated thread |
| `aic chat thinking-set <project> <chat> <level\|default>` | Sets its reasoning effort, or restores the default | The updated thread |
| `aic chat stop <project> <chat>` | Aborts an active User Chat turn | `{"aborted":true}` or `{"aborted":false}` |
| `aic chat context <project> <chat>` | Shows the read-only system prompt and project snapshot supplied to that chat | `{"system_prompt","snapshot"}` |
| `aic chat delete <project> <chat>` | Deletes a User Chat thread | `{"ok":true}` |
| `aic task group add <project> <name> [--archive-hours N]` | Creates a task group | Exact server `TaskGroup` |
| `aic task group list <project> [--archived]` | Lists task groups | `{"groups":[TaskGroup]}` |
| `aic task group show <project> <group>` | Shows a group and its tasks | Exact server `TaskGroup` |
| `aic task group restore <project> <group>` | Restores an archived group | Exact server `TaskGroup` |
| `aic task add <project> <group> <title> --kind ai\|command [--target any\|card] [--details TEXT] [--depends ID...] [--related ID...] [--order N] [--sequence] [--command TEXT\|--script NAME] [--cwd DIR] [--timeout SECONDS]` | Creates a task; `source:"cli"` is always sent | Exact server `Task` |
| `aic task list <project> [--group ID] [--state STATE] [--archived]` | Lists tasks | `{"tasks":[Task]}` |
| `aic task show <project> <task>` | Shows one task | Exact server `Task` |
| `aic task link <project> <task> <dependency>` | Adds a task dependency | Exact server `Task` |
| `aic task done <project> <task>` | Marks a task done | Exact server `Task` |
| `aic task retry <project> <task>` | Makes a failed task eligible again | Exact server `Task` |
| `aic task skip <project> <task>` | Skips unfinished work | Exact server `Task` |
| `aic task archive <project> <group>` | Archives a fully terminal group | Exact server `TaskGroup` |
| `aic task question list <project> [--card ID] [--state open]` | Lists question cards | `{"questions":[TaskQuestion]}` |
| `aic task question show <project> <question>` | Shows one question card | Exact server `TaskQuestion` |
| `aic task question answer <project> <question> --answer N=TEXT [--answer N=TEXT ...]` | Answers every item in item order | `{"question":TaskQuestion,"task":Task|null}` |
| `aic task question answer <project> <question> --skip` | Uses every stored recommendation | `{"question":TaskQuestion,"task":Task|null}` |

The parser also accepts these options:

| Option | Use |
|---|---|
| `--help`, `-h` | Print the complete help and exit 0 without contacting a server. |
| `--json` | Use JSON output. |
| `--wait` | Wait for `send` to settle; default timeout 600 seconds. |
| `--timeout SECONDS` | Change the timeout for `send --wait` or `aic wait`. |
| `--since N` | Start a card event read after sequence N. |
| `--include-deltas` | Include `thinking_delta` and `text_delta` in an event read. |
| `--limit M` | Limit a `read --since` result or a User Chat read tail. |
| `--raw` | Do not truncate large `tool_output` or `tool_finished` text. |
| `--no-thinking` | Omit saved thinking from `aic chat read`. |
| `--server URL`, `--token TOKEN` | Give the server location and access token explicitly. |
| `--set DIR` | Set the Media Viewer folder for `aic media`. |
| `--parent ID`, `--model M` | Give a parent and/or model to `aic card-add`. |
| `--kind ai\|command` | Select the task kind; task creation requires this option. |
| `--target ID\|any` | Target an AI or runner card, or use `any`. |
| `--details TEXT` | Set the task details. |
| `--depends ID...`, `--related ID...` | Add repeated dependency or related-task IDs. |
| `--order N`, `--sequence` | Set task order or depend on the previous task in the requested group. |
| `--archive-hours N` | Set a group's archive delay. |
| `--command TEXT`, `--script NAME` | Supply exactly one command source for a command task. |
| `--cwd DIR`, `--timeout SECONDS` | Set command working directory and a positive timeout. |
| `--group ID`, `--state STATE`, `--archived` | Filter task lists or include archived groups. |
| `--answer N=TEXT`, `--skip`, `--card ID` | Answer question items, use recommendations, or filter questions by card. |

The CLI sends long `<message>`, `<text>` and title values by joining the remaining command-line words. Quote them in a shell when they contain spaces.

## One card

Discover first:

```text
aic projects --json
aic cards <project> --json
```

Then send one self-contained brief:

```text
aic send <project> <card> "Change src/example.ts to do the requested work. Run the focused tests and report what changed." --wait --timeout 1800 --json
```

State what to do, where to work, what output to make and what to report. The card cannot see this agent's conversation.

`send --wait` returns after that run settles, or with an exit code for timeout or model failure. A timeout does not stop the card. Check `aic status`, then collect the reply later with `aic read`.

## A lead and its workers

`send --wait` on a lead can return as soon as the lead has handed out work. Its workers may still be running.

Use this sequence:

```text
aic send <project> <lead> "<self-contained task>" --wait --timeout 1800 --json
aic wait <project> --timeout 3600 --json
aic read <project> <lead> --json
```

Keep `seq` from the first JSON result if you need the later trail:

```text
aic read <project> <lead> --since <seq> --json
```

Use `aic wait`, not a polling loop over `aic cards`. It asks until no card in the project reports `running`, then prints every card's final state. If the wait times out, work may still be running.

When asking a lead to work in parallel, give it separable work and tell it to assign non-overlapping files to workers. For ordered work, tell it to wait for one report before assigning the next task.

## User Chat

User Chat is the project's control plane, not a card:

```text
aic chat list <project> --json
aic chat new <project> "Review" --json
aic chat send <project> <chat> "Show the status of every card." --json
```

It can inspect the supplied project snapshot and create a worker card through the server's supported action. Its engine gets no tools. Do not ask it to edit files, run shell commands, change a card, stop a card, reset a card or wait for a task. Use a card and the card commands for execution.

## Exit codes

| Code | Meaning | What to do |
|---|---|---|
| `0` | Success | Continue or report the result. |
| `1` | The server refused the request | Read the server's message. A wrong ID often causes this. |
| `2` | Wrong usage | Run `aic --help` and correct the command. |
| `3` | The server was not found or could not be reached | Tell the user and stop; do not retry in a loop. |
| `4` | A wait timed out | The card or project may still be working. Check status, then read later. |
| `5` | A model call failed during `send --wait` | Tell the user. The provider's words are on stderr and in `error`; do not resend in a loop. |

With `--json`, normal command errors are written to stderr as `{"error":"<text>"}`. A successful `send --wait` JSON result contains `"error":null` unless a model error occurred.

## Care

- A card has shell and file permissions from the user's environment. Send only work the user authorised.
- `card-add`, prompt/model changes, reset, stop, deletion and media changes are mutating actions. Use them only for the requested work.
- `project-delete` permanently removes the project's folder with every chat, note, plan, script and task history, and cannot be undone. Use it only when the user explicitly asked to delete that project, and confirm the project ID first.
- `reset` clears a card's chat session but keeps notes, plan and scripts. `stop` aborts a card run but keeps its agent available.
- Avoid duplicate tasks and fast polling. Work may use tokens or paid model calls, and a slow answer is not a reason to send it twice.
- Do not stop a card that another task is using unless the user asks or the plan requires it.
- Keep server, provider and gateway tokens private.
- Task commands are HTTP clients only. They never open `tasks.db`; command tasks created with `aic task add` use `source:"cli"` and the server approval gate.
- For command tasks use exactly one of `--command TEXT` or `--script NAME`. `--cwd` and `--timeout` set only command execution. Do not mix `--answer` and `--skip`.
