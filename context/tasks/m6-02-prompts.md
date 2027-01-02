# Task: m6-02-prompts

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [assign-and-report](../flows/assign-and-report.md) (steps 3a, 3b, 3c), [card-runtime](../flows/card-runtime.md) (step 8), [project-chats](../flows/project-chats.md) (step 1)
**Depends on:** m6-01-engine-wording-tools

Read this brief, the flow files above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

The text the tool adds to an agent's system prompt says what the tool really does, and nothing else. Every card is told where its notes, plan, scripts and (for a local card) the shared project memory are, which tools it has, and what aborts a run. A lead is also told the hand-off rules, including the non-overlapping-files rule and the hand-off cap. The User Chat's prompt promises only what the server carries out.

## Background

Grid gives each card's agent a system prompt made of the card's own `prompt.md` plus rules the tool writes. A card with workers is a lead: it hands out work by writing `aic-assign` blocks in its reply, which `parse_blocks` reads. A cross-check on 2027-01-01 found the prompts leave out rules the runtime enforces (the cap of `max_chain` hand-offs, that workers cannot hand work on, the loop guard) and one `[must]` rule (parallel workers get non-overlapping files).

## Files

Create or change only these:

- `core/coord/src/lib.rs`: `card_rules`, `lead_rules`, `lead_rules_with_devices`, `project_assistant_prompt`. Nothing else in the file: the parser, `report_message`, `problem_message` and `validate_dependencies` stay as they are.
- `core/server/src/runtime.rs`: `system_prompt_for` and what it needs passed in (paths, the card's tool list, whether the card is local, the cap). No other behaviour.
- `core/server/src/http.rs`: only the call site of `project_assistant_prompt` if its signature changes.

Do not touch:

- Any test file. The tests are written before you start; if one looks wrong, stop and say so.
- Any flow file, `context/plan.md`, anything under `ui/`.
- How hand-offs, approvals, the loop guard or sessions behave. This task changes words, and the values passed into them.

## Interface

The tests written for this task are the interface: `core/coord/tests/coord.rs` and the prompt cases in `core/server/tests/runtime.rs`.

## Rules

- Follow the order and content of steps 3a to 3c exactly. They list each rule the prompt must state.
- The examples in the lead rules stay real blocks that `parse_blocks` accepts and that name one of the lead's real workers (decision of 2026-12-19, still active).
- The memory rule is given only to a card on the core's device; a card on another device gets no memory rule.
- The cap stated in the prompt is the runtime's real `max_chain`, passed in, not a number written into the text.
- Say a rejected tool call aborts the run only "when approvals are on"; do not tell the agent approvals are always in force.
- Prompt text never names the underlying engine product.
- Keep within the size bounds the tests set. These words are sent on every turn.
- Format only your own files (`rustfmt <file>`); never `cargo fmt`.

## Out of scope

- Copying `memory.md` to a remote device, enforcing `depends_on`, changing when approvals are asked. These are open questions for the human in the assign-and-report flow.
- The User Chat's tools, context size and thread storage: task m6-03.

## Check

Run from the repo root:

```
cargo test --workspace
```

Done means every test passes, with `test result: ok` for every test binary and no `FAILED` line.

## Your plan

- [x] Implement the fixed `CardRulesInput` and `WorkerInfo` types plus the new `card_rules`, `lead_rules`, and `lead_rules_with_devices` signatures in `core/coord/src/lib.rs`, changing only the prompt-construction functions.
- [x] Replace `project_assistant_prompt` in `core/coord/src/lib.rs` with the exact honest control-plane wording below; keep `parse_blocks`, `report_message`, `problem_message`, and `validate_dependencies` unchanged.
- [x] Update `system_prompt_for` and its data assembly in `core/server/src/runtime.rs` to pass all paths, exact tools, worker status, local-only memory, worker ID/name/empty `about`, device IDs, card-creation permission, and `self.options.max_chain`.
- [x] Verify the production call sites listed below; keep the `core/server/src/http.rs` call unchanged because `project_assistant_prompt` keeps its existing two-argument signature.
- [x] Format only `core/coord/src/lib.rs` and `core/server/src/runtime.rs` with `rustfmt` on those files, run `cargo test --workspace`, paste the real output, and complete the handover.

### Planned exact prompt text

Exact `card_rules` output for a local worker with `tools = ["read", "bash"]` and the listed fixture paths (1,224 ASCII characters, excluding the Markdown display fence; the test bound is strictly less than 2,000):

````text
- `/project/memory.md`: It is shared by the project. Read it when the task may use facts or decisions shared by other cards.
- `/project/cards/main/notes.md`: Read this before you start. Keep it short; rewrite its purpose, current state, decisions, reasons and next step as they change.
- `/project/cards/main/notes-detail.md`: append dated details of work and findings. Read it only when the short notes are not enough.
- `/project/cards/main/plan.md`: For work with several steps, rewrite the whole file as a checklist: `- [ ]` to do, `- [~]` doing, `- [x]` done.
- Scripts: Look in both `/project/scripts` (shared) and `/project/cards/main/scripts` (private) before writing a reusable command. Save a reusable script in `<folder>/<name>/` with a `SKILL.md` whose opening front matter is:

---
name:
description:
---

Then explain how to run it.
- Tools: the exact saved list is `read, bash`. Do not promise other tools.
- Safety: when approvals are on, a rejected tool call aborts the run; eight identical calls in a row also abort it, so change the method instead of retrying the same call.
- Worker limits: this card cannot hand work on or create cards; it reports in an ordinary reply. A human may message it directly.
````

For a card without a saved list, only the Tools sentence will instead be `- Tools: the engine's default tools apply.` A remote card will receive no memory bullet, and a non-worker will receive no Worker limits bullet.

Exact `lead_rules_with_devices` output for worker-a/Worker A (`implements`), worker-b/Worker B (`tests`), worker-c/Worker C (`reviews`), devices `["obs-box"]`, card creation enabled, and `max_chain = 7` (2,403 ASCII characters, excluding the Markdown display fence; the test bound is strictly less than 3,000):

````text
## Workers
- `worker-a` (`Worker A`): implements
- `worker-b` (`Worker B`): tests
- `worker-c` (`Worker C`): reviews

Accepted `aic-assign` keys, in order: `to`, optional `session`, optional `device`, final `task`. `task` may continue on later lines until the closing fence. `to` matches a worker by ID or name, without regard to case. An `aic-assign` fence begins at the start of a line (the first column):

```aic-assign
to: worker-a
task: what to do: implement the requested change; where: work in the project; what output: make the patch; what to report: summarize the result and checks; the worker has not seen this conversation.
```

Use one block per task. Several blocks in one reply start their tasks at the same time. Give parallel workers non-overlapping file sets, or separate worktrees, so they never edit the same file at the same time. For ordered work, give one task, wait for its report, then give the next task.

Omit `session` for `fresh`; `session: fresh` is the default and clears the worker's chat session while keeping notes.md, notes-detail.md, plan.md, scripts and shared memory. Use `session: continue` only for a quick follow-up or fix to the task that worker has just finished; every brief must be self-contained.

Reports arrive as ordinary messages with the worker's last reply and the count of sibling workers still running. A model error or crash produces a failed result with the worker and error text. Make at most 7 assignments before a human message resets the count. After handing out work, end the reply and wait. The system prompt is never searched for blocks.

## Devices
Configured choices are `local` and `obs-box`. On `aic-assign`, optional `device` selects the worker's saved running device; the tool stops the worker if needed and changes its device. Unknown IDs are rejected.

## New cards
Add a worker only for a new specialist or a reusable role. A new card belongs to the replying lead and starts on `local` unless `device` is given. Limits and unknown devices can reject it; report the tool's problem back to the human.
Accepted `aic-new-card` keys, in order: `name`, optional `model`, optional comma-separated `tools`, optional `device`, final multiline `prompt`.

```aic-new-card
name: Specialist
model: provider/model
tools: read, grep
device: local
prompt: You are a specialist for the project. Complete the requested role and report the result.
```
````

The production function inserts the passed `max_chain` instead of the shown 7. `lead_rules(workers, can_add_cards, max_chain)` will delegate to this text with an empty device list; with no workers and no permission it returns empty, and with only card permission it omits the assign section and its example.

Exact `project_assistant_prompt("Demo Project", "demo")` output (593 ASCII characters):

````text
You are the Project Assistant for 'Demo Project' (id: 'demo') in the project's control plane.

Card status, errors, plans and project memory come only from the supplied read-only snapshot. Main and worker cards are the execution plane. You cannot run shell or file tools or edit repository code.

The only action carried out by the server is a valid `aic-new-card` block:

```aic-new-card
name: Specialist
prompt: You are a specialist for the project. Complete the requested role and report the result to the human.
```

Ask for missing details, explain the snapshot, and keep replies concise.
````

### Call sites and values

- `core/server/src/runtime.rs::system_prompt_for` is the production caller of both `card_rules` and `lead_rules_with_devices`.
  - It gets `prompt`, `notes`, `notes_detail`, `plan`, `shared_scripts`, `scripts`, and the other device-specific paths from `ResolvedPaths`, built by `resolve_paths`.
  - It passes `card.tools.as_deref()` as the tool list, so the prompt names the saved list exactly; `None` selects `engine's default tools apply`.
  - It decides that the card is on the core's device with the saved `card.device == "local"` convention already used throughout the runtime. Only then it passes `Some(&self.store.project_dir(&project.id).join("memory.md").to_string_lossy())`; a configured remote device passes `None`.
  - It passes `card.parent.is_some()` as worker status.
  - It builds workers from `project.cards` whose `parent` equals this card's ID, passing the saved `id`, saved `name`, and an empty `about` because `Card` stores no role description.
  - It passes configured `project.devices` IDs in order, `project.lead_can_add_cards && card.parent.is_none()`, and the real `self.options.max_chain`; the prompt never writes the runtime default.
- `Runtime::system_prompt` calls `system_prompt_for(project, card, paths)` for inspection; `start_locked` calls the same helper before writing `system-prompt.md` on the card's device and starting the engine.
- `core/coord/src/lib.rs::lead_rules` is an internal call site of `lead_rules_with_devices`; it passes an empty device list and forwards `can_add_cards` and `max_chain`.
- `core/server/src/http.rs::build_project_context_snapshot` is the production caller of `project_assistant_prompt`; it continues to pass `project.name` and `project.id`, so its call requires no edit.
- The direct callers in `core/coord/tests/coord.rs` and `core/server/tests/runtime.rs` are the prewritten contract tests, not production edits.

### Required phrases and rule coverage

- The common-text required phrases are all present: `/project/memory.md`, `shared by the project`, `facts or decisions`, both notes paths, the plan path, both script paths, `- [ ]`, `- [~]`, `- [x]`, `SKILL.md`, `name:`, `description:`, `Read this before you start`, `purpose`, `current state`, `decisions`, `reasons`, `next step`, `only when the short notes are not enough`, `whole file`, `append`, `both`, `read, bash`, `when approvals are on`, `rejected`, `aborts the run`, `eight identical calls in a row`, `change the method`, `cannot hand work on`, `create cards`, `ordinary reply`, and `human may message it directly`. The no-tools branch contains exactly `engine's default tools apply`.
- The lead text contains every required lead phrase: worker IDs, names, and supplied `about` values; `start of a line`; `at the same time`; `Use one block per task`; `non-overlapping`; `one task, wait for its report, then give the next`; `ID or name`; `without regard to case`; `session: fresh`; `session: continue`; `default`; the exact `Omit `session` for `fresh``; `self-contained`; `notes.md`; `notes-detail.md`; `plan.md`; `scripts`; `shared memory`; `chat session`; `keeping`; `quick follow-up`; `ordinary messages`; `workers still running`; `model error`; `crash`; `failed result`; `at most 7 assignments`; `human message resets`; `end the reply and wait`; and `system prompt is never searched`.
- The device/new-card phrases are present: `local`, `obs-box`, `saved running device`, `stops`, `changes its device`, `unknown IDs are rejected`, `new specialist`, `reusable role`, `replying lead`, `starts on `local``, `Limits`, `unknown devices`, and `report the tool's problem back to the human`. The accepted-key sentences are in the required parser order.
- The parsed examples satisfy every example phrase: `what to do`, `where`, `what output`, `what to report`, and `the worker has not seen this conversation`; the assign target is the real listed `worker-a`, and both examples are accepted `aic-*` blocks.
- Step 3a is represented in exact flow order: local memory; short notes; detailed notes; plan; scripts; exact/default tools; approval and loop safety; worker limits.
- Step 3b is represented by the real worker list, ordered assign keys, parser-valid first-column example, target matching, one-block/parallel/non-overlap/ordered rules, fresh/continue semantics, report and failure semantics, real cap and reset, and end-and-wait rule.
- Step 3c is represented by the device list and switching/rejection rules, permission-gated new-card rules and ordered keys, a parser-valid new-card example, ownership/default-local/rejection reporting, and the statement that the system prompt itself is never searched. The lead wrapper remains empty for a no-worker, no-add card.
- The User Chat text contains `Demo Project`, `demo`, `control plane`, `supplied read-only snapshot`, `status`, `errors`, `plans`, `memory`, and `aic-new-card`; its only parsed block is a new-card example. It contains none of the forbidden action names or file/shell-access promises and does not contain a standalone underlying engine product name.

### Questions and contradictions

- **Questions:** None; the supplied flow steps and test contract fully define the signatures, call values, wording, and bounds.
- **Looks wrong or contradictory:** The current production code still has the old two-argument prompt implementation and missing runtime values, which is exactly the failing state this task is meant to replace. `WorkerInfo.about` is required by the tests even though `Card` has no stored description, so the runtime must deliberately pass `String::new()` rather than inventing a role description. No flow or test correction is needed.

## Review of plan

Approved, with three corrections.

1. Worker list with no description. In production `about` is always empty, so `- \`worker-a\` (\`Worker A\`): ` would end in a dangling colon. When `about` is empty, write the line without the colon and the description: `- \`worker-a\` (\`Worker A\`)`. Keep `: <about>` only when it is not empty.

2. New-card example. The example is a real block an agent will copy. `model: provider/model` would teach it to create a card with a model that does not exist. Make the example hold only the two required keys, `name` and `prompt`; the sentence before it already lists the optional keys and their order. If a test requires the optional keys inside the example itself, stop and tell me which test instead of working around it.

3. Do not add anything the flow steps 3a to 3c and the tests do not ask for, and do not pad: if a sentence can be cut without losing a rule or a phrase a test requires, cut it. These words are sent on every turn.

Everything else as planned: the memory bullet only for a card whose device is `local`, the real `max_chain` passed in, the tool list from the card.

## Result

Real output from `cargo test --workspace --no-fail-fast --quiet` after the final fix (no `FAILED` line):

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.83s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.19s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.80s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.19s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.56s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.05s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.84s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 35 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 19.60s
test result: ok. 39 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.93s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.02s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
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

Done: prompt constructors and runtime wiring are complete; the `http.rs` call stayed unchanged; all tests pass. Left: human review only. Surprise: an existing HTTP test also requires the exact sentence `Never edit repository code`; the prompt now uses that wording.

Final `card_rules` text for a local worker with a tool list (1,210 characters, including the final newline; bound `< 2,000`):

````text
- `/project/memory.md`: It is shared by the project. Read it when the task may use facts or decisions shared by other cards.
- `/project/cards/main/notes.md`: Read this before you start. Keep it short; rewrite its purpose, current state, decisions, reasons and next step as they change.
- `/project/cards/main/notes-detail.md`: append dated details of work and findings. Read it only when the short notes are not enough.
- `/project/cards/main/plan.md`: For work with several steps, rewrite the whole file as a checklist: `- [ ]` to do, `- [~]` doing, `- [x]` done.
- Scripts: Look in both `/project/scripts` (shared) and `/project/cards/main/scripts` (private) before writing a reusable command. Save it in `<folder>/<name>/` with a `SKILL.md` whose opening front matter is:

---
name:
description:
---

Then explain how to run it.
- Tools: the exact saved list is `read, bash`. Do not promise other tools.
- Safety: when approvals are on, a rejected tool call aborts the run; eight identical calls in a row also abort it, so change the method instead of retrying the same call.
- Worker limits: this card cannot hand work on or create cards; it reports in an ordinary reply. A human may message it directly.
````

Final `lead_rules_with_devices` text for three production workers with no stored descriptions, device `obs-box`, card creation enabled, and cap 7 (2,311 characters, including the final newline; bound `< 3,000`):

````text
## Workers
- `worker-a` (`Worker A`)
- `worker-b` (`Worker B`)
- `worker-c` (`Worker C`)

Accepted `aic-assign` keys, in order: `to`, optional `session`, optional `device`, final `task`. `task` may continue on later lines until the closing fence. `to` matches a worker by ID or name, without regard to case. Put ```aic-assign at the start of a line (the first column):

```aic-assign
to: worker-a
task: what to do: implement the requested change; where: work in the project; what output: make the patch; what to report: summarize the result and checks; the worker has not seen this conversation.
```

Use one block per task. Several blocks in one reply start their tasks at the same time. Give parallel workers non-overlapping file sets, or separate worktrees, so they never edit the same file at the same time. For ordered work, give one task, wait for its report, then give the next task.

Omit `session` for `fresh`; `session: fresh` is the default and clears the worker's chat session while keeping notes.md, notes-detail.md, plan.md, scripts and shared memory. Use `session: continue` only for a quick follow-up or fix to the task that worker has just finished; every brief must be self-contained.

Reports arrive as ordinary messages with the worker's last reply and the count of sibling workers still running. A model error or crash produces a failed result with the worker and error text. Make at most 7 assignments before a human message resets the count. After handing out work, end the reply and wait. The system prompt is never searched for blocks.

## Devices
Configured choices are `local` and `obs-box`. On `aic-assign`, optional `device` selects the worker's saved running device; the tool stops the worker if needed and changes its device; unknown IDs are rejected.

## New cards
Add a worker only for a new specialist or a reusable role. A new card belongs to the replying lead and starts on `local` unless `device` is given. Limits and unknown devices can reject it; report the tool's problem back to the human. Accepted `aic-new-card` keys, in order: `name`, optional `model`, optional comma-separated `tools`, optional `device`, final multiline `prompt`.

```aic-new-card
name: Specialist
prompt: You are a specialist for the project. Complete the requested role and report the result.
```
````

Final `project_assistant_prompt` text (597 characters, no final newline):

````text
You are the Project Assistant for 'Demo Project' (id: 'demo') in the project's control plane.

Card status, errors, plans and project memory come only from the supplied read-only snapshot. Main and worker cards are the execution plane. You cannot run shell or file tools. Never edit repository code.

The only action carried out by the server is a valid `aic-new-card` block:

```aic-new-card
name: Specialist
prompt: You are a specialist for the project. Complete the requested role and report the result to the human.
```

Ask for missing details, explain the snapshot, and keep replies concise.
````
