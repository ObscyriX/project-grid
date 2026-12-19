# Task: m2-05-coord

**Status:** done
**Model:** mai-code-2
**Flow file:** [assign-and-report](../flows/assign-and-report.md)
**Depends on:** nothing

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Implement the text handling for hand-offs between cards: finding assign and new-card blocks in a lead's reply, writing the report and problem messages a lead receives, and writing the rules added to a card's system prompt. Steps 1 to 3 of the flow file; steps 4 to 6 belong to a later task.

## Background

The project is a web app that runs AI agent sessions as cards. Its core is a Rust workspace with one package per part, so that any part can be replaced later. A package uses only what another package exports, and knowledge of one outside tool stays in one package.

## Files

Create or change only these. They exist already, holding the public interface with `todo!()` bodies:

- `core/coord/src/lib.rs`.

Do not touch:

- Nothing else in this package.
- Any `Cargo.toml`. Other tasks run at the same time. If you need a dependency that is not there, name it in your plan.
- Any file under a `tests` folder. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Any other package.

## Interface

The stub files hold it. Keep every public name and signature as it is, because the tests are compiled against them. Private items are yours to choose.

## Rules

- No dependencies: this package uses the standard library only.
- A fence counts only when it starts at the first column of a line. Info strings are matched after trimming.
- Text sent to a lead must never contain a live block. Break up any block fence in it, and check that `parse_blocks` on your output gives nothing.
- The rule texts are read by a language model: write them as short, plain instructions, and show the block format as an example indented by four spaces.
- It must build and pass on Windows and Linux.
- Do not run `cargo fmt` or any tool that rewrites files outside this brief. Format only your own files, for example `rustfmt --edition 2021 <file>`.
- Build and test only your own package (the check command below). Another package failing to build is not yours to fix.

## Out of scope

- Sending anything to an agent. Reading or writing files.

## Check

Run from the repo root:

```
cargo test -p aic-coord
```

Done means every test in that output passes.

## Your plan

- [x] Implement `parse_blocks` by walking the text line by line, recognizing only trimmed `aic-assign` and `aic-new-card` opening fences at column zero, and collecting blocks in source order through their closing column-zero fence.
- [x] For each recognized block, parse case-insensitive key lines until the last key (`task` for assigns, `prompt` for new cards); once found, capture that key's trimmed initial value plus the rest of the block verbatim up to the closing fence so later key-like lines remain part of the value.
- [x] Validate required and optional fields, including comma-separated tools, and return per-block errors for missing or empty required keys, unknown keys, and unclosed blocks without preventing later blocks from being parsed.
- [x] Implement `report_message` and `problem_message`, preserving the supplied text while breaking up every fence inside messages sent to a lead and confirming the resulting text yields no blocks from `parse_blocks`.
- [x] Implement `lead_rules` and `card_rules` with short plain-language instructions, worker-aware assign/new-card guidance, and four-space-indented examples so no rule text contains a live block.
- [x] Format only `core/coord/src/lib.rs`, run `cargo test -p aic-coord`, and record the real result in the brief.

## Questions

- nothing

## Looks wrong

- nothing

## Review of plan

Approved, 2026-12-19. Notes:

- Error messages must name the key or the problem in plain words: a missing or empty key names the key, an unknown key names it, and an unclosed block says it was never closed.
- A fence inside a block's last value ends the block only when it is a line of exactly three backticks at the first column (trailing spaces allowed).
- `report_message` wording is fixed by the tests: "N workers still running", "1 worker still running", "No workers still running", and "(no reply text)" for an empty reply.

## Result

```text
    Blocking waiting for file lock on build directory
   Compiling serde_core v1.0.230
   Compiling aic-coord v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\coord)
   Compiling serde_json v1.0.157
    Finished `test` profile [unoptimized + debuginfo] target(s) in 14.59s
     Running unittests src\lib.rs (target\debug\deps\aic_coord-aff100ccf71723b1.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\coord.rs (target\debug\deps\coord-e736c250c95817a0.exe)

running 12 tests
test messages_sent_to_a_lead_never_contain_a_working_block ... ok
test one_assignment ... ok
test several_assignments_keep_their_order ... ok
test card_rules_name_the_files ... ok
test lead_rules_explain_the_blocks_and_list_the_workers ... ok
test the_task_runs_to_the_end_of_the_block ... ok
test text_without_blocks_gives_nothing ... ok
test windows_line_endings_and_spacing_are_accepted ... ok
test a_good_block_after_a_broken_one_still_counts ... ok
test a_new_card_block ... ok
test a_report_names_the_worker_and_how_many_are_still_running ... ok
test broken_blocks_are_reported_not_dropped ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

   Doc-tests aic_coord

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Handover

Done: implemented all text handling in steps 1 to 3, including parsing, per-block errors, fence-safe lead messages, and card/lead rules. Formatted only `core/coord/src/lib.rs`.

Left: nothing.

Surprised by: the build briefly waited for another agent's Cargo directory lock, then completed normally.

Outside listed files: nothing; only this task brief and `core/coord/src/lib.rs` changed.

## Follow-up 1 (lead agent, 2026-12-19)

Reading the rules in the running app showed two problems, both mine as the author of the first brief:

1. `lead_rules` showed the example block indented and with its fence broken up, so that the rules held no live block. A system prompt is never searched for blocks, so that guarded against nothing, and it taught agents a form `parse_blocks` rejects.
2. `card_rules` named the files but did not say how to keep them.

The flow file (step 3 and a new decision) and the last three tests in `core/coord/tests/coord.rs` now say what is wanted. Rewrite `lead_rules` and `card_rules`. Do not pass the rules through the fence-breaking helper; keep that for `report_message` and `problem_message`, which must still never contain a live block.

`lead_rules`, in this order, as short plain instructions:

- A heading, then the workers as a list: name, and what it is for when given.
- How to give a task: a real `aic-assign` block, fence at the first column, whose `to` is the first worker's name and whose `task` is a sentence explaining what a good task says (the worker has not seen this conversation, so say what to do, where, and what to report back). Say that the three backticks must be at the start of a line.
- One block per task. Several blocks in one reply start their workers at the same time.
- When steps must happen in order, give one task, wait for its report, then give the next.
- Each worker's report arrives as a message. After handing out work, end the reply and wait.
- Use workers only when the task needs them.
- When cards may be added: a real `aic-new-card` block with `name`, optional `model` and `tools`, and `prompt`, and one line saying when to use it. With no workers and cards allowed, only this part is given.

`card_rules`, as a short list:

- Notes file: read it before you start a task; keep it short (what the card is for, where things stand, decisions and why, what comes next); rewrite it as things change.
- Detailed notes file: add to the end of it what you did and found, with dates; read it only when the short notes are not enough.
- Plan file: before work with more than one step, write the steps as a checklist, `- [ ]` to do, `- [~]` doing, `- [x]` done; rewrite the whole file each time a step changes; the human watches it.
- Scripts folder: save a command or script you will need again as `<scripts folder>/<name>/` holding the script and a `SKILL.md` that starts with a `---` line, `name:`, `description:` and a closing `---` line, then how to run it; look there before writing something from scratch. Show the `SKILL.md` header indented by four spaces.

Keep `card_rules` under 2,500 characters. Change only `core/coord/src/lib.rs`. Check: `cargo test -p aic-coord`.

### Result of follow-up 1

```text
   Compiling aic-coord v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\coord)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.79s
     Running unittests src\lib.rs (target\debug\deps\aic_coord-aff100ccf71723b1.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\coord.rs (target\debug\deps\coord-e736c250c95817a0.exe)

running 13 tests
test a_good_block_after_a_broken_one_still_counts ... ok
test a_new_card_block ... ok
test a_report_names_the_worker_and_how_many_are_still_running ... ok
test broken_blocks_are_reported_not_dropped ... ok
test card_rules_say_how_to_keep_each_file ... ok
test lead_rules_teach_a_block_the_parser_accepts ... ok
test messages_sent_to_a_lead_never_contain_a_working_block ... ok
test lead_rules_teach_adding_a_card_only_when_allowed ... ok
test one_assignment ... ok
test several_assignments_keep_their_order ... ok
test text_without_blocks_gives_nothing ... ok
test the_task_runs_to_the_end_of_the_block ... ok
test windows_line_endings_and_spacing_are_accepted ... ok

test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests aic_coord

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```