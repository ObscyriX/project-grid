# Flow: assign-and-report

**Purpose:** Let a lead card hand tasks to worker cards and get their reports back, and optionally create worker cards.
**Starts at:** A finished reply from a card that has workers.
**Ends with:** Tasks sent to workers, and each worker's report delivered to the lead as a new message.
**Model:** mai-code-2

Steps 1 to 3 are text handling in `core/coord/src/lib.rs`, with no processes or files. Steps 4 to 6 are carried out by the [card runtime](./card-runtime.md).

A block is a fenced code block whose opening line is three backticks followed by `aic-assign` or `aic-new-card`, starting at the first column. Inside are `key: value` lines. The last key (`task` or `prompt`) takes everything up to the closing fence, including further lines.

## Steps

1. **Find the blocks** — `core/coord/src/lib.rs` (`parse_blocks`)
   - In: the text of a reply.
   - Does: returns every block in order. `aic-assign` needs `to` and `task`, and may have `session` (`fresh` or `continue`; omitted means `fresh`) and `device` (`local` or a configured device ID). `aic-new-card` needs `name` and `prompt`, and may have `model`, `tools` (a comma-separated list) and `device` (`local` or a configured device ID). Key names ignore case; values are trimmed; CR LF is accepted. Other fenced blocks, and fences that do not start at the first column, are ignored.
   - Out: a `Block` or a `BlockError` per block. One bad block does not stop the others.
   - Fails: per block, with a message naming what is wrong: a missing or empty key, an unknown key, an invalid `session` value, or a block that is never closed.

2. **Write the messages a lead receives** — `core/coord/src/lib.rs` (`report_message`, `problem_message`)
   - In: a worker's name, its last reply, and how many of the lead's workers are still running; or a problem.
   - Does: builds the text. Any block fence inside it is broken up, so a message sent to a lead can never be read back as a block.
   - Out: text. An empty reply is shown as `(no reply text)`.

3. **Write the rules agents are given** — `core/coord/src/lib.rs` (`lead_rules`, `card_rules`)
   - Does: `lead_rules` tells a lead how to hand out work: who its workers are, what devices exist in the project (when any remote device is configured) and that `device` is optional on `aic-assign` and `aic-new-card`, the assign block with an example that names one of them, that the fence must start at the start of a line, that several blocks in one reply start their workers at the same time, that steps that must happen in order are given one at a time, that each report arrives as a message, and the session rule (`session: fresh` — the default — clears the worker's chat while keeping its notes, plan and scripts on disk, so briefs must be self-contained; use `session: continue` only for quick follow-ups/fixes on the task that worker just finished). It covers the new-card block only when the lead may add cards, and is empty for a card with no workers that may not add cards. `card_rules` tells every card where its notes, plan and scripts are and how to keep each: read the short notes before starting and rewrite them as things change; add to the end of the detailed notes; write the plan as a checklist and rewrite the whole file when a step changes; save a reusable script in its own folder with a `SKILL.md` that starts with `name:` and `description:`.
   - The examples in `lead_rules` are real blocks that `parse_blocks` accepts, so what an agent is taught is exactly what the tool takes.
   - Out: text added to the card's system prompt.

4. **Assign** — `core/server/src/runtime.rs` (`handle_reply`)
   - In: a lead's finished reply.
   - Does: for each assign block whose target is one of the lead's own workers (matched by ID or name, ignoring case), validates `device` when given (stopping the worker if running and switching its saved device when it differs), when `session` is `fresh` (the default) resets the worker's chat session first (keeping its notes, plan and scripts on disk), then records an assignment and sends the task to that worker, starting it if needed. All assignments in one reply start at once. A reply from a card that has a parent is never searched for blocks of either kind.
   - Fails: an unknown target, an unknown device, a bad block, or a limit reached sends a `problem_message` to the lead.

5. **Report** — `core/server/src/runtime.rs` (`handle_settled`)
   - In: a worker's run settling while it has an open assignment.
   - Does: marks the assignment reported (or failed, when the worker's process ended), and sends the lead a `report_message` with the worker's last reply. A busy lead gets it after its current run.

6. **Add a card** — `core/server/src/runtime.rs` (`handle_reply`)
   - In: a new-card block from a card in a project where the human switched this on.
   - Does: creates the card with the replying card as its parent, optional `device` (`local` when omitted, validated against the project's devices), and its prompt file filled in, marked as created by a lead.
   - Fails: when it is switched off, the device is unknown, the name is taken or the card limit is reached, the lead gets a `problem_message`.

## Tests

- `core/coord/tests/coord.rs`: steps 1 to 3, including broken blocks, CR LF, and that reports and rules never contain a live block.
- `core/server/tests/runtime.rs`: steps 4 to 6, with fake agents.

## Decisions

- 2026-12-19 [active] Assignments are blocks in a reply, not a command the agent runs, so nothing is installed on the agent's device.
- 2026-12-19 [must] A worker's reply is never searched for assign blocks, and text sent to a lead never contains a live block. Together these stop cards from triggering each other in a loop.
- 2026-12-19 [active] The rules given to a lead show real, working blocks. An earlier version broke up the example so the rules held no live block; that guarded against nothing, since a system prompt is never searched, and it showed agents a form the tool would not accept.
- 2026-12-19 [active] Each project has a cap on assignments per lead reply chain; see the card runtime.
- 2026-12-19 [active] Worker assignments default to `session: fresh` (clearing the worker's chat while keeping its notes, plan and scripts on disk) to avoid context rot and token growth between unrelated sub-tasks. `Main` can pass `session: continue` for follow-ups on the same task.
- 2026-12-20 [must] When delegating parallel work to multiple workers, `Main` must assign non-overlapping file sets (or use separate `git worktree` branches) so two agents never edit the same file at the same time.
- 2026-12-20 [active] Cards may declare DAG dependencies (`depends_on`) and optional sibling validation chaining (e.g. Worker A implements → Worker B tests/validates → reports to `Main`). Cycles are rejected.
