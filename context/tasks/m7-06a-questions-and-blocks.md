# Task: question and task blocks

**Status:** done
**Model:** mai-code-2
**Flow file:** [question-cards](../flows/question-cards.md)
**Depends on:** m7-05-task-store

Read this brief, [task queue](../flows/task-queue.md), [prompts](../flows/prompts.md) and AGENTS.md. Write a plan and stop. Do not write production code before approval.

## Goal

Extend the pure coordination parser with `aic-question` and `aic-task`, and teach AI cards the exact forms through locked prompt sections. Keep a worker unable to assign, create tasks, or add cards.

## Files

Change only:

- `core/coord/src/lib.rs`: `Block`, `parse_blocks`, parsers, prompt defaults and locked hand-off/question wording.
- `core/coord/tests/coord.rs`: parser, prompt and safety cases below.

Do not change `core/tasks`, `core/server`, card runtime, UI or prompt override storage.

## Interface

The pure coordination contract is:

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionItem {
    pub number: u32,
    pub question: String,
    pub options: Vec<String>,
    pub recommended: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionBlock {
    pub items: Vec<QuestionItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskBlock {
    pub group: String,
    pub title: String,
    pub kind: String,
    pub target: Option<String>,
    pub order: Option<i64>,
    pub depends_on: Vec<String>,
    pub related: Vec<String>,
    pub sequence: bool,
    pub command: Option<String>,
    pub script: Option<String>,
    pub cwd: Option<String>,
    pub timeout_seconds: Option<u64>,
    pub details: String,
}

pub enum Block {
    Assign { /* unchanged */ },
    NewCard { /* unchanged */ },
    Question(QuestionBlock),
    Task(TaskBlock),
}

pub fn block_allowed_for_card(block: &Block, is_worker: bool) -> bool;
```

`CardPromptInput` gains `pub is_runner: bool`. `assemble_card_prompt` returns no
text for a runner. This lets the pure package prove the runner omission without
knowing the store's `CardKind`. The runtime must not otherwise assemble a runner
prompt.

## Exact prompt change

Do not change `ask_first`; `core/coord/tests/coord.rs` keeps its pinned bytes unchanged. Add one locked section key `questions`, after `ask_first`, only in AI card assembly. User Chat and runners omit it.

The section's text and exact working example are in `context/flows/prompts.md`. It says a plain-text question does not pause and teaches the accepted keys.

## Cases

Add tests to `core/coord/tests/coord.rs`:

- Existing `unedited_card_prompt_keeps_todays_words_except_for_ask_first` changes its exact expected AI prompt to insert `QUESTIONS_DEFAULT_TEXT` immediately after unchanged `ASK_FIRST_TEXT`; no other prompt words move.
- Existing `prompt_catalog_names_editable_and_locked_sections` expects keys: `ask_first`, `questions`, `memory`, `notes`, `scripts`, `user_chat`, `tools`, `safety`, `worker_limits`, `handoff`, `devices`, `new_cards`, `user_chat_actions`; editable indexes stay `ask_first`, `memory`, `notes`, `scripts`, `user_chat`, and `questions` is locked.
- Existing `user_chat_prompt_keeps_its_old_words_and_adds_ask_first` stays byte-for-byte `TODAY_USER_CHAT_PROMPT`; its taught-block count remains one and the question section is absent.
- Existing `prompt_resolution_is_project_then_global_then_default_and_blank_disables` stays for `ask_first`; locked `questions` has no global/project text and cannot be overridden.
- Existing `remote_memory_is_omitted_and_the_locked_tool_and_worker_rules_remain` changes only by also requiring the question block and locked wording.
- `aic_question_parses_one_or_more_items_and_options`
- `aic_question_rejects_missing_question_or_recommendation`
- `aic_question_rejects_empty_duplicate_or_invalid_recommended_option`
- `aic_question_accepts_case_crlf_trailing_text_and_requires_closed_fence`
- `two_question_blocks_are_returned_in_reply_order_for_the_server_to_join`
- `plain_text_question_is_not_a_block`
- `aic_task_parses_ai_command_sequence_dependencies_and_related`
- `aic_task_rejects_unknown_keys_missing_group_title_or_details_and_bad_kind`
- `aic_task_takes_final_multiline_details`
- `lead_prompt_teaches_exact_task_and_question_examples`
- `ask_first_default_text_is_unchanged`
- `questions_is_locked_and_directly_after_ask_first_for_ai_cards`
- `questions_is_absent_from_user_chat_and_runners`
- `worker_question_block_is_allowed_but_assignment_task_and_new_card_are_rejected`
- `every_prompt_example_round_trips_through_parse_blocks`
- `hand_off_and_question_sections_remain_below_prompt_size_budgets`

## Rules

- First-column fenced blocks and CRLF follow the existing parser style.
- `aic-question` is accepted anywhere in the reply; ordinary text may follow it.
- The parser returns each question block in reply order. The server joins multiple
  blocks into one durable question card and renumbers their items continuously.
- Parsing remains pure and knows no SQLite, card runtime, API or engine session format.
- A task block contains only the fields in `task-queue.md`; a command form follows `runner-cards.md`.
- Keep user-visible wording engine-neutral.

## Check

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-coord-" + $PID)
cargo test -p aic-coord
```

## Parallel work

Can run beside host-only work in `m7-06c-runner`. It must finish before `m7-06b2-task-runtime`.

## Your plan

- [x] In `core/coord/src/lib.rs`, add the exact `QuestionItem`, `QuestionBlock`, and
      `TaskBlock` public shapes, plus `Block::Question` and `Block::Task`; keep the
      existing `Assign` and `NewCard` fields and errors unchanged.
- [x] Grow `parse_blocks` by dispatching the new first-column fence names to
      dedicated parsers while retaining the current first-column/trimmed fence
      opening, CRLF handling, unknown-code-fence skipping, closing-fence check and
      existing `aic-assign`/`aic-new-card` grammar. Do not route the old block
      kinds through a stricter new generic parser, so everything they accept
      today still has the same result.
- [x] Parse every closed `aic-question` wherever it occurs in the reply, return
      multiple question blocks and all other blocks in reply order, and do not
      require whitespace-only content after a question. Within one block, require
      each item to start with `question:`, accept optional `options:`, require
      `recommended:`, assign 1-based item numbers, trim values, reject empty or
      duplicate options and a recommendation outside a non-empty option list,
      ignore key case, and preserve the existing closed-fence error style.
- [x] Parse `aic-task` with the task-queue keys and defaults: final multiline
      `details`, required group/title/details, `kind` default `ai`, optional
      target/order, comma-separated dependencies/related, `sequence` default
      false, and exactly-one command or script only for a command task. Preserve
      the rest of each final `details` line literally after outer trim, and give
      clear block errors for unknown keys, bad integers/booleans/kind and missing
      required fields.
- [x] Add `block_allowed_for_card`: questions are allowed for both root and
      worker cards; assignment, task and new-card blocks are allowed only for
      roots. This is the pure-card safety boundary; it does not add task or
      question runtime behaviour to `core/server`.
- [x] Add `QUESTIONS_DEFAULT_TEXT` and locked `PromptSectionKey::Questions`
      directly after `AskFirst`. Make prompt catalog validation treat it as a
      locked, no-override, no-placeholder section and leave
      `ASK_FIRST_DEFAULT_TEXT` byte-for-byte unchanged.
- [x] Add `is_runner` to `CardPromptInput`. `assemble_card_prompt` will return
      `""` immediately for runners, then assemble AI cards as own prompt,
      unchanged `ask_first`, locked `questions`, and all existing sections in
      their current order. `assemble_user_chat_prompt` stays unchanged, so User
      Chat never receives `questions`. Add the field to coord test inputs only;
      server construction is part of m7-06b1.
- [x] Add the exact parseable task example to both the static handoff definition
      and the dynamic `lead_rules_with_devices` wording, in the current
      assignment/task/new-card order. Keep the existing non-overlapping, worker
      limit, session, device, engine-neutral and size-budget wording intact.
- [x] Run no formatter across the package and change no tests or flow files in
      the Code step. Use the checked-in `core/coord/tests/coord.rs` as the
      contract; if it has moved again, stop rather than adapting production to an
      unapproved variant.
- [x] Run the brief's `cargo test -p aic-coord` check with its absolute
      `$env:TEMP` target directory, paste the real output into **Result**, and
      record the files and any surprises in **Handover**.

Questions / discrepancies found while planning:

- The test author has now made `aic-question` count anywhere: the current
  `aic_question_accepts_case_crlf_trailing_text_and_requires_closed_fence`
  accepts prose after the fence and
  `two_question_blocks_are_returned_in_reply_order_for_the_server_to_join`
  accepts two separated question blocks. The brief now matches that updated
  test contract, but `question-cards.md` step 1 and its Starts-at still say the
  block is last. The lead must update/approve the flow before Code under the
  repo rules.
- The prompt itself still says "end your reply" when using a question. I plan to
  preserve that locked wording from `prompts.md`; the parser acceptance rule is
  broader than the taught preference. Confirm that is intentional.
- `m7-06a` says tests are to be changed, while the Task briefs rule says a Code
  sub-agent must not change tests. The present tests already contain the full
  contract, so this plan treats them as prewritten and immutable.

## Review of plan

Approved, with these answers.

1. `question-cards.md` "Starts at" is corrected. A block counts anywhere in the reply; the server joins several.
2. Yes, intentional: the prompt teaches ending with the block, and the parser forgives text after it.
3. The tests are prewritten and final. Do not change them.
4. A `|` inside an option cannot be written in this format. Say so in the prompt text only if it costs one short phrase; otherwise leave it.

## Result

```text
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ('aic-coord-' + $PID)
cargo test -p aic-coord

running 41 tests
test result: ok. 41 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
Doc-tests aic_coord: test result: ok. 0 passed; 0 failed
```

The later combined regression command reached a test outside this brief:

```text
cargo test -p aic-server -p aic-cli

prompt_catalogs_resolve_global_and_project_overrides_in_order
left: ["ask_first", "questions", "memory", ...]
right: ["ask_first", "memory", ...]
test result: FAILED. 49 passed; 1 failed
```

The CLI suites completed 14/14, and `cargo test -p aic-server --test runtime`
completed 48/48.

## Handover

- Implemented in `core/coord/src/lib.rs`: question/task block shapes and parsers,
  question-anywhere reply-order handling, root/worker block policy, the locked
  AI-only questions prompt, runner prompt omission, and parseable task examples.
- Existing prompt and block contracts in `core/coord/tests/coord.rs` all pass.
  The test file and both flow files were not changed.
- Blocker for final "done": `core/server/tests/http.rs` still pins the old
  prompt catalog without `questions`. Updating that test is outside this
  task's allowed files, so status remains `coding` for the lead to resolve.
- `rustfmt --edition 2024 core\coord\src\lib.rs` was run; no package-wide
  formatter was run.

Lead check, 2027-01-01 20:12: coord 41, store 34, server 102 and cli 14 tests pass. Two test defects were corrected by the test author. Until m7-06b3 is done the server parses `aic-question` and `aic-task` and ignores them, although the prompts already teach them: do not release a build between the two.
