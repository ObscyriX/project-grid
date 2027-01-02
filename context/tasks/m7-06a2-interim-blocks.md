# Task: interim block handling

**Status:** done
**Model:** mai-code-2
**Flow file:** [question-cards](../flows/question-cards.md), [task queue](../flows/task-queue.md)
**Depends on:** m7-06a

Read this brief, both flows and [AGENTS.md](../../AGENTS.md). You need nothing else. Tests are already written; do not change them.

## Goal

Before the scheduler exists, a root card can no longer lose `aic-task` blocks silently. It receives one clear whole-reply refusal, while repeated task replies only get a notice until the next human message. Valid questions remain visible and produce a notice, without starting a synthetic card-to-card loop.

## Background

`core/coord` already parses `aic-task` and `aic-question`. `Runtime::handle_reply` currently ignores both. m7-06b3 later replaces this interim handling with durable tasks and question records.

## Files

Change only:

- `core/server/src/runtime.rs`: temporary `Block::Task` and `Block::Question` handling in `handle_reply`, plus per-card in-memory suppression state reset by human `send`.

Do not touch:

- Any test file or flow file.
- `core/coord`, store, HTTP, UI, scheduler or task storage.
- `README.md`, `skills/`, or any unrelated runtime behaviour.

## Interface

No public API changes. Existing parsed `Block::Task(TaskBlock)` and `Block::Question(QuestionBlock)` variants are the input. Use the existing `problem_message`, `send_internal`, event recording and human/internal send distinction.

## Rules

- A root reply with any number of task blocks sends exactly one `problem_message` for the whole reply: `the task queue is not available in this version; use aic-assign for work that a worker should do now`.
- Assign and new-card blocks in that reply continue to be handled normally.
- A task suppression flag is per card. The first task-bearing reply after a human message sends the problem; further task-bearing replies without another human message only write a notice.
- A human message clears the flag. An internal problem, report or other internal send does not clear it.
- A root question writes the notice `This card is asking you a question. Answer in its chat.` and sends no message to that root card.
- Worker replies retain existing behaviour: task blocks stay ignored, and a question remains in the ordinary worker report to the lead.
- m7-06b3 removes all temporary rules; do not implement task or question persistence here.
- Never weaken the existing parser or hand-off loop protections.

## Out of scope

- Durable tasks, scheduler work, waiting questions, raw-question fallback and new routes/UI.
- Changing the locked question prompt; it still asks the model to end with a question block.

## Check

Run from the repo root:

```powershell
cargo test -p aic-server --test runtime
```

Done means every runtime test passes.

## Your plan

- [x] Add one temporary per-card boolean to `CardData` in
      `core/server/src/runtime.rs`, initialized false, for “the task-queue
      refusal was already sent since the last human message.” It stays in the
      slot's in-memory state, so an ordinary restart preserves it; `new_session`
      also does not reset it because it is a runtime action, not a human
      message. Only public/human `send(..., true, ...)` clears it.
- [x] In `RuntimeInner::send`, clear the flag alongside `chain_count` only when
      `human` is true. Internal problems/reports and worker assignments pass
      `false` and therefore cannot re-enable the refusal.
- [x] In `handle_reply`, keep the early worker return. Parse the root reply in
      its existing order: handle each assign/new-card block normally and, for
      task occurrence. The first task-bearing reply sends one `problem_message`
      with the exact queue-unavailable text; if the flag is already set, that
      whole reply records one notice instead. Additional task blocks in the same
      reply are ignored after that first occurrence. Malformed-block handling
      and chain/loop protections remain unchanged.
- [x] In root `Block::Question`, record exactly
      `This card is asking you a question. Answer in its chat.` as a notice and
      send no internal reply. Worker questions and task blocks remain hidden
      here because `lead.parent.is_some()` returns before block handling, so
      they stay in the ordinary worker report to the lead.
- [x] Run no formatter across the package; use `rustfmt` only on
      `core/server/src/runtime.rs`, then run
      `cargo test -p aic-server --test runtime`.

Questions / details to confirm:

- For one reply containing both assignment/task blocks, “in order” is satisfied
  by walking parsed blocks once in reply order: non-task blocks execute in their
  original position; the first task occurrence emits/refuses (or notices), and
  later task occurrences do not produce another message. I plan not to hoist a
  whole-reply refusal before the first task, since that would reorder it ahead
  of an earlier assignment.
- No test or flow change appears necessary; this plan treats the four interim
  runtime tests as prewritten and immutable.

## Review of plan

Approved.

1. The next message after a new session comes from the human and clears the flag, so keeping it through new-session and restart is right.
2. Write a notice the way other notices are written, so that the page shows it after a reload too.
3. Keep the code in one small function that m7-06b3 can delete whole.

## Result

```text
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ('aic-interim-' + $PID)
cargo test -p aic-server -p aic-cli

CLI:       14 passed; 0 failed (11 cli + 3 help)
Server:   124 passed; 0 failed (1 lib + 3 approvals + 53 HTTP + 67 runtime)
Doc tests:  0 passed; 0 failed
Total:    138 passed; 0 failed
```

After removing the test-stand-in workaround:

```text
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ('aic-interim-clean-' + $PID)
cargo test -p aic-server -p aic-cli

CLI:       14 passed; 0 failed (11 cli + 3 help)
Server:   124 passed; 0 failed (1 lib + 3 approvals + 53 HTTP + 67 runtime)
Doc tests:  0 passed; 0 failed
Total:    138 passed; 0 failed
```

The focused suppression test also passed before the full run:

```text
test task_problem_is_suppressed_until_a_new_human_message ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 66 filtered out
```

## Handover

Implemented only in `core/server/src/runtime.rs`:

- `CardData` holds temporary `task_queue_problem_sent` and one pending-message
  marker. Only human sends clear the suppression flag; internal sends, restart
  and new-session preserve it.
- One removable helper handles root task/question blocks. Tasks send or notice
  exactly once per human turn/reply; questions persist a notice and send no
  reply. Worker replies retain today's early-return behaviour.
- The task refusal uses `send_internal` like every other problem message;
  production logs only the engine's own echoed `user_message` event. The
  temporary direct-record and pump-suppression workaround was removed after
  the runtime test stand-in was updated.
- `rustfmt --edition 2024 core\server\src\runtime.rs` was run; no tests or flows
  were changed.
- m7-06b3 must remove the helper, both temporary `CardData` fields, the human
  reset, and the echo suppression when durable tasks/questions replace this
  interim behaviour.
