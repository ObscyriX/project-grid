# How to read this debug log

This folder is one run of aic in debug mode. Do not read the files from top to bottom. Search them.

## The files

| File | What it holds | When to open it |
|---|---|---|
| `errors.jsonl` | Only what went wrong: entries of level `warn` and `error` | First, always |
| `all.jsonl` | Every entry, in order | To see what led up to an error |
| `engine/<project>.<card>.jsonl` | Everything one card and its engine (Pi) said to each other | When a card misbehaves and the error does not say why |

Every line is one JSON object. Nothing spans two lines.

## A line of `all.jsonl` and `errors.jsonl`

```
{"seq":41,"ts":"2026-12-19T09:14:03.120Z","level":"error","area":"engine","event":"engine.exit","project":"demo","card":"main","msg":"...","data":{...}}
```

- `seq` counts every line written to any file of this run. A line in `errors.jsonl` has the same `seq` in `all.jsonl`, and lines of an engine file fit between them by `seq`.
- `event` is a fixed name. `area` is its first part: `server`, `http`, `card`, `engine`, `handoff`, `device`, `git`.
- `project` and `card` are IDs, or `null`.
- `data` has the details. Its keys depend on the event.

## A line of an engine file

```
{"seq":37,"ts":"...","dir":"from","record":{...}}
```

`dir` is `launch` (the command that started the engine), `to` (sent to the engine), `from` (received from it) or `exit` (how it ended, with the last lines of its error output).

## How to find things

| Question | Search |
|---|---|
| What went wrong? | Read `errors.jsonl`. It is short. |
| What happened just before error number N? | In `all.jsonl`, the lines with `seq` a little below N. |
| Everything about one card | `"card":"<id>"` in `all.jsonl` |
| Everything of one kind | `"event":"<name>"`, or `"area":"<area>"` for a whole area |
| Which command started the engine? | `"event":"engine.launch"`. `data` has `program`, `args` and `cwd` |
| Why did an engine stop? | `"event":"engine.exit"`. `data` has `code` and `stderr` |
| Why did a card answer nothing? | `"event":"engine.model_error"`. `data.error` is what the provider said, `data.model` the model asked for |
| Why does a card show as failed? | `"event":"card.state"` with `"state":"failed"`. `data.detail` is the reason |
| Was a hand-off carried out? | `"area":"handoff"`. `handoff.rejected` gives the `reason` |
| Which request did the page make, and what came back? | `"event":"http.request"`. `data` has `method`, `path`, `status`, `ms` |
| What exactly did the engine send? | The card's engine file, lines with `"dir":"from"` |
| Could another machine be reached? | `"area":"device"` |

## The events

| Event | Means |
|---|---|
| `server.start`, `server.lan`, `server.stop` | The program started listening, network access changed, the program is stopping |
| `http.request` | One call to the API was answered |
| `http.ws_open`, `http.ws_close` | A page connected to or left the live events |
| `git.action` | A git button ran |
| `card.start`, `card.stop` | A card's agent is being started, or asked to stop |
| `card.state` | A card's state changed: `stopped`, `idle`, `running` or `failed` |
| `card.restart` | An agent on another machine dropped and is being started again |
| `engine.launch`, `engine.exit` | The engine's program was started, or ended |
| `engine.error` | A call to the agent failed |
| `engine.model_error` | The model call of a run failed (a 404 from the gateway, for example); the agent itself is fine |
| `handoff.assign`, `handoff.report` | A lead gave a worker a task; the worker's result went back |
| `handoff.rejected` | A lead's block was not carried out |
| `handoff.new_card` | A lead added a card |
| `device.read`, `device.write` | A file was read or written on a card's machine |
| `device.check` | A machine was tested |

## What is not here

The access token is replaced by `<hidden>` wherever it would appear. Everything else the agents read and wrote is here in full, so treat this folder as private.