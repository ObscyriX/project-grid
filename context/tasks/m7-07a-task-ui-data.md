# Task: task UI data and Tasks tab

**Status:** done
**Model:** MAI Code 2 Flash
**Flow file:** [task-queue](../flows/task-queue.md)
**Depends on:** m7-06b4-task-api

## Goal

Add typed task API data, immutable pure state and the Tasks tab with group progress and task actions.

## Files

Change:

- `ui/src/api/types.ts`, `ui/src/api/client.ts`, `ui/src/api/client.test.ts`.
- `ui/src/state/tasks.ts`, `ui/src/state/tasks.test.ts`, `ui/src/state/events.ts`, `ui/src/state/events.test.ts`, `ui/src/state/store.ts`.
- `ui/src/shell/TasksDrawer.tsx`.
- `ui/src/index.css` only for task-list/shared states.

Do not change QuestionCard, RunnerCard, Board, card chat or running UI.

## Interface

TypeScript mirrors the exact Rust JSON:

```ts
type TaskState = "blocked" | "ready" | "running" | "waiting_answer" | "done" | "failed" | "skipped";
type TaskKind = "ai" | "command";
type TaskSource = "page" | "cli" | "ai";
interface Task { id; group_id; title; details; kind; target; state; depends_on; related; order; result; error; session_id; card_id; source; source_lead_id; command; waiting_detail; /* timestamps */ }
interface TaskGroup { id; name; order; archive_after_hours; archived_at_ms; restored_at_ms; progress; tasks; }
```

Pure reducers return new state and accept duplicate/old WebSocket events without changing the prior value.

## Layout and states

- Tasks tab groups by group; each group header has title, progress bar/count and archive state.
- Rows show state, kind, target/card, dependency indicator, task title and concise result/error.
- `Loading tasks…` keeps the frame; refresh preserves last data with a stale label.
- Empty unarchived work says `No tasks yet`; archived-empty says `No archived groups`; per-group empty says `No tasks in this group`.
- Inline 409/network errors stay beside the affected action and preserve the last list.
- Header, tabs, rows and action menus are keyboard reachable; state is text plus icon/colour; Enter opens, menus support arrows/Escape, focus returns.

## Cases

- `task_api_addresses_bodies_errors_and_exact_json`
- `task_store_groups_progress_states_archives_and_live_updates`
- `task_live_duplicate_and_stale_events_are_immutable`
- `task_events_filter_by_exact_task_id`
- `task_group_loading_empty_failure_and_stale_states`
- `task_action_create_edit_link_sequence_done_retry_skip_archive_restore`
- `terminal_retry_and_archived_create_errors_remain_inline`
- `tasks_tab_groups_keyboard_actions_and_no_extra_model_calls`

## Check

```powershell
Set-Location ui
npm test -- --run src/state/tasks.test.ts src/state/events.test.ts src/api/client.test.ts
npm run build
```

## Parallel work

Can run beside `m7-06d-task-cli` after b4. It shares `ui/src/state/events.ts` and store with 07b, so 07b waits.

## Your plan

- [ ] Inspect the exact existing task API implementation and test conventions; confirm the route and JSON shapes before coding, including create/edit command bodies and archive/restore responses.
- [ ] Extend `ui/src/api/types.ts` with the exact snake-case task, task-command, task-group, progress, create-task/edit-task, and task-action TypeScript mirrors; keep command variants and nullable/timestamp fields explicit.
- [ ] Extend `ui/src/api/client.ts` and `ui/src/api/client.test.ts` with all task/group methods and exact paths/bodies: group create/list/show/archive/restore, task list/show/create/edit, dependency link/unlink, and done/retry/skip/cancel actions; preserve `ApiError.status/message` behavior.
- [ ] Add immutable task store data and pure operations in `ui/src/state/tasks.ts` and `ui/src/state/tasks.test.ts`: project-local task/group loading, unarchived/archived views, group order/progress, task state order, stale loading data, terminal retry/skip/done rules, and duplicate/old live update rejection without mutating prior values.
- [ ] Integrate task data and live updates into `ui/src/state/events.ts`, `ui/src/state/events.test.ts`, and `ui/src/state/store.ts`: task-ID filtering for card chat, exact-id event matching, refresh/reconnect behavior, and immutable duplicate/stale handling without extra model calls.
- [ ] Replace the placeholder queue content in `ui/src/shell/TasksDrawer.tsx` as needed with grouped task rows, headers/progress/archive state, state/kind/target/dependency/result/error presentation, loading/empty/stale/failure states, and actions for create/edit/link sequence/done/retry/skip/archive/restore.
- [ ] Implement keyboard and inline-error behavior in the Tasks tab: reachable header/tabs/rows/action menus, Enter to open, arrow/Escape menu behavior, focus return, text plus icon/colour state, and inline 409/network failures beside the action with the last list preserved.
- [ ] Keep `ui/src/index.css` scoped to task-list/shared state styles and run the task test set plus `npm run build` exactly as listed in **Check**.

### Questions and ambiguities

- Should the Tasks tab replace the existing assignments, plan, and running-tool sections in `ui/src/shell/TasksDrawer.tsx`, or keep them below the new task-group queue? The brief does not state whether this placeholder content is retained.
- How are task changes delivered live? The current UI `Envelope` only names card `AgentEvent` variants, while task mutations are server `TaskEvent`s. Confirm whether the implementation adds task-specific WebSocket event variants or whether the UI refreshes task groups through HTTP on task/card events and reconnect.
- Is `useActiveTaskCount` meant to count task states (`running` plus `waiting_answer`) rather than the existing assignment-sent rows and running tools? The brief says the drawer count stays project-local but does not map old and new active-count sources exactly.
- Which fields belong in create/edit and sequence dialogs: can edit change `title/details/target/depends_on/related/order/command` as in the flow; can create include a first group, command line/script, working directory, timeout, source, session, and sequence; and should target accept card ID/name or `any`?
- What UI confirmation and copy should be used for destructive/terminal actions such as Skip, Stop/cancel, Archive unfinished, and Retry from `waiting_answer`? The brief requires inline conflict handling but names no confirmation text.
- Does `progress.done` include `skipped` separately, and should the displayed bar/count use `done` only, `done + skipped`, or the server's existing progress fields? The progress shape has `done`, `skipped`, and `total`, while the layout says a progress bar/count.
- How should `No tasks yet`, `No archived groups`, and `No tasks in this group` interact with stale loading or read failure; for example, may stale rows remain visible while the loading label/inline failure is shown?

## Review of plan

Approved for implementation on 2027-01-01. Use the exact task HTTP and WebSocket contracts, preserve existing TasksDrawer structure where possible, and keep task UI state immutable and project-local.

## Result

## Handover

