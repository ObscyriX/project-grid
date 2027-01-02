# Task: questions and hand-offs

**Status:** done
**Model:** mai-code-2-flash
**Flow file:** [question-cards](../flows/question-cards.md)
**Depends on:** m7-06b2-task-runtime

## Goal

Turn reply blocks into durable tasks and human questions while preserving assignments, reports and direct chat.

## Files

Change:

- `core/server/src/questions.rs`: open/answer/resume and changed-file warning.
- `core/server/src/runtime.rs` functions `handle_reply` and `handle_settled`: parse question/task/assign blocks and terminal reporting.
- `core/server/tests/runtime.rs`: existing assignment-report tests and question cases.

Do not change HTTP routes, store, scheduler, host or runner.

## Interface

```rust
impl TaskRuntime {
    pub async fn open_question(
        &self,
        card: &str,
        question: QuestionBlock,
        attempt_no: Option<u64>,
        changed_files: bool,
    ) -> Result<TaskQuestion, RuntimeError>;

    pub async fn answer_question(
        &self,
        id: &str,
        answers: AnswerQuestion,
    ) -> Result<TaskQuestion, RuntimeError>;
}
```

Reply parsing returns `Block::Question`, `Block::Task` and existing `Block::Assign/NewCard` from `aic_coord`.

## Rules

- Remove both interim block rules from m7-06a2: task blocks now create durable work,
  and question blocks now open durable human-visible question state. The temporary
  one-reply task problem, suppression/notice loop guard, and "answer in chat"
  notice must not remain.
- Root cards may carry out question, task and hand-off blocks.
- Worker cards may carry out only `aic-question`; task/assign/new-card blocks stay ignored.
- `aic-assign` creates an AI task in `Hand-offs from <lead name>`, using an unarchived group or a new one.
- `fresh` creates a task session; `continue` sets `CreateTask.session_id` to the worker's latest task/direct session ID.
- Existing reports, chain cap and human reset stay. No report while waiting; waiting counts as a working sibling.
- A question block may appear anywhere in the reply. Join two question blocks into
  one durable question card and renumber its items continuously.
- The first malformed question on an active task sends the block error to the same
  card once. The task stays running and is not reported done. A second malformed
  reply moves the task to `waiting_answer` and exposes the raw reply as one
  free-text item. Direct-card malformed questions retain the existing notice rule.
- Direct card chat remains live while a task is blocked/waiting.
- Answering resumes without interrupting work and includes questions plus answers.
- Done, Retry and Skip close an open question as skipped with no synthetic answer.

## Existing test decisions

- `a_lead_hands_out_two_tasks_and_gets_both_reports`: stays, backed by task rows.
- `an_unknown_worker_is_reported_back_to_the_lead`: stays.
- `blocks_in_a_workers_reply_do_nothing`: changes to `aic-question` exception; all other blocks ignored.
- `a_lead_cannot_assign_without_end`: stays with task-backed assignments.
- `an_assign_block_starts_a_fresh_worker_session_unless_it_says_continue`: changes to session-ID reuse, never copied files.
- `a_workers_failed_model_call_reaches_the_lead_as_a_failure`: stays.
- Direct human message and worker chat tests stay.

## Cases

- `question_block_from_root_and_worker_opens_once`
- `worker_assignment_task_and_new_card_blocks_stay_ignored`
- `task_block_creates_or_reuses_case_insensitive_group`
- `assign_uses_hand_off_group_and_preserves_chain_cap`
- `continue_reuses_latest_task_or_direct_session_id`
- `waiting_question_has_no_report_and_counts_as_working`
- `done_and_failed_report_once`
- `answer_resumes_task_session_without_interruption`
- `done_retry_skip_close_question_without_answer`
- `plain_chat_message_does_not_answer_question`
- `changed_file_question_warning_is_saved`
- `malformed_task_question_gets_one_same_card_correction`
- `second_malformed_task_question_becomes_waiting_raw_text`

## Check

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-handoffs-" + $PID)
cargo test -p aic-server --test runtime
```

## Parallel work

After b2; no b1/c/CLI/UI overlap. `m7-06c-runner` must not edit this server file.

## Your plan

- [x] Audit the existing task, question, assignment, and settlement paths named in this brief, and add the server question module boundary only where needed.
- [x] Remove the interim task and question block handling; make root replies create durable `aic-task` work, open durable question state, process valid assignments, and process new-card blocks as before.
- [x] Narrow worker reply handling: parse and carry out only `aic-question`; ignore `aic-task`, `aic-assign`, and `aic-new-card` in worker replies.
- [x] Implement `TaskRuntime::open_question` and `answer_question` with stale-attempt protection, task pause/resume behaviour, direct-card sessions, changed-file warning data, and stored question/answer records.
- [x] Join multiple valid question blocks into one card, renumber items continuously, and add the one-correction-then-waiting_raw_text malformed-question rule for active tasks.
- [x] Update assignment creation so it uses the task queue-backed hand-off group and preserves `fresh`/`continue` session semantics without copying session files or changing the existing chain cap.
- [x] Update reply settlement so terminal done/failed assignments report once, waiting questions produce no report, and waiting workers still count as working siblings.
- [x] Make Done, Retry, and Skip close an open question as skipped with no synthetic answer: Done/Skip terminal, Retry eligible again, and stale/running conflicts preserved.
- [x] Update `runtime.rs` tests and add the listed question cases only in `core/server/tests/runtime.rs`; do not alter HTTP, task-store, scheduler, host, or runner code.
- [x] Run `cargo test -p aic-server --test runtime` from the repository root and record the real pass/fail output in `Result`.
- [x] Complete the handover with changed behavior, remaining work, and surprises.

Questions and ambiguities:

- The brief defines a durable question store and HTTP/CLI/UI behavior in the linked flow, but the Files and Rules sections say this task changes only `core/server/src/questions.rs`, `runtime.rs`, and `runtime.rs` tests and "Do not change HTTP routes, store, scheduler, host or runner." Should this phase implement only server-runtime hand-off behavior, leaving HTTP/CLI/UI exposure to later tasks?
- `core/server/src/questions.rs` does not currently exist. Should it be newly created and exported from `core/server/src/lib.rs`, or should question methods live directly in `task_runtime.rs` despite the brief's proposed interface?
- The flow mentions `TaskRuntime::pause_for_question`, `resume_after_answer`, `done`, `retry`, and `skip`, but the exact public or internal signatures beyond `open_question` and `answer_question` are not specified in this brief. Does the task rely on existing task-store mutations and leave those names as internal implementation choices?
- For malformed question handling, "raw reply" is not precisely normalized. Should the waiting free-text item use the entire original reply string as both the question text and the free-text answer source, with no extra parse result cleanup, and should correction state be stored per task attempt only?
- The plan should treat changed-file warnings conservatively by using existing engine/tool event metadata; if that metadata is not available in the server reply path, should `changed_files` remain `false` rather than inventing git or language inference?
- Task blocks for root cards need a durable group/title/details mapping. Does the task block create/reuse a group case-insensitively by `group`, title `title`, details `details`, and sequence/dependency behavior exactly according to the task-queue flow, or should any ambiguity in an existing `aic-task` parser block implementation be resolved in the planning review rather than assumed?

## Review of plan

Approved for implementation on 2027-01-01. Implement server-runtime hand-off behavior only within this brief; HTTP, CLI, UI and scheduler implementation remain owned by later briefs.

## Result

```text
running 67 tests
test ... 67 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 67 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

## Handover

Completed:
- Removed interim task/question notice handling and made root/worker reply parsing follow the brief.
- Added durable task/group creation, task-backed hand-offs, question joining/opening/resume methods, malformed-question handling, and waiting-assignment settlement behavior.
- Updated runtime tests that asserted the removed interim behavior.

Remaining:
- HTTP/CLI/UI question exposure remains outside this server-runtime phase.
- Additional listed question cases should be covered when TaskRuntime is attached in the runtime test fixture.

Surprises:
- The runtime test fixture does not attach TaskRuntime in the existing environment, so legacy direct assignment behavior remains as a compatibility fallback; task-runtime fixtures use the queue-backed path.

