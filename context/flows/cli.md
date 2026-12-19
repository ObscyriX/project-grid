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
   | `aic projects` | One line per project: ID, name, group, number of cards | The server's project list |
   | `aic cards <project>` | One line per card: ID, name, state, what it is doing | `[{"id","name","parent","model","state","action"}]` |
   | `aic send <project> <card> <message>` | Gives the card the message | `{"ok": true}` |
   | `aic send ... --wait [--timeout SECONDS]` | As above, then waits until that run settles or the card stops or fails, and prints the card's last reply | `{"reply","state","seq"}` |
   | `aic status <project> <card>` | State, action, cost, tokens, running tool calls and plan items | The card's status with a `plan` list added |
   | `aic read <project> <card>` | The card's last reply | `{"reply"}` |
   | `aic read ... --since N` | One line per logged event after number N | The events |
   | `aic stop <project> <card>` | Ends the run in progress; the agent stays running | The card's status |

   - `--wait` notes the card's last event number before sending, then reads the events after it every 200 ms until one is `run_settled`, or a `state` of `stopped` or `failed`. The reply is the text of the last `assistant_message` among them. The default time limit is 600 seconds.
   - When the run a `--wait` is waiting for has a `model_error` event, the model call failed: the error text goes to stderr as `aic: the model call failed: <text>`, the exit code is 5, and with `--json` the answer is `{"reply", "state", "seq", "error"}`, where `reply` is `null` unless some text arrived first. Without a failure, `error` is `null`.
   - `aic status` shows the card's last model error on a line of its own when there is one.
   - `aic --help` (or `-h`) prints every command with its arguments, every option, and the three ways the server is found, and exits 0 without contacting a server.
   - Fails: exit 1 with the server's error; exit 2 with a usage line for an unknown command or missing argument; exit 3 when the connection fails; exit 4 on a `--wait` timeout.

The same commands are described for a calling agent in `skills/aic/SKILL.md`. When a command, option or exit code here changes, that file changes with it.

## Tests

- `core/cli/tests/cli.rs`: each command, as text and as JSON, against a real server started inside the test with the fake Pi; the three ways of finding the server; each exit code, including a failed model call during a wait.

## Decisions

- 2026-12-19 [active] The command line is the way in for other tools in version 1. An MCP server would be another thin client of the same API.
- 2026-12-19 [active] A failed model call has its own exit code. A script or another agent that waits for a card must be able to tell "the card answered nothing" from "the model was never reached".
- 2026-12-19 [active] `aic stop` ends the run, not the agent's process, because a caller that stops a task usually wants to give the card another one.
