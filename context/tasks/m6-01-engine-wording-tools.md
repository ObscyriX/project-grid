# Task: m6-01-engine-wording-tools

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [pi-engine](../flows/pi-engine.md) (steps 1 wording only, 2 and 3), [server-api](../flows/server-api.md) (steps 7, 9 and 10, wording only)
**Depends on:** nothing

Read this brief, the flow files above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Two things, both small and both needed by later tasks. First, the tool stops naming its underlying agent engine product on anything a user reads: notices, errors, `--help` text, the Windows scripts' messages, `README.md` and `skills/aic/SKILL.md` say "engine" or "agent engine". Second, an empty tool list in `AgentSpec` means "no tools at all" and is passed to the engine as `--no-tools`.

## Background

Grid (`aic-server`, `aic`) starts an outside agent engine, one process per card, behind the engine-neutral interface in `core/agent`. The engine's own package is `core/pi`. The human decided on 2027-01-01 that the engine's product name must not be shown to users. Verified from the engine's command-line docs: default tools are `read`, `bash`, `edit`, `write`; `--tools a,b` is an allowlist; `--no-tools` disables every built-in, extension, custom and MCP tool; what `--tools ""` does is not documented.

## Files

Create or change only these:

- `core/agent/src/lib.rs`: the doc comment on `AgentSpec.tools` only (none = engine defaults, empty = no tools, non-empty = allowlist).
- `core/pi/src/launch.rs`: `build_command` emits `--no-tools` for an empty list.
- `core/pi/src/translate.rs`, `core/pi/src/error.rs`, `core/pi/src/engine.rs`, `core/pi/src/session.rs`: user-visible notice and error wording only.
- `core/pi/src/bin/fake-pi.rs`: only if a message it prints reaches the user through the tool.
- `core/server/src/main.rs`, `core/server/src/runtime.rs`, `core/server/src/approvals.rs`, `core/cli/src/main.rs`: user-visible strings only (help, printed messages, error text returned to a caller).
- `run.bat`, `run-debug.bat`, `build.bat`: the messages they print.
- `README.md`, `skills/aic/SKILL.md`: wording.

Do not touch:

- Any test file. The tests are written before you start; if one looks wrong, stop and say so.
- Any flow file, `context/plan.md`.
- `ui/`: another task owns the page.
- Engine resolution, the portable engine, provider sign-in: tasks m6-04 and m6-05.

## Interface

The tests written for this task are the interface: `core/pi/tests/launch.rs`, `core/pi/tests/translate.rs`, `core/pi/tests/pi_engine.rs`, `core/cli/tests/help.rs`, `core/cli/tests/cli.rs`, and the wording cases in `core/server/tests/`. The retry notice is exactly `The engine is retrying in 4s (try 2 of 3): <message>`.

## Rules

- Names that are not user-visible keep the engine's name: crate names, file names, binary names (`fake-pi`), identifiers, code comments, the engine ID `"pi"` stored in `project.json` and sent in API JSON. Changing the stored ID would break saved projects.
- Provider and model error text stays word for word (ui flow, decision of 2026-12-19). Only the engine's own name is replaced.
- `README.md` may show a binary's file name where a command needs it, and nowhere else. Keep every instruction in the README true; do not describe the portable engine or sign-in yet (later tasks do).
- Format only your own files (`rustfmt <file>`); never `cargo fmt`.

## Out of scope

- `--engine-install-command`, engine resolution order, new routes.
- Renaming crates, binaries or the engine ID.

## Check

Run from the repo root:

```
cargo test --workspace
```

Done means every test passes, with `test result: ok` for every test binary and no `FAILED` line.

## Your plan

- [x] In `core/agent/src/lib.rs`, add only the `AgentSpec.tools` doc comment: `None` uses the engine defaults, `Some([])` means no tools, and `Some([...])` is an allowlist. Leave the module comments, identifiers, and the example engine command unchanged.
- [x] In `core/pi/src/launch.rs`, make the three tool-list cases exact: `None` emits neither tool flag; `Some([])` emits `--no-tools` and not `--tools`; non-empty emits `--tools a,b` and not `--no-tools`. Replace the user-visible invalid-command text `"the Pi command must not be empty"` with `"the engine command must not be empty"`.
- [x] In `core/pi/src/error.rs`, change only displayed `PiError` text: `"could not start Pi: …"` -> `"could not start the engine: …"`, `"Pi rejected the command: …"` -> `"The engine rejected the command: …"`, `"no response from Pi in time"` -> `"no response from the engine in time"`, and `"the Pi session has ended"` -> `"the engine session has ended"`. Keep type and variant names.
- [x] In `core/pi/src/translate.rs`, retain provider/model messages verbatim but reword the generated notices: `"bad Pi record: …"` -> `"bad engine record: …"`; retry start -> exactly `"The engine is retrying…"`; retry failure -> `"The engine retry failed: …"`; compaction -> `"The engine is compacting the session: …"`; extension -> `"The engine extension error: …"`. The retry notice with all details remains exactly `The engine is retrying in 4s (try 2 of 3): <message>`.
- [x] In `core/pi/src/engine.rs`, change the two errors shown through `AgentError`: `"Pi returned no model list"` -> `"The engine returned no model list"`, and `"Pi returned an invalid model list"` -> `"The engine returned an invalid model list"`. Keep `PiEngine`, `PiAgent`, the `"pi"` engine ID, raw records, tap text, imports and comments.
- [x] In `core/pi/src/session.rs`, reword displayed/returned process errors: `"Pi stdin/stdout/stderr was not piped"` -> `"engine stdin/stdout/stderr was not piped"`, `"a Pi command must be a JSON object"` -> `"an engine command must be a JSON object"`, and `"could not encode Pi command: …"` -> `"could not encode engine command: …"`. Internal type names and `EventKind::Pi` remain.
- [x] In `core/pi/src/bin/fake-pi.rs`, keep the `fake-pi` binary/file name and internal identifiers, but make every emitted, user-reachable string neutral: basic text/deltas `"Hello from fake Pi"` -> `"Hello from fake engine"`; crash stderr `"fake-pi: simulated crash"` -> `"fake-engine: simulated crash"`; `--version` output `"fake-pi 0.1.0"` -> `"fake-engine 0.1.0"`; and the mode/scenario stderr prefixes `"fake-pi:"` -> `"fake-engine:"`.
- [x] In `core/server/src/main.rs`, keep the actual default command and stored engine ID unchanged, but make help neutral: replace the exposed `default: pi` wording with an engine-neutral description, replace the `fake-pi`/`cmd /c pi` examples with neutral placeholders, and remove the concrete name from the check output filename shown to users (with the question below). Keep concrete commands only as implementation values, not in output.
- [x] In `core/server/src/runtime.rs`, make errors that currently interpolate or quote the stored ID neutral: `"command for engine 'pi'"`, `"empty command for engine 'pi'"`, `"engine '{engine_name}'"`, `"command for engine '{engine_name}'"` and `"empty command for engine '{engine_name}'"` become messages such as `"the agent engine was not registered"` / `"the command for the agent engine was not found"` / `"empty command for the agent engine"`. Keep `"pi"` in maps, cards, API payloads and lookups. For device checks, neutralize the engine's first stdout version line and failure stderr before storing it in `DeviceCheck` (and therefore before API/debug output): standalone case-insensitive `pi` becomes `engine`, but only at line boundaries, whitespace, or quote delimiters; names and paths touching punctuation stay unchanged. This runtime boundary is where a real engine's branded `--version` output is made neutral; raw debug tap traffic is otherwise unchanged.
- [x] In `core/server/src/approvals.rs` and `core/cli/src/main.rs`, audit and make no change unless a user-visible concrete name is found: the present `Pi` occurrence in `approvals.rs` is only a code comment, while the CLI's help/errors currently contain no product name. Identifiers and comments stay.
- [x] In `run.bat`, change only printed messages: `"Pi was not found on the PATH"` -> `"The agent engine was not found on the PATH"`; `"Install Pi..."` -> an installation/command check that says `"agent engine"`; and `"without Pi"` / `"stand-in for Pi"` -> `"without the agent engine"` / `"stand-in for the agent engine"`. Keep `rem` comments, the `pi` command lookup and `cmd /c pi`, and the `fake-pi.exe` variable/binary name unchanged. `run-debug.bat` has product names only in `rem` comments (not user output), and `build.bat` has none, so leave both files unchanged.
- [x] Reword `README.md` only in these sections, preserving every instruction:
  - Introduction: `"Agents run on [Pi]…; the tool starts and drives Pi"` -> `"Agents run on an agent engine; the tool starts and drives that engine"`, dropping the product-specific link.
  - **What you need**: `"Pi, installed and already working…"` -> `"The agent engine, installed and already working…"`. Keep the concrete `pi --model <name>` shell command because the command needs the binary name.
  - **On Windows, the short way**: `"finds Pi by itself, also when Pi is a .cmd file"` -> `"finds the agent engine by itself, also when it is a .cmd file"`; `"the stand-in for Pi … without Pi"` -> `"the stand-in for the agent engine … without the engine"`; `"a model Pi knows"` -> `"a model the engine knows"`.
  - **Run**: `"The command that starts Pi. Default pi."` -> an engine-neutral command/default description. `"when Pi is installed as a .cmd file"` -> `"when the engine is installed as a .cmd file"`; keep `cmd /c pi` in the actual command example.
  - **Debug mode**: `"stand-in for Pi"` -> `"stand-in for the agent engine"`, and `"the exact command that started Pi"` -> `"the exact command that started the engine"`.
  - **Where it keeps its data**: `"Pi's own settings…are Pi's…wherever Pi keeps them"` and `"The core starts Pi"` -> corresponding `"engine's"`/`"engine"` wording. Keep the `pi` token only in the command-oriented explanation of what must work in a new prompt.
  - **Agents on another machine**: `"Pi is installed and working"` / `"starts Pi through SSH"` -> `"the agent engine is installed and working"` / `"starts the engine through SSH"`. Keep the literal `pi --version` command because it is the command actually run.
  - **First run against real Pi**: heading -> **First run against the real engine**; every prose occurrence in the next three paragraphs (`"stand-in for Pi"`, `"Pi's documentation"`, `"model Pi knows"`, `"starts Pi"`, `"record Pi sends"`, `"real Pi"`) -> `"agent engine"`/`"engine"` while keeping concrete command syntax. The `pi-check.jsonl` outcome follows the filename decision below.
  - **Try it without Pi**: heading -> **Try it without the agent engine**. Keep the `fake-pi` executable name in the command that launches it.
  - Say `"engine"` / `"agent engine"` everywhere else in prose; retain the actual `pi` or `fake-pi` binary name only where a command needs it, never as prose. Do not add portable-engine, download or sign-in documentation.
- [x] Audit `skills/aic/SKILL.md`; it is already engine-neutral and needs no change.
- [x] Run `cargo test --workspace --no-fail-fast` from the repository root, confirm every test binary is `ok` and no `FAILED` line remains, then paste the real output summary in this brief. The final run passed every target.

**Questions / contradictions**

- `context/flows/server-api.md` step 7 currently specifies `pi-check.jsonl` as the default, but that filename is visible in `--help` and is not a binary-name command. The goal says no user-visible product name, so I plan to use an engine-neutral `engine-check.jsonl` default; confirm this is intended, or approve retaining the old filename while omitting it from help.
- `server-api.md` steps 7 and 10 describe later `--engine-install-command`, portable/download and token sign-in work that the brief explicitly excludes from this task. I will change only the currently implemented wording listed above and will not add that documentation or behaviour.
- `core/cli/src/main.rs`, `skills/aic/SKILL.md`, `run-debug.bat`, and `build.bat` are named by the brief but contain no user-visible product occurrence, so the plan intentionally leaves them untouched. The `Pi` comment in `approvals.rs` likewise stays because comments are not user-visible.

## Review of plan

Approved, with two corrections.

1. Check output file name: yes, the default becomes `engine-check.jsonl`. The server-api flow, step 7, is being updated to say so by the agent that owns that flow, so the flow and the code will agree; do not edit the flow yourself. If any test pins `pi-check.jsonl` as the default, stop and say which one.

2. Device check wording (`core/server/src/runtime.rs`): narrow the replacement. Replace the engine's name with "engine" only where it stands as a whole token delimited by whitespace, quotes, or the start or end of the line (for example `pi 1.2` -> `engine 1.2`, `'pi' is not recognized` -> `'engine' is not recognized`). Never rewrite it inside a path or a longer name: a token touching `\`, `/`, `.`, `-`, `_` or `:` is left alone, so a folder such as `C:\Users\pi\` or a host called `pi.local` is not changed. Apply it to the version line and to the error text shown for a failed check, nowhere else. Put the replacement in one small private function so it is easy to test and reuse.

Everything else as planned, including leaving `skills/aic/SKILL.md`, `core/cli/src/main.rs`, `run-debug.bat` and `build.bat` untouched when they contain nothing a user reads.

## Result

`cargo test --workspace --no-fail-fast` exited 0. No `FAILED` line appeared. In execution order:

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.16s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.87s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.22s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.10s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.92s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.17s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 35 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 18.33s
test result: ok. 39 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.23s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 18.68s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Handover

Done: engine-product wording is neutral on the configured user-facing outputs, tool selection now maps an empty list to `--no-tools`, the check output default is `engine-check.jsonl`, and device-check output uses the narrow token replacement. README and `run.bat` are reworded; files with only internal identifiers/comments or command-required names were left unchanged. No tests or flows were changed.

Left: none.

Surprised by: no test pins `pi-check.jsonl`; the existing suite already covered every intended visible wording and the tool-list distinction. Future prompt/server/User Chat work must continue treating the stored engine ID and concrete command names as internal, and must preserve provider/model error text verbatim. The portable-engine task can keep the same neutral user-facing wording while adding resolution/install behaviour.
