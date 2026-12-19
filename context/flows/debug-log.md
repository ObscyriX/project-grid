# Flow: debug-log

**Purpose:** In debug mode, keep a record of what the tool did that a human or an AI can search without reading all of it: one fact per line, the same keys on every line, failures in a file of their own, and each card's exchange with its engine in a file of its own.
**Starts at:** `aic-server --debug-dir DIR` (on Windows, `run-debug.bat`), which calls `DebugLog::start`.
**Ends with:** A folder for that run under `DIR`, and the same lines on the console.
**Model:** mai-code-2-flash

All code is `core/debug/src/lib.rs`, the package `aic-debug`. It depends on no other package of the tool. The [card runtime](./card-runtime.md) and the [server](./server-api.md) decide what to write; their flow files list the events. With debug mode off, a `DebugLog` does nothing and costs nothing.

## The files of one run

`DIR/run-<YYYYMMDD-HHMMSS>/`, the time being when the run started, in UTC:

| File | Holds |
|---|---|
| `README.md` | How to search the files below. It is the text of `core/debug/src/how-to-read.md`. |
| `all.jsonl` | Every entry, in order. |
| `errors.jsonl` | Only the entries with level `warn` or `error`, as the same lines. The place to start. |
| `engine/<project>.<card>.jsonl` | For one card: the command that started its engine, every record sent to it and received from it, and how it ended. |

`DIR/latest.txt` holds the name of the newest run folder.

One entry is one line of JSON with these keys, always all of them and always in this order:

`{"seq", "ts", "level", "area", "event", "project", "card", "msg", "data"}`

- `seq`: a number that goes up by one for every line written to any file of the run, starting at 1, so lines from different files can be put in order.
- `ts`: UTC, as `2026-12-19T09:14:03.120Z`.
- `level`: `debug`, `info`, `warn` or `error`.
- `event`: a fixed name with a dot, such as `card.start`. `area` is the part before the dot.
- `project` and `card`: IDs, or `null` when the entry is not about one.
- `msg`: one sentence for a human. `data`: an object with the details, `{}` when there are none.

One line of an engine file is `{"seq", "ts", "dir", "record"}`. `dir` is `launch`, `to`, `from` or `exit`. `record` is the record itself as JSON, or a string when it was not JSON.

## Steps

1. **Start a run** — (`DebugLog::start`)
   - In: the folder `DIR`, and whether to repeat entries on the console.
   - Does: creates `DIR` and the run folder, writes `README.md`, creates `all.jsonl` and `errors.jsonl` empty, and writes `latest.txt`. When a folder of that name exists (two starts in one second) it adds `-2`, `-3` and so on.
   - Out: a `DebugLog`. It is cheap to copy, and every copy writes to the same run.
   - Fails: the file system's error, when a folder or file cannot be made.

2. **Write an entry** — (`DebugLog::log`, `Entry`)
   - In: an `Entry`: level, event, message, and optionally a project, a card and data.
   - Does: gives it the next `seq` and the time, writes it as one line to `all.jsonl`, and also to `errors.jsonl` when its level is `warn` or `error`. Each line is written whole and at once, so a run that is killed leaves complete lines and lines from different threads never mix.
   - With the console switched on, entries of level `info` and above are also printed to stderr as `HH:MM:SS level event project/card msg`.
   - Fails: never. A line that cannot be written is dropped; the tool carries on.

3. **Write engine traffic** — (`DebugLog::engine`)
   - In: a project, a card, a direction and one record as text.
   - Does: appends a line to that card's engine file, creating it on first use. Characters in the IDs other than letters, digits, `-` and `_` become `_` in the file name. These lines are not repeated in `all.jsonl` or on the console.
   - Fails: never, as in step 2.

4. **Hide a secret** — (`DebugLog::hide`)
   - In: a text, such as the server's access token.
   - Does: from then on, replaces that text with `<hidden>` in every line before it is written anywhere, including engine traffic and the console. An empty text is ignored.

5. **Time as text** — (`utc_text`)
   - In: milliseconds since 1970.
   - Out: `YYYY-MM-DDTHH:MM:SS.mmmZ`. Worked out here, with no date library.

## Tests

- `core/debug/tests/debug.rs`: a log that is off writes nothing; the files of a run and `latest.txt`; the keys and their order; `seq` and `ts`; `warn` and `error` in both files and the rest in one; engine files, their directions, and a record that is not JSON; odd characters in IDs; a hidden secret; two runs in the same second; many threads writing at once; `utc_text` for known moments, a leap day among them.

## Decisions

- 2026-12-19 [active] The debug log is its own package, `core/debug`. It fits none of the existing ones, and it is a part that could be replaced (by a logging library, or a different layout) without touching what calls it.
- 2026-12-19 [active] The log is written for searching, at the human's request ("easy to find for an AI instead of going through the whole log"): fixed keys, fixed event names, IDs on every line, failures in a file of their own, and the bulky engine traffic kept out of the main file.
- 2026-12-19 [must] The access token is never written. The server hides it (step 4) before anything else is logged. An agent can read `server.json` and print the token, so hiding it at the point of writing is the only place that catches every case.
- 2026-12-19 [active] A debug log holds everything the agents read and wrote: messages, file contents, command output. It is for the human's own machine and is kept out of git. Nothing trims or deletes old runs; the human deletes the folder.
- 2026-12-19 [active] Debug mode is chosen when the program starts and cannot be switched from the page. The log is on the core's device only; nothing is logged on another device.