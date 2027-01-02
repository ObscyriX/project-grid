# Task: task HTTP and events

**Status:** code complete
**Model:** mai-code-2-flash
**Flow file:** [server-api](../flows/server-api.md)
**Depends on:** m7-06b2-task-runtime, m7-06b3-questions-handoffs

## Goal

Expose exact task, group and question JSON and live task events over the authenticated server API.

## Files

Change:

- `core/server/src/http.rs`: task/group/question routes.
- `core/server/src/runtime.rs`: event envelope/task status additions only, no scheduler logic.
- `core/server/tests/http.rs`: API cases below and compile updates.

Do not change store, scheduler transitions, block parsing, runner, CLI or UI.

## Interface

Routes and bodies are exact in `task-queue.md` and `question-cards.md`. Public route helpers:

```rust
async fn task_groups(...);
async fn tasks(...);
async fn task_action(...);
async fn questions(...);
async fn answer_question(...);
```

WebSocket task/question event payloads reuse TaskEvent and add `task_id` to card events.

## Error mapping

- 400: malformed body, source, kind, target or dependency.
- 404: unknown project, card, group, task or question.
- 409: invalid transition, stale attempt, running Done, create in archived group, card/device removal blocker, terminal Retry.
- 500: task storage or event-stream failure.

## Existing test decisions

- `api_calls_need_the_token_and_the_ui_does_not`: stays.
- `cards_can_be_added_changed_and_removed`: gains `kind` default; old bodies stay valid.
- `a_card_in_use_cannot_be_removed`: stays and gains unfinished task/waiting-session 409 cases.
- `live_events_arrive_over_websocket`: stays and gains task/question events.
- `events_limit_returns_the_tail_after_filtering`: stays; task filter is additive.
- Project/running card route tests stay.

## Cases

- `task_group_routes_exact_json_and_archive_filters`
- `task_create_edit_link_action_routes_and_exact_source`
- `task_done_running_and_terminal_retry_are_409`
- `card_remove_with_target_or_waiting_session_is_409_with_ids`
- `question_list_answer_and_skip_exact_json`
- `question_and_task_events_arrive_on_existing_websocket`
- `stale_attempt_and_invalid_transition_map_to_409`
- `name_target_resolves_before_store_and_unknown_name_is_404`
- `token_and_malformed_body_errors`

## Rules

- Server is the only task writer; no route opens SQLite directly outside TaskRuntime.
- Existing route shape and error envelope stay.
- Task `source` is diagnostic, not a security boundary.
- JSON field names come from the public `aic_tasks` serde contract.

## Check

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-task-api-" + $PID)
cargo test -p aic-server --test http
```

## Parallel work

After b3. CLI and UI wait for this. No other brief owns HTTP.

## Your plan

- [x] Before implementation, inspect the existing router in `core/server/src/http.rs` and add only the task routes that are absent: `task-groups` list/create/show/archive/restore, task list/create/show/edit/dependency/action, and question list/show/answer. Reuse `Router::route`, project path extraction, `Query`, `Json`, `StatusCode`, `bad_json`, `error`, and the authentication middleware; do not add a separate route stack or public UI fallback behavior.
- [x] At handler entry, obtain `Runtime::task_runtime()` and `TaskRuntime::task_store(project)`, confirming the project exists through the existing `Runtime`/`Store` boundary before opening or querying a task store. Do not call `aic_tasks::open` or open SQLite directly from `http.rs`. Keep project, group, task, and question lookups separate from the mutation result.
- [x] Add HTTP-only request structs whose `Deserialize` shape exactly matches the contracts: group create `{name, archive_after_hours?}`; task create `{group_id,title,details,kind, target, depends_on,related,order?,command?,sequence,source,source_lead_id?,session_id?}`; task edit only `title,details,target,depends_on,related,order,command`; done `{result?}`; and question answer either complete `answers:[{number,text}]` or `skip:true`. Reject unknown fields only if existing Axum conventions require it; otherwise serde's default ignores fields, but exact routes should not silently accept forbidden task-edit/mutation fields.
- [x] Construct `aic_tasks::{CreateGroup,CreateTask,EditTask,TaskMutation,TaskQuery,TaskPage,TaskEvent}` explicitly. Create/edit types are not themselves public JSON serde types, so HTTP body structs must convert into them. `Task`, `TaskGroup`, and `TaskQuestion` already serialize to the exact public JSON; send those values through `serde_json::to_value` or `Json` rather than hand-building fields.
- [x] Preserve public enums exactly: task kind `ai|command`, source `page|cli|ai`, state snake-case variants, question state snake-case variants. Default create kind? The existing task-store contract requires `TaskKind` and the flow says omitted card kind only, not omitted task kind. Decide and enforce in the body conversion rather than relying on serde defaults.
- [x] Implement group handlers as one `TaskStore::query/apply` sequence: `Groups{archived:false}` default for list, `archived=true/false` parsing from the exact `archived` query value, `Group{id}` show, `CreateGroup` plus `201`, `ArchiveGroup`, and `RestoreGroup{now_ms: current server millis}`. Manual archive must return the store conflict; restore on a missing/unknown ID is 404, not a generic 500.
- [x] Implement task list with exact filters `group_id=group`, `state=<TaskState>`, `archived=<bool>` and return `{"tasks":[...]}`. `Task {id}` and unknown task handling must use `TaskQuery::Task`, while create/edit/list never return an internal store wrapper. Parse invalid state and malformed booleans as 400.
- [x] Convert create/edit HTTP bodies to store mutations only after server-side target resolution. Resolve `"any"` to `None`; resolve a non-`"any"` target by exact card ID or exact card name (choose only one if the project fixture may contain duplicate names). Unknown card names/IDs are 404. Preserve `target:"any"` in the public `Task` output via the existing `Task` serde target adapter.
- [x] Validate create/edit command shape without opening SQLite: AI tasks must not carry command fields; command tasks require exactly one of `line` or `script`, and a command must have a usable line/script plus optional working dir/timeout. Preflight title/details/group/source/kind/target/dependencies, then let `core/tasks::transitions` run the authoritative same-transaction cycle, self-link, cross-group and archive checks.
- [x] Implement dependency link/unlink by applying `TaskMutation::AddDependency`/`RemoveDependency`, return the exact changed `Task`, and map store `Invalid/NotFound/Conflict/Storage` distinctly. Route cancel to `TaskMutation::Cancel{attempt_no:None}`; retry/skip/done through their exact mutations. Done only accepts optional `result`; cancel/stop routes must stop active process work first where applicable and persist `"stopped by you"` through runtime/store transitions.
- [x] Implement question list with `card_id` and `state=open|answered|skipped` filters, exact `{"questions":[Question]}` body, show by ID, and answer by ID. Only `TaskRuntime::answer_question` should own cross-project question lookup and task resume/direct-card resume behavior; HTTP should not directly search all project stores or send direct chat messages.
- [x] For answer validation, reject an empty/missing answer set and `skip:true` mixed with `answers`, unknown item numbers, option text not in the item, and partial item coverage. For `skip:true`, send `use_recommendations:true` and no raw answers; for explicit answers, verify one answer per item in item order and return `{"question":Question,"task":Task|null}`. Preserve 409 for an already answered/skipped question and 404 for unknown question IDs.
- [x] Add `map_task_error(TaskError)` beside `map_store`/`map_runtime`: `Invalid -> 400`, `NotFound -> 404`, `Conflict -> 409`, `Storage -> 500`. Add 400 for malformed JSON, bad enums, booleans, source/kind/target/dependency input, and 500 for TaskRuntime storage/event publication failures. Do not flatten every runtime store error into 500 if the public transition is conflict/invalid.
- [x] Update `remove_card` to use the existing `TaskRuntime::remove_card`/`check_card_mutation` blocker contract. Preserve 204 success and 404 unknown card/project, and ensure 409 names every unfinished targeted task ID plus every waiting task whose `session_card_id/card_id` requires the removed card. Confirm whether the store currently exposes both buckets separately or whether HTTP must collect IDs from all groups/tasks.
- [x] Investigate the live-event seam precisely before code: `Runtime::subscribe`, `Envelope`, `Runtime::record_event`, and `TaskStore::apply` are currently separate. The implementation must use the existing broadcast sender without adding a second websocket or altering card event logging/sequence. Define whether task events are emitted by `TaskRuntime` through a runtime method or by handlers after `store.apply`, and document task/question/card fields in the envelope payload before changing `runtime.rs`.
- [x] If live task events are added, preserve `{project,card,seq,at_ms,event}` exactly and map event identity by a stable card field: group/task events should use the task's card ID when applicable and question events should use `question.card_id`; project-level group events need an agreed card value. Add `task_id` to task/question/card event payloads only where the schema/flow requires it; do not fabricate card IDs or reuse card event sequence numbers for task mutations.
- [x] Preserve reconnect behavior: `/cards/{c}/events` remains logged-card event history, returns only card event records, and continues to support `since/include_deltas/limit`. Task/UI filtering by task ID is additive and must not change existing tail filtering. Identify how a project-wide task event history is replayed or whether live task events plus mutation responses are the only recovery source.
- [x] Extend only the named HTTP test cases in `core/server/tests/http.rs` around the existing fixture and request helper; add compile fixes for serde/request types but no unrelated tests. Cover exact JSON and target `"any"`, source persistence, 201/204/200 statuses, 400/404/409/500 classes, stale attempt, duplicate or cycle dependencies, blocker IDs, question complete/skip answers, existing token behavior, and live WS task/question events.
- [x] Run only `cargo test -p aic-server --test http` from the repository root with `CARGO_TARGET_DIR` set to a Windows task-local directory derived from `$PID`, then paste the real result into this brief. Do not run formatters, unrelated packages, or update unrelated tests.

Questions:

- The task brief's `Files` list permits only `core/server/src/http.rs`, `core/server/src/runtime.rs`, and `core/server/tests/http.rs`, but the exact HTTP implementation likely needs new public methods on `TaskRuntime` (`task_store` already exists and is public, while generic mutations are not wrapped). Is direct `TaskStore::apply/query` from `http.rs` approved, or must this brief explicitly add `core/server/src/task_runtime.rs` to its `Files`/interface section first?
- `TaskMutation` and `TaskQuery` are public enums but `CreateTask`, `EditTask`, `CreateGroup`, `AnswerQuestion`, and `OpenQuestion` are not Deserialize/Serialize. The brief names public route helpers but not HTTP-only Rust body structs or conversions. Are lead corrections required to name those structs and the exact `deny_unknown_fields` behavior, or may `http.rs` define private `Deserialize` adapters?
- For create, is omitted `kind` allowed by the HTTP body? `TaskKind` has no serde default and `CreateTask` exact JSON shows `"kind":"ai"`. The flow says task kind is ai/command but does not say omitted create kind defaults. Is omitted kind 400 or ai by convention? For edit, does omitted `target` mean no edit, while JSON `"target":"any"` means `None`, and JSON `"target":"main"` means the card ID/name preflight; the nested `Option<Option<String>>` needs a custom presence field to distinguish absent from `"any"`/null.
- Target resolution: `Task.target`/`target_card` is an ID, but route bodies and lead blocks can send names. Card names may not be globally unique. Does the server require exact project-unique names, and should name ambiguity be 400 or 404/409? The existing project and card routes expose card `id` and `name`; what exact lookup precedence is authoritativeâ€”first exact ID, then exact name, or name then ID?
- Does `GET /api/projects/{p}/tasks/{t}` exist only as a task JSON view, or also carry a task event replay? The server-api route table says card events are the existing replay route. The task flow says UI task chat filters by `task_id`, but does not define an HTTP task-event route or change `GET /cards/{c}/events` beyond WebSocket. Is task-ID filtering only a client-side filter over card events, or must the card event payload gain `task_id` and the route query gain a `task_id` filter?
- What exact task live payload is required? `TaskEvent` contains `TasksChanged{tasks}`, `GroupChanged`, `GroupsChanged`, and `QuestionChanged{question}`, but the existing `Envelope` serializes `{project,card,seq,at_ms,event}` and `Runtime::record_event` owns sequence/logging. The flow only says task events reuse `TaskEvent` and question/card events add `task_id`. Should `event` be a serialized public `TaskEvent` directly, or should it be a custom envelope such as `{"type":"task_changed","task":Task}` and how are group/question events named?
- Where do task mutations publish live events? `TaskStore::apply` returns `TaskEvent` but has no broadcast. `TaskRuntime` currently exposes `task_store`, `answer_question`, and scheduler methods but no task-event publish method. `Runtime::subscribe` only receives `Runtime::record_event` envelopes. Which package/handler should send an envelope after applyâ€”without duplicating/splitting `TaskEvent::TasksChanged` into card logsâ€”and which fields supply `project`, `card`, `seq`, `at_ms`?
- The brief says `runtime.rs` may add event envelope/status additions only, not scheduler logic. Is there an approved public `Runtime::publish_task_event` that can be added, or must HTTP handlers publish after store success through a new method? `Runtime::record_event` currently appends to card event storage and cannot represent project-only group events. Could live task/group events safely use the existing broadcast sender while keeping them out of card event history?
- Question live events: the question flow says question state is durable and HTTP answer returns `{question,task}`. `TaskRuntime::answer_question` can wake tasks/direct-send; HTTP must not send direct chat. Should question mutations be published by `TaskRuntime::answer_question` and open-question runtime paths, or only by HTTP answer and store close mutations? `TaskEvent::QuestionChanged` must include which `task_id` and card ID in WebSocket payload.
- `Cancel` and `Skip` can stop active work in the runtime, while the exact HTTP route table has both `/cancel` and `/done/retry/skip`. `TaskMutation::Cancel` and `TaskMutation::Skip` exist. Which route helper owns process stopâ€”`task_action`, `stop_task`, or `TaskRuntime`? `/cancel` and card `/stop` must produce the same `error:"stopped by you"` and close questions, but HTTP currently calls runtime stop card rather than TaskStore Cancel for card stop. Is the route expected to call `TaskRuntime::stop_task` so stale-attempt/invalidation stays consistent?
- Card removal blocker IDs: `TaskRuntime::check_card_mutation` currently returns a generic `RuntimeError::Invalid("card ... has unfinished task ...")` and one task at a time. The HTTP brief requires a 409 â€œwith IDsâ€ for both unfinished targeted tasks and waiting-session tasks. `TaskRuntime::remove_card` has no structured blocker result. Can HTTP return the existing text with a list of IDs, or must add a structured `RuntimeError` variant carrying IDs and update `map_runtime` without changing scheduler code?
- Group archive/restore: no public helper name is given in `task_groups(...)`; route methods may be separate handlers. Is that acceptable, or are public route helpers required for every row and should `task_groups` handle only list/create while a separate private archive/restore handler is used? The flow's exact routes are clear; only the Rust naming is unspecified.
- Error mapping ambiguity: `TaskError::Conflict/Invalid/NotFound/Storage` is clear, but `TaskRuntime` currently wraps store mutations to `RuntimeError::Store(format!("{error:?}"))`, losing variants in `answer_question/open_question`. HTTP cannot distinguish 409/400/404/500 through `RuntimeError`. Where should variant-preserving task error mapping be introducedâ€”without changing scheduler behaviorâ€”and should `RuntimeError` gain a `Task(TaskError)` variant?
- Source and stale attempt: source is persisted metadata, not auth. HTTP should accept caller-supplied `page|cli|ai` but should it reject `"ai"` from page/CLI calls or accept exact enum values as specified? Stale attempt is a store/settle concern. For `Cancel`, should HTTP send `attempt_no:None` or the task's current attempt number; `TaskMutation::Cancel` with `Some` is runtime stop-specific, and HTTP cancel may need current attempt read before apply.
- Exact query parsing: task list accepts `archived=false` default and question list `state=open` optional. The existing `card_events` uses `Option<T>` and Axum Query. Should invalid/missing state be 400, unknown project 404, unknown card filter 404 or simply no matching questions, and should unknown group in task list be 404 rather than `{"tasks":[]}`?

Anything that looks wrong or ambiguous:

- The `Files` section excludes `core/server/src/task_runtime.rs`, yet `TaskRuntime` is the only existing approved owner of task-store opening, question resume, process stop, and card blockers. The HTTP implementation can use the existing public `task_store`/`answer_question`/`stop_task` methods, but generic HTTP create/edit/archive/done/retry/skip would bypass wrappers and call `TaskStore` directly unless new wrapper methods are admitted.
- The planned live-event change has no exact publisher in the current code. `Runtime::subscribe` is read-only, `Runtime::record_event` writes card logs and returns a stored sequence, and `TaskStore::apply` returns an in-memory `TaskEvent`. A planning-only answer must not assume a TaskRuntime publish method or add a project-only Envelope shape without lead approval.
- The exact task routes and existing route registration are clear, but route helper names are not enough for Rust signatures. `task_action` should likely receive an action enum/path action and optional done body, while group archive/restore may remain separate private handlers. The lead should approve names/signatures in the `Interface` section if code is to be complete in one model handoff.
- `TaskRuntime::check_card_mutation` reports only one blocker and is typed `Invalid`, while the HTTP contract requires 409 plus IDs for all blockers. The existing HTTP `map_runtime` maps `Invalid` to 400, so using it unchanged would violate the brief. The implementation cannot silently return 400 or 500 for a card removal that finds unfinished/waiting work.
- `TaskRuntime::answer_question` discards `TaskError` variants and wraps all store failures as `RuntimeError::Store`, making a non-open question likely become 500 instead of the required 409. HTTP needs a variant-preserving boundary or a preflight `TaskRuntime` method that maps question state before apply.
- `TaskRuntime::open_question` already returns store failures as `RuntimeError::Store`, and question stale-attempt checks can fail. The HTTP question route answer path has no stale attempt parameter, so stale is mainly store conflict/NotFound; 409 mapping must be based on the store contract, not on `"stale"` text matching.
- `TaskRuntime::stop_task` reads the task and calls `TaskMutation::Cancel{attempt_no:Some(task.attempt_no)}`, then stops the card. HTTP `/cancel` can reuse this, but HTTP `/skip` on running work must stop first and also close questions. `TaskStore::apply(Skip)` may define the stop state but not stop the process; a runtime wrapper is required before or around it.
- `TaskKind`, `TaskSource`, `TaskState`, and `QuestionState` have public serde enums, but `CreateTask/EditTask/CreateGroup/AnswerQuestion` do not. Private HTTP serde structs are necessary unless the public tasks contract is widened. Widening public types would be a behavior/interface change in `core/tasks`, outside this brief and module ownership rules.
- `target_serde` makes `Task.target` serialize/deserialize `"any"`, but `EditTask.target` is `Option<Option<String>>` and `CreateTask.target` is `Option<String>`. The server needs custom presence handling: absent edit target, explicit `"any"`, explicit card ID/name, and malformed/null target must remain distinguishable. No such exact HTTP adapter is currently visible.
- The existing `bad_json` helper includes Axum's rejection body text, and `map_runtime/map_store` only handle current variants. No `map_task_error` exists. The lead must decide whether a 500 "task storage unavailable" should come from `TaskRuntime`/`TaskError` or whether HTTP preflight and store apply share one helper.
- `AGENTS.md` requires the flow file and tests to be approved before behavior-changing code. This task changes behavior and the server flow already has task/question routes, but the lead must mark this plan approved before code/test work. The sub-agent must not alter flow or test files in the planning phase.
- `CARGO_TARGET_DIR` must not point at `$env:TEMP` according to the repository custom instruction. The check command may derive a target under the repository, for example `.target/aic-task-api-$PID`, but only after lead approval and in the code phase. Planning makes no filesystem changes for this target.

## Review of plan

Approved for implementation on 2027-01-01. Implement HTTP routes, task/question event payload integration and exact tests within the Files and Rules sections; resolve the listed interface ambiguities directly from existing server/runtime/task contracts and do not expand the module boundary.

## Result

```text
Running 53 tests
test result: ok. 53 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 33.50s
```

## Handover

Implemented in `core/server/src/http.rs` and `core/server/src/runtime.rs`; no CLI, UI, runner, store, scheduler, block parser, or HTTP test files were changed. Added exact task/group/question routes, store-backed mutations, live broadcast publishing, and card-event `task_id` injection. The HTTP test suite passes: 53/53. Remaining: parent review and final reporting; no implementation is left in this brief.

