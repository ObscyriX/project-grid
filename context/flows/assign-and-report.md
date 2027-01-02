# Flow: assign-and-report

**Purpose:** Let a lead card hand tasks to worker cards and get their reports back, and optionally create worker cards.
**Starts at:** A finished reply from a card that has workers.
**Ends with:** Tasks sent to workers, and each worker's report delivered to the lead as a new message.
**Model:** mai-code-2

Steps 1, 2 and 3a to 3c are text handling in `core/coord/src/lib.rs`, with no processes or files. Prompt resolution and card assembly are owned by [prompts](./prompts.md). Steps 4 to 6 are carried out by the [card runtime](./card-runtime.md).

A block is a fenced code block whose opening line is three backticks followed by `aic-assign` or `aic-new-card`, starting at the first column. Inside are `key: value` lines. The last key (`task` or `prompt`) takes everything up to the closing fence, including further lines.

Task blocks and question blocks are defined by [task queue](./task-queue.md) and [question cards](./question-cards.md). The hand-off rules below remain the compatibility path.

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

3a. **Write the named card sections** — `core/coord/src/lib.rs` (`prompt_sections`)
   - In: resolved overrides, real card paths, tools and worker status; see [prompts](./prompts.md), steps 1 and 2.
   - Does: returns the editable `ask_first`, `memory`, `notes` and `scripts` sections, then locked `tools`, `safety` and `worker_limits` sections.
   - Memory, notes, plan, scripts, tools, safety and worker behaviour keep today's words. They differ only through the named editable texts and placeholder resolution described in the prompt flow.
   - A local card receives the real shared-memory path. A remote card has no `memory` section.
   - Out: named text in the card assembly order, before lead sections.
   - Fails: prompt validation errors are returned by [prompts](./prompts.md), step 1.

3b. **Describe accepted hand-offs** — `core/coord/src/lib.rs` (`lead_rules_with_devices`)
   - In: the lead's workers.
   - Does: supplies the first part of the locked `handoff` section after the common card sections.
   - List each worker's ID and name, then give the accepted `aic-assign` keys in this order: `to`, optional `session`, optional `device`, then final `task`. `task` may continue on later lines until the closing fence.
   - `to` matches one of this lead's workers by ID or name, without regard to case. A fence starts at the first column with `\`\`\`aic-assign`.
   - Show a real, working example accepted by `parse_blocks` and addressed to one of the lead's real workers. The task must say what to do, where to work, what output to make and what to report; the worker has not seen this conversation.
   - Out: worker identities and a valid example.
   - Fails: never; this is pure text construction.

3b2. **Describe hand-off scheduling and limits** — `core/coord/src/lib.rs` (`lead_rules_with_devices`)
   - In: the session rules, reports and `max_chain`.
   - Does: finishes the locked `handoff` section.
   - Use one block per task. Several blocks in one reply start their tasks in parallel. Give parallel workers non-overlapping file sets, or separate worktrees, so they never edit the same file at the same time [must].
   - For ordered work, give one task, wait for its report, then give the next task.
   - Omit `session` for `fresh`, which creates a new task session. `continue` reuses the worker's latest task session ID, or its direct-card session when it has no task. The server never copies engine session files.
   - Reports arrive only when a task is done or failed. A question wait sends no report, but that waiting worker still counts as working. A failure carries the worker and error text.
   - The prompt states the actual `max_chain` number passed by the runtime and says a human message resets the count. (The runtime's default is 20; see [card-runtime](./card-runtime.md).) After handing out work, end the reply and wait.
   - Out: scheduling, session, report and cap text; empty for a card with no workers.
   - Fails: never; this is pure text construction.

3c. **Write the locked device section** — `core/coord/src/lib.rs` (`lead_rules_with_devices`)
   - In: configured devices.
   - Does: supplies the locked `devices` section.
   - Device: when a remote device is configured, list `local` and every configured ID. On `aic-assign`, optional `device` selects the worker's saved running device; the runtime stops the worker if needed and changes its device. Unknown IDs are rejected.
   - Keep the section empty when there are no remote devices. Say "the engine" if the prompt must refer to it.
   - Out: device choices and switch behaviour.
   - Fails: never; this is pure text construction.

3c2. **Write the locked new-card section** — `core/coord/src/lib.rs` (`lead_rules_with_devices`)
   - In: card-creation permission and root/worker status.
   - Does: supplies the locked `new_cards` section.
   - New card: include `aic-new-card` only for a root card when the project has enabled lead-created cards. Give the keys in this order: `name`, optional `model`, optional comma-separated `tools`, optional `device`, then final multiline `prompt`.
   - Add a worker only for a new specialist or a reusable role. A new card belongs to the replying lead and starts on `local` unless `device` is given. Limits and unknown devices can reject it; report the tool's problem back to the human.
   - Show a real `aic-new-card` block that `parse_blocks` accepts. The system prompt itself is never searched for blocks.
   - Keep the section empty when its rule does not apply; never name the underlying engine product.
   - Cut repeated "use workers only when needed" wording and long explanations already supplied by block errors. This saves tokens on every card turn without removing a rule.
   - Out: text added after the card's worker-limit section. The lead is the only card taught to emit hand-off blocks.
   - Fails: never; this is pure text construction.

4. **Assign** — `core/server/src/runtime.rs` (`handle_reply`)
   - In: a lead's finished reply.
   - Does: creates one targeted AI task for each valid assign block. It uses the lead's unarchived `Hand-offs from <lead name>` group, creating a group when needed.
   - Does: `fresh` creates a session ID; `continue` reuses the last task or direct-card session ID. Name and device resolution happen before the queue is called. Worker replies are searched only for the safe `aic-question` block.
   - Fails: an unknown target, an unknown device, a bad block, or a limit reached sends a `problem_message` to the lead.

5. **Report** — `core/server/src/runtime.rs` (`handle_settled`)
   - In: a worker's run settling while it has an open assignment.
   - Does: a done or failed task sends one `report_message`. A `waiting_answer` task sends nothing, and remains in the sibling-working count. A busy lead gets terminal reports after its current run.

6. **Add a card** — `core/server/src/runtime.rs` (`handle_reply`)
   - In: a new-card block from a card in a project where the human switched this on.
   - Does: creates the card with the replying card as its parent, optional `device` (`local` when omitted, validated against the project's devices), and its prompt file filled in, marked as created by a lead.
   - Fails: when it is switched off, the device is unknown, the name is taken or the card limit is reached, the lead gets a `problem_message`.

## Tests

- `core/coord/tests/coord.rs`: steps 1 to 3, including broken blocks and CR LF; the lead rules contain the non-overlapping-file [must] rule; they teach the exact block keys, session default and configured cap; every example in the rules is accepted by `parse_blocks`; the assign example names one of the supplied real workers; worker rules say a worker cannot hand work on and may receive a direct human message; locked common rules retain memory, exact tools, approval rejection and the eight-call loop guard; the three-worker lead fixture stays below its stated bound (3,000 characters); and reports and internal messages contain no live block. Task-DAG tests belong to `core/tasks`; prompt-section tests belong to [prompts](./prompts.md).
- `core/server/tests/runtime.rs`: steps 4 to 6; the assembled prompt has the card prompt and prompt sections in order, the configured tools and cap; hand-off groups are reused or created; ID/name matching, session IDs without copying, devices, worker questions, waiting report timing, terminal reports, failures and new-card permission behave as documented. Prompt restart and resolution tests are owned by [prompts](./prompts.md).

## Open questions

- `context/flows/resources.md` says shared `memory.md` is readable by every card because it is injected or linked in card context. Step 3a gives a local card the real path, without injecting the text, so this is the "linked" reading. Does the human confirm that reading, and that nothing automatic is promised?
- `memory.md` is kept in the project folder on the core's device, and a remote card works under its own `<home>/.aic/projects/<project>/` folder. Nothing copies `memory.md` there. Should the runtime copy it to the remote project folder when the card starts, as it already writes `system-prompt.md` there?
- The same resources step says promotion may append to a card's `notes.md`, but `promote_memory` writes only project `memory.md`.
- Card-level `depends_on` is superseded by task dependencies. Old `Card.depends_on` values remain readable but have no scheduling effect and are no longer enforced.
- `context/flows/approvals.md` describes a gate and decisions delivered to a waiting runtime. Runtime code receives `ToolStarted` first and requests approval in a background task; rejection aborts the run, but the code does not show that the tool is held before it starts.

## Decisions

- 2026-12-19 [active] Assignments are blocks in a reply, not a command the agent runs, so nothing is installed on the agent's device.
- 2026-12-19 [replaced] A worker's reply is never searched for assign blocks, and text sent to a lead never contains a live block. Worker questions now require one narrowed exception.
- 2027-01-01 [must] Worker replies are searched only for `aic-question`; assignment, task and new-card blocks remain ignored. A question writes human-visible state and cannot trigger another card.
- 2026-12-19 [active] The rules given to a lead show real, working blocks. An earlier version broke up the example so the rules held no live block; that guarded against nothing, since a system prompt is never searched, and it showed agents a form the tool would not accept.
- 2026-12-19 [active] Each project has a cap on assignments per lead reply chain; see the card runtime.
- 2026-12-19 [replaced] Worker assignments default to `session: fresh` (clearing the worker's chat while keeping its notes, plan and scripts on disk). `Main` can pass `session: continue` for follow-ups.
- 2027-01-01 [must] `fresh` creates a new task session ID. `continue` reuses the latest task or direct-card session ID and never copies engine session files.
- 2026-12-20 [must] When delegating parallel work to multiple workers, `Main` must assign non-overlapping file sets (or use separate `git worktree` branches) so two agents never edit the same file at the same time.
- 2026-12-20 [replaced] Cards may declare DAG dependencies (`depends_on`) and optional sibling validation chaining.
- 2027-01-01 [must] Task dependencies replace card dependencies. `core/tasks` enforces the DAG atomically; the stored card field is compatibility-only data with no scheduling effect.
- 2027-01-01 [must] Prompt text says "the engine" rather than naming the underlying engine product.
- 2027-01-01 [must] Common, hand-off, device and new-card words are named sections. Editable sections resolve through [prompts](./prompts.md); tool-dependent sections stay locked.
