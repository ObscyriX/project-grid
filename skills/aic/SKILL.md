---
name: aic
description: Give a task to an agent card in a running aic server and read its answer, from the command line. Use when the user asks you to hand work to an aic card, check what a card is doing, or collect a card's result.
---

# Using aic from the command line

aic is a tool the user runs on this machine. It holds projects, and each project holds cards. A card is one coding agent with its own chat, instructions and working folder. The `aic` command lets you do what the user does on its page: list the cards, give one a task, wait, and read the reply.

## Before you start

- The aic server must already be running. You cannot start it, and you cannot create projects or cards; the user does that on the page. If a command exits with code 3, tell the user the server is not running and stop.
- `aic` may not be on the PATH. If it is not found, ask the user where it is; in the tool's own repository it is `target/release/aic` (`aic.exe` on Windows).
- On the same machine as the server, `aic` finds the server and its access token by itself. For a server elsewhere, set `AIC_SERVER` and `AIC_TOKEN`, or pass `--server URL --token TOKEN`. Never print the token or write it into a file.

## Commands

Add `--json` to any command to get exactly one JSON value on stdout. Use it whenever you read the output yourself.

| Command | What it does | With `--json` |
|---|---|---|
| `aic projects` | Lists projects | The project list; each has `id`, `running`, and nested `cards` |
| `aic cards <project>` | Lists a project's cards | `[{"id","name","parent","model","state","action"}]` |
| `aic send <project> <card> "<message>"` | Gives the card a message and returns at once | `{"ok": true}` |
| `aic send <project> <card> "<message>" --wait` | Sends, waits for the card to finish that run, prints its reply | `{"reply","state","seq","error"}`; `seq` is the `run_settled` event (so `read --since <seq>` may still include the trailing `state: idle` event); `error` is null unless the model call failed |
| `aic status <project> <card>` | What the card is doing now, its cost, its plan | The status (`last_seq`, `last_error`, etc.) with a `plan` list |
| `aic read <project> <card>` | The card's last reply | `{"reply"}` |
| `aic read <project> <card> --since N` | Logged events after number N (omits `thinking_delta`/`text_delta`, defaults to `--limit 50`, and truncates large tool output unless `--raw`; add `--include-deltas` for raw chunks) | The events |
| `aic media <project> [--set DIR]` | Reads or sets the project's Media Viewer folder path on the server and lists its image/audio/video/PDF files | `{"dir", "items": [{"name","path","kind","size_bytes"}]}` |
| `aic wait <project> [--timeout SECONDS]` | Waits until no card in the project is `running` (avoids manual polling loops) | `{"project", "settled": true, "cards": {id: state}}` |
| `aic card-add <project> <name> [--parent ID] [--model M]` | Creates a new card in the project | The new card |
| `aic prompt-set <project> <card> <text>` | Writes a card's system prompt | `{"ok": true}` |
| `aic model-set <project> <card> <provider/id>` | Sets a card's model | `{"ok": true}` |
| `aic reset <project> <card>` | Starts a fresh session while keeping notes, plan, and scripts | The card's status |
| `aic stop <project> <card>` | Ends the run in progress and waits briefly for it to settle; the agent stays ready for another task | The status |

`<project>` and `<card>` are the `id` values from `aic projects` and `aic cards`, not the display names.

A card's `state` is one of `stopped` (no agent yet; sending a message starts it), `idle` (ready), `running` (working) or `failed` (see `detail` in the status).

## The usual sequence

```
aic projects --json
aic cards <project> --json
aic send <project> <card> "Add a retry to the upload function in src/upload.py and run its tests." --wait --timeout 1800 --json
```

Write the message the way you would brief a colleague who cannot see your conversation: what to do, where, and how to tell it is done. The card does not know what you and the user have discussed.

`--wait` gives up after 600 seconds unless you pass `--timeout SECONDS`. A timeout (exit code 4) does not stop the card; it is still working. Check on it with `aic status`, and collect the result later with `aic read`.

## A card that hands work to other cards

A card with no parent can be a lead that passes tasks to worker cards. `--wait` returns when the lead finishes the reply in which it hands the work out, which is before the workers have done anything. To get the final result:

1. Send with `--wait` and keep the `seq` from the answer.
2. Run `aic cards <project> --json` every 20 to 30 seconds until no card is `running`.
3. Run `aic read <project> <lead> --json` for the lead's last reply, or `aic read <project> <lead> --since <seq> --json` for everything that happened after your message.

## Exit codes

| Code | Meaning | What to do |
|---|---|---|
| 0 | Done | |
| 1 | The server refused; the reason is on stderr | Read it. An unknown project or card usually means a wrong `id` |
| 2 | Wrong usage | Run `aic --help` |
| 3 | The server cannot be reached | Tell the user; do not retry in a loop |
| 4 | `--wait` ran out of time | The card is still working; check `aic status` |
| 5 | The card's model call failed during a `--wait`; the provider's words are on stderr and in `error` of the JSON | Tell the user. The card itself is fine, but its model is not answering (a wrong model name, no access, a gateway fault). Do not resend in a loop |

When `--json` is passed and a command fails, the error is printed to stderr as `{"error": "<text>"}`.

## Care

- A card runs shell commands and edits files in its working folder, with the user's permissions. Send it only work the user asked for.
- `aic stop` ends the card's current run. Do not stop a card you did not give work to unless the user asks.
- Cards cost the user money per message. Do not poll faster than you need, and do not send the same task twice because the first is slow.