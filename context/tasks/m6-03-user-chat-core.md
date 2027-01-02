# Task: m6-03-user-chat-core

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [project-chats](../flows/project-chats.md) (steps 2 to 8 and 17)
**Depends on:** m6-02-prompts

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

The server side of the User Chat is safe and honest. Its engine session starts with no tools at all. What it sends the model each turn is bounded. Every turn ends in a saved result the human can see: completed, failed, timed out or stopped. A thread file cannot be corrupted or lose a message when two writes meet. Retry does not save the human message twice.

## Background

The User Chat is the right-hand chat of the page, scoped to one project. Each turn starts a fresh engine session through `Runtime::ask_once_streaming`. An audit on 2027-01-01 confirmed that the session is started with `tools: None`, which means the engine's default tools (read, shell, edit, write) in the project's working folder, although the chat is meant never to touch the repository. Task m6-01 made an empty tool list mean "no tools" (`--no-tools`). Threads are one JSON file each under `<project>/chats/`, rewritten whole on every message.

## Files

Create or change only these:

- `core/store/src/lib.rs`: the `ProjectChat*` types (the message `outcome`) and the `*_project_chat*` functions: per-thread serialised, atomic writes; reading a tail.
- `core/server/src/runtime.rs`: `ask_once`, `ask_once_streaming`, `abort_project_chat`, `active_chats`: the empty tool list, outcomes, the time limit.
- `core/server/src/http.rs`: `build_project_context_snapshot`, `prepare_project_chat_turn`, `finalize_project_chat_reply`, and the chat route handlers: the bounds, the retry flag, saved terminal results, the stream records.
- `core/cli/src/main.rs`: `command_chat` only, so `aic chat send` prints the saved result, including a failure.

Do not touch:

- Any test file. The tests are written before you start; if one looks wrong, stop and say so.
- `core/coord/src/lib.rs`: the chat's prompt was done in m6-02.
- Any flow file, anything under `ui/`.
- Card chat, hand-offs, approvals: other parts of `runtime.rs` and `http.rs` stay as they are.

## Interface

The tests written for this task are the interface: the project-chat cases in `core/store/tests/store.rs`, `core/server/tests/runtime.rs` and `core/server/tests/http.rs`. The wire shapes are in the flow, steps 7 and 8.

## Rules

- The page already in the repo reads BOTH stream forms. Send each stream record as an `event: <name>` line followed by a `data:` line whose JSON also carries `"type": "<name>"`.
- Added JSON fields are additive: an existing field keeps its name and meaning, so the page and `aic` built before this task keep working.
- A thread file is replaced atomically (write a temporary file in the same folder, then rename). A failed save never replaces the last good file.
- The snapshot and the recent-conversation text stay inside the byte limits the flow gives; a shortened field is marked as shortened; card identities and last errors are always kept.
- With `"retry": true` no human message is appended; 409 and nothing saved when there is nothing to retry or the text differs.
- Nothing written by this task names the underlying engine product.
- Format only your own files (`rustfmt <file>`); never `cargo fmt`.

## Out of scope

- Stop and reset as chat actions: the human chose on 2027-01-01 that the chat only reads and creates a card.
- Archiving or trimming old threads.

## Check

Run from the repo root:

```
cargo test --workspace
```

Done means every test passes, with `test result: ok` for every test binary and no `FAILED` line.

## Your plan

- [x] Add optional `ProjectChatMessage.outcome`, preserve the old append function, add `append_project_chat_message_with_thinking_and_outcome(...)`, and add `load_project_chat_tail(...)`.
- [x] Make every project-chat mutation use a process-wide per-thread `Mutex` in the store module, keyed by the thread file path. Hold it across the whole load/modify/save sequence so two `Store` handles and two writers cannot silently overwrite one another. A read can use the atomically replaced file without holding this writer lock.
- [x] Replace direct thread writes with one atomic helper: validate/serialize first, create a unique temporary file in the same chats directory, write, flush and sync it, then use `std::fs::rename` to replace the real thread on all supported platforms. On any write or rename error, remove the temporary file and return the error without deleting the last good target. Use this for create, append, metadata changes and any other saved thread JSON.
- [x] Change ask-once setup so `AgentSpec.tools` is `Some(Vec::new())`; this is the no-tools contract, while `core/pi/src/launch.rs` translates the empty list to the engine's `--no-tools`.
- [x] Make ask-once settlement explicit: only normal `RunSettled { aborted: false }` is completed; a model error, start/send error, unexpected channel close or engine exit is failed; the fixed 180-second deadline is timed out; and `RunSettled { aborted: true }` after an abort is stopped. Always stop the agent once, remove the active-chat registration safely, and do not let an older turn remove or settle a newer registration for the same thread.
- [x] In HTTP, save and report each terminal case. `completed`: save assistant text/thinking with outcome `completed`; non-stream returns 200 with `chat`, stream sends deltas then one `done` containing `outcome: "completed"` and `chat`. Model/engine `failed`: save visible error text with outcome `failed`; non-stream returns 409 with `error`, `outcome: "failed"` and saved `chat`, stream sends `error` with the same fields and no `done`. `timed_out`: save the timeout as `timed_out`; non-stream returns 409 and stream sends `error`, both with `outcome: "timed_out"` and the saved `chat` when save succeeds. `stopped`: save `(stopped)` or any received text with outcome `stopped`; non-stream returns 200 with the chat, while stream sends one `done` with `outcome: "stopped"` and `chat`. A true abort signal is not counted twice and the abort route returns only `{"aborted": true}` once; persistence is completed by the run's terminal path.
- [x] Make action finalization all-or-nothing in its validation/result semantics: parse all blocks first, reject malformed/failed card creation as a visible assistant result with outcome `failed`, never claim an uncreated card, remove accepted `aic-new-card` blocks from successful display text, and append the exact successfully created card names. A normal send of an action failure remains a 200 chat response whose last message is `failed`; a stream uses the terminal `error` record for it.
- [x] Bound the snapshot to 48 KiB. Shorten card prompts, then plans, then shared memory, then last-error text; mark every shortened field. Preserve every card ID, name, parent, model and state, and only if still oversized after shortening remove trailing per-card detail while retaining ID, name and state, with one `cards_without_detail` count marker. Return 500 if even those required identities cannot fit.
- [x] Bound model conversation to the newest 12 saved messages and 24 KiB total. Build it from newest to oldest, always retain the current user request, drop oldest history first, then shorten an oversized retained message with a `[shortened]` marker if necessary; include the current request after snapshot/context construction and never resend the full saved thread.
- [x] Implement retry preparation as one ordered rule before any save:
  1. `let text = body.text.trim(); if text.is_empty() -> 400, save nothing`.
  2. `load chat`; if missing -> 404, save nothing.
  3. If `!retry`, append exactly one human message, then prepare the model request from the updated chat.
  4. If `retry`, find the last human message; if none -> 409 `nothing to retry`, save nothing.
  5. If its trimmed text differs from `text` -> 409 `text does not match`, save nothing.
  6. Inspect messages after that human message: a later completed assistant result means 409 `nothing to retry`, save nothing; no assistant, or a last assistant outcome of `failed`, `timed_out`, or `stopped`, is retryable.
  7. Append no human message for retry; run the selected human text and append only the new terminal assistant message, retaining the earlier failed/timed-out/stopped result.
- [x] Add `retry?: true` to the shared non-stream and stream message body shape. Keep ordinary request bodies and all existing fields (`type`, `text`, `chat`, `aborted`, `error`) unchanged. Emit every SSE frame as `event: <name>\ndata: <JSON>\n\n`, and include the identical `"type": "<name>"` in JSON. Names remain `thinking_delta`, `text_delta`, `done`, and `error`, so the page's event-name parser and the page/`aic` JSON type parser keep working.
- [x] Update `command_chat`'s send branch to send the normal `{"text": ...}` body, recover the saved chat on a server-refused turn, print the latest assistant text and its `outcome` (including `failed`/`timed_out`), preserve normal non-zero exit behaviour, and keep `--json` readable from the same saved result without changing fields older `aic` clients use.
- [x] Format only the touched Rust files with file-scoped `rustfmt` and run `cargo test --workspace --no-fail-fast`; paste the real result below and complete the handover.

Tests expected to compile/pass after this work:
- `core/store/tests/store.rs`: all project-chat cases compile only after the new tail API exists; the cases are `project_chats_crud_and_persistence` (regression), `project_chat_outcomes_round_trip_and_old_files_still_load`, `concurrent_project_chat_writes_keep_every_message_and_metadata`, and `project_chat_tail_keeps_the_newest_messages_in_order`.
- `core/server/tests/runtime.rs`: `user_chat_starts_with_an_empty_tool_list_not_default_tools` and `stopping_user_chat_settles_once_and_reports_a_stopped_result`.
- `core/server/tests/http.rs`: `project_chats_over_http`, `project_chat_context_and_model_conversation_are_bounded`, `project_chat_failed_turns_are_saved_and_reported`, `project_chat_limit_returns_an_ordered_tail`, `project_chat_streams_matching_event_names_and_terminal_outcomes`, `project_chat_abort_saves_stopped_and_streams_done_once`, `project_chat_card_blocks_create_workers_or_save_visible_failures`, `project_chat_retry_reuses_the_failed_human_message`, and `project_chat_bad_retry_states_save_nothing`.
- `core/cli/tests/cli.rs`: `chat_send_prints_the_saved_failure_result`.
- No listed test appears impossible within the brief. The timed-out path will be implemented, but the runtime test comment intentionally has no three-minute test and the HTTP suite currently has no injected short deadline, so no existing test directly proves that route branch.

Questions / assumptions:
- I assume "two writers" means two writers within the server process (or multiple `Store` handles in that process); the process-wide keyed lock covers those. Cross-process writers are not specified and would require a separately approved OS file-lock protocol.
- For an oversized snapshot, last errors are shortened before the approved extreme-card fallback. The fallback retains every ID, name and state, drops remaining per-card detail from the end, and records `cards_without_detail`; a snapshot that still cannot fit returns 500.
- I assume action/save failures that prevent saving a thread remain the normal 500 and cannot also persist a saved `failed` outcome. This follows the store failure rule but is stricter than the flow's sentence that store failures become a saved failure.

Brief/flow/test discrepancies noticed:
- The flow's Tests line says a failed replacement leaves the old file, but the current store project-chat test section has no fault-injection case for replacement failure. The implementation will still satisfy the stated rule; the tests do not directly prove it.
- The runtime test comment says timeout persistence is covered through the public route "when a short test input exists", but no short-timeout input or timeout route test currently exists. I will not alter the fixed three-minute deadline or tests to manufacture one.

## Review of plan

Approved, with two corrections.

1. Atomic replacement. Do not call `MoveFileExW` yourself, add no dependency and write no `unsafe` code. `std::fs::rename` already replaces an existing destination file on Windows as well as on Unix, which is all this needs: write the new JSON to a temporary file in the same folder, flush it, then `std::fs::rename` it over the thread file; on any error remove the temporary file and return the error, leaving the old file as it was. A process-wide lock per thread file is right, since one server process owns the folder.

2. Snapshot limit when the protected data is itself large. Do not assume it fits. Order of shortening: card prompts, then plans, then shared memory, then the text of last errors; each shortened field is marked as shortened. A card's ID, name, parent, model and state are never dropped or shortened. If the snapshot is still over the limit after that (a very large number of cards), keep every card's ID, name and state and drop the remaining per-card detail from the end of the list, with one marker saying how many cards are listed without detail.

## Result

`cargo test --workspace --no-fail-fast` completed successfully. No `FAILED` line.

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.90s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.20s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.96s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.54s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.95s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.67s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 43 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 17.23s
test result: ok. 41 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.93s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.42s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 19.08s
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

- Done: store outcomes/tail loading, process-wide per-thread serialization, same-directory atomic JSON replacement, no-tools chat sessions, timeout/abort-safe settlement, bounded snapshot/history, explicit retry, terminal persistence, action finalization, dual-form SSE, and CLI saved-failure output.
- Left: none. The fixed 180-second timeout has no short production hook or direct test, as approved; real-engine no-tools behaviour remains the flow's open question.
- Surprised by: completed model errors in the stand-in arrive as an error event followed by settlement, so the HTTP layer must strip the runtime error category prefix to preserve the original `"404..."` reason. Abort also required disabling the completed oneshot branch while waiting for settlement.
- Files changed for this task: `context/tasks/m6-03-user-chat-core.md`, `core/store/src/lib.rs`, `core/server/src/runtime.rs`, `core/server/src/http.rs`, and `core/cli/src/main.rs`. No test or flow file was changed.
- Stream records are exactly:
  - `event: thinking_delta\ndata: {"type":"thinking_delta","text":string}\n\n`
  - `event: text_delta\ndata: {"type":"text_delta","text":string}\n\n`
  - completed: `event: done\ndata: {"type":"done","outcome":"completed","aborted":false,"chat":ProjectChat}\n\n`
  - stopped: `event: done\ndata: {"type":"done","outcome":"stopped","aborted":true,"chat":ProjectChat}\n\n`
  - failed/timed out: `event: error\ndata: {"type":"error","error":string,"outcome":"failed"|"timed_out","chat":ProjectChat?}\n\n`; `chat` is omitted only when persistence itself failed.
  - action-finalization failure uses the same failed `error` record after saving the visible assistant result. No failed stream sends `done`.
- Non-stream message success returns the existing `ProjectChat` shape with terminal assistant `outcome`. Runtime failure/timeout returns 409 `{"error":string,"outcome":"failed"|"timed_out","chat":ProjectChat}`. An action-finalization failure is saved and returned as a 200 `ProjectChat`. Abort continues to return only `{"aborted":boolean}`.
