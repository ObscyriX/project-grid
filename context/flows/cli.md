# Flow: cli

**Purpose:** Let any tool with a shell (another agent, a script, a CI job) list projects and cards, give a card a task, check on it and read what it did.
**Starts at:** The command `aic`.
**Ends with:** Text or JSON on stdout and an exit code.
**Model:** mai-code-2-flash

All code is `core/cli/src/main.rs`. It is a client of the [server API](./server-api.md) and knows nothing about engines, devices or files on disk beyond `server.json`.

Exit codes: 0 done; 1 the server refused (its error text goes to stderr); 2 wrong usage; 3 the server cannot be reached; 4 a `--wait` ran out of time; 5 the card's model call failed during a `--wait`.

## Steps

1. **Find the server** — (`find_server`)
   - Does: takes the address and token from `--server` and `--token`, else from `AIC_SERVER` and `AIC_TOKEN`, else from `server.json` in `AIC_HOME` or in `.aic` in the home folder.
   - Fails: exit 3 with a message saying no server was found.

2. **Run a command** — (`main`, one function per command)

   | Command | Does | With `--json` |
   |---|---|---|
   | `aic projects` | Header + one line per project: ID, name, group, card count, running state | The server's project list (includes `running` and nested `cards`) |
   | `aic cards <project>` | One line per card: ID, name, state, what it is doing | `[{"id","name","parent","model","state","action"}]` |
   | `aic send <project> <card> <message>` | Gives the card the message | `{"ok": true}` |
   | `aic send ... --wait [--timeout SECONDS]` | As above, then waits until that run settles or the card stops or fails, and prints the card's last reply | `{"reply","state","seq","error"}` (`seq` is the `run_settled` event) |
   | `aic status <project> <card>` | State, action, cost, tokens, running tool calls (`-` when empty) and plan items | The card's status (`last_seq`, `last_error`, etc.) with a `plan` list added |
   | `aic read <project> <card>` | The card's last reply (`(no reply)` when empty) | `{"reply"}` |
   | `aic read ... --since N [--include-deltas] [--limit M] [--raw]` | One line per logged event after number N (omits `thinking_delta`/`text_delta` unless `--include-deltas`; defaults to `limit=50` and truncates large `tool_output`/`tool_finished` text to 400 chars unless `--raw`) | The events |
   | `aic media <project> [--set DIR]` | Shows or sets the project's saved Media Viewer folder path and lists its media/HTML/text files | `{"dir", "items": [{"name","path","kind","size_bytes"}]}` |
   | `aic media <project> add <name> <file>` | Writes a media, HTML, or text file into the project's Media Viewer folder | `{"name","path","kind","size_bytes"}` |
   | `aic media <project> rm <path>` | Removes a file inside the project's allowed media folders | `removed: <path>` |
   | `aic wait <project> [--timeout SECONDS]` | Waits until no card in the project is `running` | `{"project", "settled": true, "cards": {id: state}}` |
   | `aic card-add <project> <name> [--parent ID] [--model M]` | Creates a new card in the project | The new card |
   | `aic prompt-set <project> <card> <text>` | Writes a card's system prompt | `{"ok": true}` |
   | `aic model-set <project> <card> <provider/id>` | Sets a card's model | `{"ok": true}` |
   | `aic reset <project> <card>` | Starts a fresh session (keeps notes, plan, scripts) | The card's status |
   | `aic stop <project> <card>` | Ends the run in progress; waits briefly for `run_settled` (up to 5 s) so the returned state is settled; the agent stays running | The card's status |
   | `aic project-delete <project>` | Deletes the whole project; the server stops its cards first. Irreversible; the working folder is untouched | `{"ok": true}` |
   | `aic chat list <project>` | Lists User Chat threads (newest updated first) | The thread summaries |
   | `aic chat new <project> [title]` | Creates a new User Chat thread | The new thread |
   | `aic chat read <project> <chat> [--limit N] [--no-thinking]` | Prints messages (and saved thinking unless `--no-thinking`) in a User Chat thread; `--limit N` returns only the last N messages | The thread |
   | `aic chat send <project> <chat> <message>` | Sends a message to a User Chat thread and prints the assistant reply | The updated thread |
   | `aic chat rename <project> <chat> <title>` | Renames a User Chat thread | The updated thread |
   | `aic chat model-set <project> <chat> <provider/id\|default>` | Sets or clears a User Chat thread's model | The updated thread |
   | `aic chat thinking-set <project> <chat> <level\|default>` | Sets or clears a User Chat thread's reasoning effort | The updated thread |
   | `aic chat stop <project> <chat>` | Aborts an active run on a User Chat thread | `{"aborted": true/false}` |
   | `aic chat context <project> <chat>` | Shows the User Chat system prompt and project snapshot | `{"system_prompt","snapshot"}` |
   | `aic chat delete <project> <chat>` | Deletes a User Chat thread | `{"ok": true}` |
   | `aic task add\|list\|show\|link\|done\|retry\|skip\|archive ...` | Uses the exact task, group, sequence and question commands from [task queue](./task-queue.md) and [question cards](./question-cards.md) | The documented task, group or question JSON |

   - `--wait` notes the card's last event number before sending, then reads the events after it every 200 ms until one is `run_settled`, or a `state` of `stopped` or `failed`. The reply is the text of the last `assistant_message` among them. The default time limit is 600 seconds.
   - When the run a `--wait` is waiting for has a `model_error` event, the model call failed: the error text goes to stderr as `aic: the model call failed: <text>`, the exit code is 5, and with `--json` the answer is `{"reply", "state", "seq", "error"}`, where `reply` is `null` unless some text arrived first. Without a failure, `error` is `null`.
   - `aic status` shows the card's last model error on a line of its own when there is one.
   - `aic --help` (or `-h`) prints every command with its arguments, every option, and the three ways the server is found, and exits 0 without contacting a server.
   - CLI task creation sends `source:"cli"`. A command task then uses the approval gate, because an AI card with shell access can call the CLI; this is an accident guard, not a security boundary.
   - Fails: exit 1 with the server's error; exit 2 with a usage line for an unknown command or missing argument; exit 3 when no server is found or the connection fails; exit 4 on a `--wait` timeout. When `--json` is set, errors are printed to stderr as `{"error": "<text>"}`.

The same commands are described for a calling agent in `skills/aic/SKILL.md`. When a command, option or exit code here changes, that file changes with it.

## Tests

- `core/cli/tests/cli.rs`: each command, as text and as JSON, against a real server started inside the test with the fake Pi; the three ways of finding the server; each exit code, including a failed model call during a wait. `project-delete` removes the project through the server, so a later `aic projects` no longer lists it.
- `core/cli/tests/tasks.rs`: task/group/question/command grammar, exact JSON, `source:"cli"`, approval refusal, and existing exit codes.

## Decisions

- 2026-12-19 [active] The command line is the way in for other tools in version 1. An MCP server would be another thin client of the same API.
- 2026-12-19 [active] A failed model call has its own exit code. A script or another agent that waits for a card must be able to tell "the card answered nothing" from "the model was never reached".
- 2026-12-19 [active] `aic read --since` omits `thinking_delta` and `text_delta` by default (pass `--include-deltas` for raw chunks), so calling agents are not flooded by hundreds of per-token events.
- 2026-12-19 [active] `aic stop` waits up to 5 seconds for `run_settled` before returning status so callers immediately see `idle` rather than a transient `running`.
- 2026-12-19 [active] `find_server` must exit with code 3 when `server.json` is not found (currently a bug exits 1).
- 2027-01-01 [must] The CLI never opens `tasks.db`. It is an HTTP client, and command tasks it creates require the same pre-start approval as AI-created commands.
- 2027-01-02 [active] The human directed that the lead agent write the `project-delete` command itself, because the MAI Code models named in this file's header are not configured on this machine. This applies to that command only.
