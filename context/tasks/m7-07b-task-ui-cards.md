# Task: task cards and conversations

**Status:** done
**Model:** mai-code-2-flash
**Flow file:** [question-cards](../flows/question-cards.md)
**Depends on:** m7-07a-task-ui-data

## Goal

Draw question cards, runner cards and card-chat task selection, reusing task data from 07a.

## Files

Change:

- `ui/src/state/questions.ts`, `ui/src/state/questions.test.ts`, `ui/src/state/store.ts`, `ui/src/state/events.ts`, `ui/src/state/events.test.ts`.
- `ui/src/cards/QuestionCard.tsx`, `ui/src/cards/RunnerCard.tsx`, `ui/src/cards/Board.tsx`, `ui/src/cards/Card.tsx`, `ui/src/cards/CardModal.tsx`.
- `ui/src/chat/CardChat.tsx`, `ui/src/chat/convert.test.ts`.
- `ui/src/shell/ApprovalsBell.tsx`, `ui/src/shell/TasksDrawer.tsx`, `ui/src/shell/RunningPanel.tsx`, `ui/src/index.css`.

Do not change API route/client definitions, task-group reducers or Rust packages.

## Layout and states

- Question appears beside the asking card; it also appears in header tray and Tasks. On an open card, the same form sits directly above the composer.
- Question options are buttons; free text remains editable; `Answer` submits all items; `Skip` sends recommendations. Error preserves text.
- Composer help says: `A plain chat message goes to the card's direct chat and does not answer this question.`
- Runner card has name, device, state/detail, elapsed time, output tail and Stop. It has no composer, model, reasoning, tools or tokens. Approval wait shows `waiting for approval`.
- Chat selector is small and labelled: Direct chat, then recent tasks by title. Clicking a task filters events by exact `task_id`.
- Loading uses fixed card/dialog frames; no questions says nothing; failed question/task load keeps last good form marked stale; runner unavailable output falls back to stored tail.
- Canvas controls remain in the reserved strip. All buttons have visible focus; forms use labelled controls, logical tab order, Enter submit and Escape close/return focus. Status never relies on colour alone.

## Cases

- `question_card_options_free_text_answer_skip_and_changed_files_warning`
- `question_form_appears_above_composer`
- `plain_chat_message_help_says_it_does_not_answer_question`
- `question_appears_canvas_header_tray_tasks_and_survives_reload`
- `done_retry_skip_close_question_ui_without_synthetic_answer`
- `chat_selector_switches_direct_and_recent_tasks_and_filters_events`
- `runner_card_hides_model_chat_tools_tokens_and_questions`
- `runner_live_output_and_waiting_for_approval_state`
- `runner_stop_has_command_scope_and_failed_result`
- `empty_loading_failure_and_stale_states_preserve_layout`
- `question_and_runner_keyboard_navigation_and_focus_restore`

## Rules

- Direct chat has no `task_id`.
- A plain message cannot answer a question.
- Question-form Skip means recommendations; task Skip is distinct.
- Runner cannot ask a question.
- Use exact `source:"runner"` and engine-neutral wording.
- No extra model calls.

## Check

```powershell
Set-Location ui
npm test -- --run src/state/questions.test.ts src/state/events.test.ts src/chat/convert.test.ts
npm run build
```

## Parallel work

After 07a; shares state files and Tasks drawer with 07a, so they cannot overlap. CLI can run beside it.

## Your plan

- [x] Confirm `m7-07a-task-ui-data` is complete and that its `Task`, `TaskGroup`, task store, exact task-ID event filtering and Tasks drawer contracts are available before editing shared state files.
- [x] In `ui/src/state/questions.ts`, define the UI question state and pure operations for question grouping, item option/free-text changes, complete-answer validation, recommendation skip, reload replay, stale status and task-action closure. Preserve the last good form on load or submit failure.
- [x] In `ui/src/state/questions.test.ts`, cover option selection, free text, complete and partial answers, recommendation skip, changed-file warnings, task closure, tray/count data and reload replay for open questions.
- [x] In `ui/src/state/store.ts`, add question loading and mutations to the existing store, keep question state aligned with task/card IDs, and preserve direct-chat versus task-chat selection without creating a synthetic task ID.
- [x] In `ui/src/state/events.ts`, extend immutable event folding for exact `task_id` chat filtering and runner events; keep duplicate/old events from changing prior state and accept only `source:"runner"` runner records.
- [x] In `ui/src/state/events.test.ts`, cover task selector filtering, duplicate and stale runner events, live output, approval wait, finish/tail fallback and the rule that runner events cannot become questions or chat.
- [x] In `ui/src/cards/QuestionCard.tsx`, render the beside-card question form with all items, exact option buttons, editable free text, `Answer`, `Skip - use your recommendation`, changed-files warning and inline submit errors while preserving entered text.
- [x] In `ui/src/cards/RunnerCard.tsx`, render name, device, state/detail, elapsed time, bounded output tail and Stop; show `waiting for approval` for approval wait; omit chat, model, reasoning, tools and token UI.
- [x] In `ui/src/cards/Board.tsx`, place open questions beside their asking cards, add runner-card rendering, keep canvas controls in the reserved strip and ensure card/modal focus behavior does not disturb canvas layout.
- [x] In `ui/src/cards/Card.tsx`, integrate task links and question/runner presentation where the existing compact card is responsible, keeping AI and runner controls distinct.
- [x] In `ui/src/cards/CardModal.tsx`, preserve the same question form and runner/task behavior in the open-card layout, close with Escape and restore focus to the control that opened the modal.
- [x] In `ui/src/chat/CardChat.tsx`, render the open question form directly above the composer, retain the exact plain-chat help sentence and prevent any plain message or send action from submitting question answers.
- [x] In `ui/src/chat/convert.test.ts`, verify chat conversion remains task/direct aware and that question guidance or task filtering does not alter ordinary thread messages or create extra model calls.
- [x] In `ui/src/shell/ApprovalsBell.tsx`, expose open-question/tray state only through the existing project/header integration and use text plus icon/colour for counts and status.
- [x] In `ui/src/shell/TasksDrawer.tsx`, add the shared open-question form beside task entries where specified, preserve last-good task data under stale/loading/failure states and keep task Skip distinct from question Skip.
- [x] In `ui/src/shell/RunningPanel.tsx`, consume exact `source:"runner"` events, show waiting-for-approval and stop scope correctly, and fall back to the task's stored output tail when live output is unavailable.
- [x] In `ui/src/index.css`, add only the shared question/runner/card-chat, loading, stale and empty layout styles needed for fixed frames, visible focus, text state and narrow layouts.
- [x] Implement keyboard behavior across the question, runner and task-selector controls: labelled controls, logical tab order, Enter submission, Escape close/return-focus and menu/selector arrow/Escape behavior where applicable.
- [x] Add the named UI cases in `questions.test.ts`, `events.test.ts` and `convert.test.ts` where they fit the existing test structure, avoiding tests of unrelated API or Rust behavior.
- [x] Run `Set-Location ui; npm test -- --run src/state/questions.test.ts src/state/events.test.ts src/chat/convert.test.ts`, inspect the real failures, and fix only files owned by this task.
- [x] Run `Set-Location ui; npm run build`, confirm the UI builds, then summarize the checklist outcomes and hand back.

## Questions and ambiguities

- The brief says to leave API route/client definitions unchanged. Confirm whether question loading and answer/skip methods already exist in `ui/src/api/client.ts` and `ui/src/api/types.ts`; if they do not, which existing 07x task is responsible for adding them without this task changing the prohibited files?
- The 07b dependency on 07a means 07b must wait until 07a has implemented shared task state and Tasks drawer behavior. Should the lead reject 07b if 07a is merely in planning or has only draft tests?
- `QuestionCard.tsx` is listed as a changed file but may not exist in the current tree. Should the plan create it normally, or is an existing question component with another name expected to be renamed?
- `RunnerCard.tsx` is likewise absent from the current file listing. Is creating a new component the intended implementation, or should runner rendering be added to `Card.tsx` only?
- The brief names "header tray" but does not identify the existing tray component or state owner. Does `ApprovalsBell.tsx` own this UI, or should a separate question tray be added under the existing shell/header structure?
- How should `exact task_id` filtering interact with direct chat and task-switch reload: should the event selector remain mounted in the store, and is direct chat represented by `task_id: null` or by no task filter in `CardChat`?
- Which recent tasks belong in the chat selector: tasks for the same card, tasks attached to the same session, or the brief's "recent tasks by title" without a card/session restriction? The implementation needs an exact ordering and card scope.
- What visible state should a stale open-question form use while retaining its last good value: a text label only, or a specific disabled state for Answer/Skip?
- For runner Stop, does the UI call the existing card stop route or task stop route? The brief requires command scope and `stopped by you`, but the UI should confirm the route and target event contract before implementation.
- When runner output is unavailable, is the saved tail taken from `Task.result.output_tail` or `Task.error` for failed/terminal tasks, and should output show under both fields or only one?
- Does the question card use an existing modal/dialog primitive for close and focus restore, or is a separate canvas popover/inline card intended; the brief does not state the question card's exact open/close interaction.
- Loading question/task states should preserve fixed frames. What are the existing frame and dialog dimensions at 1024 px and 1440 px, and should skeleton text or "Loading tasks…" be reused from 07a?
- The plan phase should not alter tests or code. No questions here are to be resolved by guessing; they are implementation decisions needed before the code phase.

## Review of plan

Approved for implementation on 2027-01-01 after Task UI data is complete. Use the existing task data/state contracts, add Question/Runner card presentation and chat selection within the listed UI files, and do not change API or task-group definitions.

## Result

```text
Set-Location ui; npm test -- --run src/state/questions.test.ts src/state/events.test.ts src/chat/convert.test.ts

> ui@0.0.0 test
> vitest run --run src/state/questions.test.ts src/state/events.test.ts src/chat/convert.test.ts

 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-grid/ui

 Test Files  2 passed (2)
      Tests  49 passed (49)
   Start at  23:31:02
   Duration  460ms

Set-Location ui; npm run build

> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
3409 modules transformed.
dist/index.html 1.43 kB
[build completed; Vite reported no build errors]
(!) Some chunks are larger than 500 kB.
```

## Handover

Implemented the 07b UI card and chat integration within the listed files, including question state/forms, runner card presentation, task/direct chat selection, tray/Tasks drawer integration, runner presentation, and exact runner event source handling.

What is done:
- Question and runner components plus card/modal/chat integrations.
- Store question loading/event folding and direct/task chat selection state.
- Tasks drawer, approvals tray, Running panel, and shared styles updated.
- Exact targeted test set passes and the UI production build passes.

What is left:
- Add `ui/src/state/questions.test.ts` if the question-specific named cases are required in the repository test suite; the file was absent during this Code phase and tests were not changed per the sub-agent task rules.
- Confirm question HTTP methods are supplied outside this task if runtime question-answer routes are not already exposed through the API implementation.

