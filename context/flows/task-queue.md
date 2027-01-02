# Flow: task-queue

**Purpose:** Keep one durable task queue per project, schedule its work to free cards, and show its progress in the API, command line and UI.
**Starts at:** Task creation by the UI, CLI, or a lead's `aic-task` or `aic-assign` block.
**Ends with:** A saved task in `done`, `failed`, or `skipped`, followed by dependent tasks becoming ready.
**Model:** mai-code-2

Task storage is shared by the [question cards](./question-cards.md) and [runner cards](./runner-cards.md) flows. The queue owns task state. The card runtime owns process state.

## Public storage boundary

`core/tasks` is the only package that names SQLite or `rusqlite`. It exposes an interface, not a connection, and creates `<project>/tasks.db` on first use.

`rusqlite` 0.44.0 is the checked crate version. It has a `bundled` feature, which compiles SQLite into the binary. Building this feature requires a working C compiler, but no machine needs to install or download SQLite.

| Table | Columns |
|---|---|
| `task_groups` | `id TEXT PRIMARY KEY`, `name TEXT NOT NULL`, `order_no INTEGER NOT NULL`, `archive_after_hours INTEGER NOT NULL`, `created_at_ms INTEGER NOT NULL`, `updated_at_ms INTEGER NOT NULL`, `archived_at_ms INTEGER NULL`, `restored_at_ms INTEGER NULL` |
| `tasks` | `id TEXT PRIMARY KEY`, `group_id TEXT NOT NULL`, `title TEXT NOT NULL`, `details TEXT NOT NULL`, `kind TEXT NOT NULL CHECK(kind IN ('ai','command'))`, `target_card TEXT NULL`, `state TEXT NOT NULL`, `order_no INTEGER NOT NULL`, `created_at_ms INTEGER NOT NULL`, `updated_at_ms INTEGER NOT NULL`, `started_at_ms INTEGER NULL`, `answered_at_ms INTEGER NULL`, `finished_at_ms INTEGER NULL`, `result TEXT NULL`, `error TEXT NULL`, `session_id TEXT NOT NULL`, `session_card_id TEXT NULL`, `attempt_no INTEGER NOT NULL`, `source TEXT NOT NULL CHECK(source IN ('page','cli','ai'))`, `source_lead_id TEXT NULL`, `command_line TEXT NULL`, `script TEXT NULL`, `working_dir TEXT NULL`, `timeout_seconds INTEGER NULL` |
| `task_dependencies` | `task_id TEXT NOT NULL`, `depends_on TEXT NOT NULL`, `PRIMARY KEY(task_id, depends_on)` |
| `task_related` | `task_id TEXT NOT NULL`, `related_task TEXT NOT NULL`, `PRIMARY KEY(task_id, related_task)` |

The task IDs in both edge tables belong to the same group as the task. `target_card` is null for `any`.
Dependency validation lives in `core/tasks` as a small graph check in the same SQLite write transaction. The crate does not call `core/coord`; this is the only way to prevent two concurrent requests from combining into a cycle.

## Public Rust interface

The complete public contract is:

```rust
pub fn open(project_dir: &Path) -> Result<Arc<dyn TaskStore>, TaskError>;

pub trait TaskStore: Send + Sync {
    fn schema_version(&self) -> u32;
    fn apply(&self, mutation: TaskMutation) -> Result<TaskEvent, TaskError>;
    fn query(&self, query: TaskQuery) -> Result<TaskPage, TaskError>;
    fn claim_ready(&self, claim: ClaimRequest) -> Result<Option<Task>, TaskError>;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState { Blocked, Ready, Running, WaitingAnswer, Done, Failed, Skipped }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind { Ai, Command }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskSource { Page, Cli, Ai }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionState { Open, Answered, Skipped }
#[derive(Debug, Clone, PartialEq)]
pub enum TaskError { Invalid(String), NotFound(String), Conflict(String), Storage(String) }

pub struct TaskProgress {
    pub done: usize,
    pub skipped: usize,
    pub total: usize,
}

pub struct TaskGroup {
    pub id: String,
    pub name: String,
    pub order: i64,
    pub archive_after_hours: u32,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub archived_at_ms: Option<u64>,
    pub restored_at_ms: Option<u64>,
    pub progress: TaskProgress,
    pub tasks: Vec<Task>,
}

pub struct TaskCommand {
    pub line: Option<String>,
    pub script: Option<String>,
    pub working_dir: Option<String>,
    pub timeout_seconds: Option<u64>,
}

pub struct Task {
    pub id: String,
    pub group_id: String,
    pub title: String,
    pub details: String,
    pub kind: TaskKind,
    pub target: Option<String>,
    pub state: TaskState,
    pub depends_on: Vec<String>,
    pub related: Vec<String>,
    pub order: i64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub started_at_ms: Option<u64>,
    pub answered_at_ms: Option<u64>,
    pub finished_at_ms: Option<u64>,
    pub result: Option<String>,
    pub error: Option<String>,
    pub session_id: String,
    pub card_id: Option<String>,
    pub attempt_no: u64,
    pub source: TaskSource,
    pub source_lead_id: Option<String>,
    pub command: Option<TaskCommand>,
    pub waiting_detail: Option<String>,
}

pub struct CreateGroup { pub name: String, pub archive_after_hours: Option<u32> }
pub struct CreateTask {
    pub group_id: String,
    pub title: String,
    pub details: String,
    pub kind: TaskKind,
    pub target: Option<String>,
    pub depends_on: Vec<String>,
    pub related: Vec<String>,
    pub order: Option<i64>,
    pub command: Option<TaskCommand>,
    pub sequence: bool,
    pub source: TaskSource,
    pub source_lead_id: Option<String>,
    pub session_id: Option<String>,
}
pub struct EditTask {
    pub id: String,
    pub title: Option<String>,
    pub details: Option<String>,
    pub target: Option<Option<String>>,
    pub depends_on: Option<Vec<String>>,
    pub related: Option<Vec<String>>,
    pub order: Option<i64>,
    pub command: Option<Option<TaskCommand>>,
}
pub struct AttemptResult {
    pub task_id: String,
    pub attempt_no: u64,
    pub result: Option<String>,
}
pub struct AttemptFailure {
    pub task_id: String,
    pub attempt_no: Option<u64>,
    pub error: String,
}
pub struct QuestionItem {
    pub number: u32,
    pub question: String,
    pub options: Vec<String>,
    pub recommended: String,
}
pub struct TaskQuestion {
    pub id: String,
    pub task_id: Option<String>,
    pub card_id: String,
    pub session_id: String,
    pub state: QuestionState,
    pub items: Vec<QuestionItem>,
    pub answers: Vec<QuestionAnswer>,
    pub changed_files: bool,
    pub asked_at_ms: u64,
    pub answered_at_ms: Option<u64>,
}
pub struct QuestionAnswer { pub number: u32, pub text: String }
pub struct OpenQuestion {
    pub task_id: Option<String>,
    pub card_id: String,
    pub session_id: String,
    pub attempt_no: Option<u64>,
    pub items: Vec<QuestionItem>,
    pub changed_files: bool,
}
pub struct AnswerQuestion {
    pub id: String,
    pub answers: Vec<QuestionAnswer>,
    pub use_recommendations: bool,
}
pub struct ClaimRequest { pub card_id: String, pub kind: TaskKind }

pub enum TaskMutation {
    CreateGroup(CreateGroup),
    CreateTask(CreateTask),
    EditTask(EditTask),
    AddDependency { task_id: String, depends_on: String },
    RemoveDependency { task_id: String, depends_on: String },
    Cancel { task_id: String, attempt_no: Option<u64> },
    Done { task_id: String, result: Option<String> },
    Retry { task_id: String },
    Skip { task_id: String },
    ArchiveGroup { group_id: String },
    RestoreGroup { group_id: String, now_ms: u64 },
    ArchiveDue { now_ms: u64 },
    WaitForApproval { task_id: String, attempt_no: u64 },
    ApprovalGranted { task_id: String, attempt_no: u64 },
    FinishAttempt(AttemptResult),
    FailAttempt(AttemptFailure),
    RecoverRunning { restarted_at_ms: u64 },
    OpenQuestion(OpenQuestion),
    AnswerQuestion(AnswerQuestion),
    CloseQuestion { id: String },
}

pub enum TaskQuery {
    Groups { archived: bool },
    Group { id: String },
    Tasks {
        group_id: Option<String>,
        state: Option<TaskState>,
        archived: bool,
    },
    Task { id: String },
    Questions { card_id: Option<String>, state: Option<QuestionState> },
    Question { id: String },
}

pub enum TaskPage {
    Groups(Vec<TaskGroup>),
    Group(TaskGroup),
    Tasks(Vec<Task>),
    Task(Task),
    Questions(Vec<TaskQuestion>),
    Question(TaskQuestion),
}

pub enum TaskEvent {
    GroupChanged { group: TaskGroup },
    GroupsChanged { groups: Vec<TaskGroup> },
    TasksChanged { tasks: Vec<Task> },
    QuestionChanged { question: TaskQuestion },
}
```

Every public struct and enum derives `Debug`, `Clone`, and `PartialEq`. `Task`, `TaskGroup`, `TaskQuestion`, and every public struct nested in their JSON derive `Serialize` and `Deserialize`; field names are the exact snake-case JSON names shown below. JSON enums also derive `Serialize` and `Deserialize` with `snake_case` variants. Traits and the `open` function are not derive-bearing types.

`CreateTask.session_id` is set only by `aic-assign session: continue`; the store reuses that exact ID. `None` creates a fresh ID. A target name is resolved to a card ID by the server before `CreateTask` reaches `core/tasks`.
`Task.target` remains `Option<String>`, while its serde adapter writes JSON `"any"` for `None` and reads `"any"` back to `None`.

## State and order

The seven states are `blocked`, `ready`, `running`, `waiting_answer`, `done`, `failed`, and `skipped`. `archived_at_ms` is not a state.

| Current | Action or event | Next | Rule |
|---|---|---|---|
| absent | create, with an unmet dependency | `blocked` | The row stays in the queue. |
| absent | create, with no unmet dependency | `ready` | The row may be claimed. |
| `blocked` | all dependencies become done or skipped | `ready` | Recalculate after every terminal change. |
| `ready` | scheduler's atomic claim | `running` | Claim a task and one compatible free card in one SQLite transaction. |
| `running` | AI run settles without a question | `done` | Save the last reply as `result`. |
| `running` | run exits non-zero, is rejected, or fails | `failed` | Save the error and output tail; dependents stay blocked. |
| `running` | AI emits a valid question block | `waiting_answer` | Keep the card and task session. Free the card for other tasks. |
| `running` | cancel, explicit card stop, or runner stop | `failed` | Stop the process first, invalidate the attempt, and save `error: "stopped by you"`. |
| `waiting_answer` | the human answers | `ready` | Set `answered_at_ms`; resume ahead of unanswered work. |
| `failed` | retry | `ready` or `blocked` | Clear result/error and use dependency state to choose. |
| `waiting_answer` | retry | `ready` or `blocked` | Close the open question as `skipped`, send no answer, then use dependency state. |
| `done` or `skipped` | retry | unchanged | Refuse with `Conflict`; add a new task to run the work again. |
| `blocked`, `ready`, `waiting_answer`, or `failed` | human marks done | `done` | Save `result` when supplied and close any open question as skipped without sending an answer. |
| `running` | human marks done | `running` | Refuse with 409 until the process settles or is stopped. |
| `blocked`, `ready`, `running`, `waiting_answer`, or `failed` | skip | `skipped` | Stop active work first; close an open question as skipped with no answer. Skipped counts as satisfied. |
| `ready` | add unmet dependency | `blocked` | Recalculate immediately. |
| `blocked` | remove last unmet dependency | `ready` | Recalculate immediately. |
| any eligible complete group | archive due at `now_ms` | archived timestamp | Archive every group whose tasks are all done or skipped and whose last terminal time is at least its archive delay. |
| `running` | `WaitForApproval` | `running` | Set `waiting_detail` to `waiting for approval`; the attempt number must match. |
| `running` with approval wait | `ApprovalGranted` | `running` | Clear `waiting_detail`; the attempt number must match. |
| any non-running task | edit | same or recalculated `blocked`/`ready` | `done` and `skipped` are final and reject edits. |
| `running` in the database at server start | crash recovery | `failed` | Set `error` to `server restarted during an active attempt; review side effects before retry`. |

Recovery never automatically reruns that attempt. This preserves work and avoids silently running a command or AI task twice after uncertain side effects. The human can inspect the result and explicitly retry it.

Ready AI work is ordered by answered tasks first, earliest `answered_at_ms` first, then `order_no`, then `created_at_ms`. A task without an answer follows all answered tasks.

## Steps

1. **Open and own the database** — `Cargo.toml`, `Cargo.lock`, `core/tasks/Cargo.toml`, `core/tasks/src/lib.rs`, `core/tasks/src/schema.rs` (`open`, `TaskStore`)
   - In: one project folder.
   - Does: `open` makes `tasks.db`, enables foreign keys and WAL, migrates schema, and returns `Arc<dyn TaskStore>`.
   - Out: the task-store interface. Only the server calls `open` and selects this implementation.
   - Fails: a locked or invalid database, missing migration, or I/O failure becomes `TaskError`; no JSON file or CLI fallback is tried.

2. **Apply task mutations** — `core/tasks/src/lib.rs`, `core/tasks/src/store.rs`, `core/tasks/src/transitions.rs` (`TaskStore::apply`, `TaskMutation`)
   - In: create, edit, link, unlink, retry, skip, answer, archive, restore, or terminal-event data.
   - Does: validates kinds and fields, writes one transaction, and returns a `TaskEvent`. Done, Retry and Skip atomically close an open question as skipped with no answer.
   - Does: rejects CreateTask in an archived group. Retry accepts only failed or waiting-answer tasks.
   - Out: the changed group, task, and affected dependency states.
   - Fails: unknown IDs, cross-group dependencies, invalid transitions, or duplicate links return `Invalid`, `NotFound`, or `Conflict`.

3. **Read task views** — `core/tasks/src/queries.rs` (`TaskStore::query`, `TaskQuery`, `TaskPage`)
   - In: a project-local query for groups, tasks, archived work, or one task.
   - Does: hides archived groups unless requested and expands group, dependency, related, result, error, card, and session fields.
   - Out: the stable JSON values shown below.
   - Fails: an unknown task or malformed cursor is an error, not an empty result.

4. **Make the file part of project storage** — `core/store/src/lib.rs` (`create_project`, `load_project`, `add_card`, `import_project`, `clone_project_template`, `ensure_task_gitignore`, `Card`)
   - In: a new, imported, or cloned project; a card with optional `kind`.
   - Does: new and existing projects add `tasks.db`, `tasks.db-wal`, and `tasks.db-shm` to `.gitignore`, preserving other lines. Import and clone omit all three files.
   - Does: `Card.kind` is `"ai"` or `"runner"` and defaults to `"ai"` when the field is absent. This change is data compatible with old `project.json`.
   - Out: cards and project files with task databases left private to one machine.
   - Fails: a task database already present in an import is ignored; it is never merged.

5. **Validate edges** — `core/tasks/src/dependencies.rs` (`TaskStore::apply`, `validate_dependencies`), `core/server/src/task_runtime.rs` (`validate_task_dependencies`)
   - In: the requested task IDs and dependency IDs in one group.
   - Does: the server may preflight fields, but `core/tasks` runs its own small cycle/ID/group check in the same write transaction. `related` is not an edge.
   - Out: a valid DAG, including across two concurrent requests, or a rolled-back write.
   - Fails: self-links, unknown IDs, cross-group edges and cycles return `Invalid` before the database can hold them.

6. **Claim work atomically** — `core/server/src/task_runtime.rs` (`TaskRuntime::claim`, `TaskRuntime::schedule`), `core/tasks/src/claims.rs` (`TaskStore::claim_ready`)
   - In: a free AI or runner card and the project's `max_running` count.
   - Does: in one transaction, changes the chosen `ready` row to `running`, records `session_card_id` and a new attempt number, and takes a per-card running claim. A unique partial index enforces at most one running task per card.
   - Does: `ClaimRequest.card_id` can claim a task targeted at that ID, an `any` task, or an answered task already bound to that same ID. Name matching never reaches `core/tasks`.
   - Does: an answered task can resume only on `session_card_id`, so its saved session is present. A new `any` task may use any compatible free card.
   - Out: one claimed task for one card, never the same task twice.
   - Fails: if the claim is lost, it leaves the task ready. A busy database waits through the configured timeout. A reached `max_running` is checked before a claim and normally leaves the task ready.

Question mutations and hydration are implemented in `core/tasks/src/questions.rs`. All seven private modules are implementation details; only `core/tasks/src/lib.rs` exports the interface.

7. **Relieve the running limit** — `core/server/src/runtime.rs` (`idle_agent_for_replacement`), `core/server/src/task_runtime.rs` (`schedule`)
   - In: `max_running` reached while a ready task needs a compatible card.
   - Does: `start_locked` counts active and starting agents, including idle agents. Find an active idle agent with no run or queued message, and stop the one idle longest. Keep its session files.
   - Does: then claim and start the task. Working or starting cards, and idle cards with queued or handled direct-chat messages, are never stopped for this.
   - Out: a started task without weakening the project limit.
   - Fails: when every counted agent is busy, starting or holding a message, no row changes and the task stays ready.

8. **Start and switch a task session** — `core/server/src/runtime.rs` (`start_locked`, `start_task`, `finish_task`)
   - In: a claimed AI task, its card, and the card's device.
   - Does: stops an idle card agent before switching tasks. Starts it with `AgentSpec.session_id = task.session_id` and the saved location for that session: a fresh task location, an earlier task location for `continue`, or the direct-card location when that ID belongs to direct chat.
   - Does: sends the task details and the saved questions and answers when resuming. The card's chat switches to the new task's events; it does not show another task as a continuation.
   - Does: direct card chat keeps using the existing card session. `TaskRuntime` records which task is active in card status.
   - Out: task events carry `task_id`; the process and card are idle after settlement or waiting for an answer.
   - Fails: a start failure changes the claimed task to `failed` with the reason. It never retries in a loop. A task whose previous session device disappeared is failed.

9. **Create tasks from a lead** — `core/coord/src/lib.rs` (`parse_blocks`), `core/server/src/runtime.rs` (`handle_reply`)
   - In: one finished AI reply containing `aic-task` blocks.
   - Does: creates one AI or command task per block. `sequence: true` links it to the previous `aic-task` in that reply.
   - Does: an `aic-task` group name matches an unarchived group without regard to case, or creates one.
   - Does: `aic-assign` uses the lead's unarchived `Hand-offs from <lead name>` group, or creates one when none exists or the last one is archived.
   - Does: `fresh` gets a new session ID. `continue` reuses the worker's latest task session ID, or its direct-card session when it has no task. No engine session files are copied or read.
   - Does: the chain cap remains. Done or failed reports go to the lead; waiting for an answer sends no report. A human message resets the chain.
   - Fails: malformed blocks, unknown cards, invalid edges, or the chain cap produce a problem to the lead. A worker card's task and assign blocks remain ignored.

10. **Settle and recover tasks** — `core/server/src/task_runtime.rs` (`on_run_settled`, `recover_after_restart`), `core/server/src/runtime.rs` (`handle_settled`)
   - In: an AI settlement, a runner exit, card stop, or server start.
   - Does: applies the transition table. Terminal tasks release the card claim and unblock satisfied dependents.
   - Does: a failed dependency remains blocking. A stop fails with `error: "stopped by you"`; a server restart with an old running row marks it failed and visible.
   - Does: only done or failed reports reach the lead. A waiting worker still counts in its lead's siblings-still-working count.
   - Out: a durable task event and a scheduler wake-up.
   - Fails: stale events from an old attempt cannot change a newer attempt.

11. **Archive by time** — `core/server/src/task_runtime.rs` (`archive_due_groups`), `core/server/src/main.rs` (`main`)
   - In: a timer tick and `task_groups.archive_after_hours`.
   - Does: archives a group only when every task is `done` or `skipped`, and only three hours after the later of its last terminal change and `restored_at_ms`.
   - Does: unfinished and empty groups never archive. Restore receives the caller's server-clock `now_ms`, clears `archived_at_ms`, and sets `restored_at_ms`; ArchiveDue uses its caller-supplied `now_ms`.
   - Out: the group remains queryable with `archived=true`.
   - Fails: manual archive of unfinished work is 409.

12. **Expose the queue over HTTP** — `core/server/Cargo.toml`, `core/server/src/lib.rs`, `core/server/src/http.rs`
   - In: authenticated task routes and the JSON bodies below.
   - Does: the server is the only writer. Every API mutation calls `TaskRuntime`; cards and the CLI never open `tasks.db`.
   - Out: 200 group/task JSON, 201 creation JSON, 202 accepted starts, and 204 for removals.
   - Fails: 400 for bad JSON or dependency input, 404 for an unknown ID, 409 for an invalid transition, cycle, running limit conflict, or unfinished archive.
   - Fails: removing a card with unfinished targeted tasks, or with the session a waiting task needs, is 409 with the blocking task IDs. Deleting that card cannot orphan queued or resumable work.

13. **Operate the queue from the CLI** — `core/cli/src/main.rs`, `skills/aic/SKILL.md`
   - In: the `aic task` commands below; every command accepts `--json`.
   - Does: sends HTTP requests only and prints one stable JSON value or the human text in the table.
   - Out: task data and the existing exit codes from the [CLI](./cli.md).
   - Does: the `aic` skill copies the same command grammar and JSON contract for calling agents.
   - Fails: database and transition errors are server errors; a usage error exits 2.

14. **Show groups and tasks** — `ui/src/api/types.ts`, `ui/src/api/client.ts`, `ui/src/state/events.ts`, `ui/src/state/tasks.ts`, `ui/src/shell/TasksDrawer.tsx`, `ui/src/chat/CardChat.tsx`, `ui/src/cards/CardModal.tsx`
   - In: group/task JSON and task WebSocket events.
   - Does: keeps the existing Tasks tab. It groups work, shows progress and all seven states, links blocked work to its dependencies, and hides archives unless selected.
   - Does: lets the human add, edit, link, retry, skip, archive and restore. A new sequence UI creates each next task with an edge to the previous one.
   - Does: clicking a task opens its card with events filtered by `task_id`. The small card-chat selector switches between direct chat and recent task conversations.
   - Out: one source of truth for task counts, canvas badges, and the drawer. The card stays chat-enabled while its task is blocked.
   - Fails: an unsuccessful mutation preserves the last list and shows the server error inline.

## HTTP shapes

Task routes are project-scoped:

| Method and route | Body or query | Result |
|---|---|---|
| `POST /api/projects/{p}/task-groups` | `{"name":"Login feature","archive_after_hours":3}` | `201 Group` (`archive_after_hours` is optional) |
| `GET /api/projects/{p}/task-groups?archived=false` | none | `{"groups":[Group]}` |
| `GET /api/projects/{p}/task-groups/{g}` | none | `Group` with `tasks` |
| `POST /api/projects/{p}/task-groups/{g}/archive` | none | `Group` |
| `POST /api/projects/{p}/task-groups/{g}/restore` | none | `Group` |
| `POST /api/projects/{p}/tasks` | `CreateTask` | `201 Task` |
| `GET /api/projects/{p}/tasks?group=g&state=ready&archived=false` | none | `{"tasks":[Task]}` |
| `GET /api/projects/{p}/tasks/{t}` | none | `Task` |
| `PATCH /api/projects/{p}/tasks/{t}` | `EditTask` | `Task` |
| `POST /api/projects/{p}/tasks/{t}/dependencies/{d}` | none | `Task` |
| `DELETE /api/projects/{p}/tasks/{t}/dependencies/{d}` | none | `Task` |
| `POST /api/projects/{p}/tasks/{t}/{cancel,retry,skip}` | none | `Task` |
| `POST /api/projects/{p}/tasks/{t}/done` | `{"result":"optional result"}` (`result` is optional) | `Task` |

`Group` is exactly:

```json
{"id":"g_01","name":"Login feature","order":1,"archive_after_hours":3,"created_at_ms":0,"updated_at_ms":0,"archived_at_ms":null,"restored_at_ms":null,"progress":{"done":0,"skipped":0,"total":0},"tasks":[]}
```

`CreateTask` is exactly:

```json
{"group_id":"g_01","title":"Design login","details":"Describe the UI and failure states.","kind":"ai","target":"any","depends_on":[],"related":[],"order":10,"command":null,"sequence":false,"source":"page","source_lead_id":null,"session_id":null}
```

The page sends `source:"page"`, the CLI sends `source:"cli"`, and server-created lead blocks set `source:"ai"`. These values are persisted and shown; callers use the same access token, so the value is not an authentication claim.

For command work, `command` is exactly one of:

```json
{"line":"npm test","working_dir":".","timeout_seconds":300}
```

or:

```json
{"script":"release-check","working_dir":".","timeout_seconds":300}
```

`EditTask` permits only `title`, `details`, `target`, `depends_on`, `related`, `order`, and `command`. `Task` is exactly:

```json
{"id":"t_01","group_id":"g_01","title":"Design login","details":"Describe the UI and failure states.","kind":"ai","target":"any","state":"ready","depends_on":[],"related":[],"order":10,"created_at_ms":0,"updated_at_ms":0,"started_at_ms":null,"answered_at_ms":null,"finished_at_ms":null,"result":null,"error":null,"session_id":"task-t_01","card_id":null,"command":null,"source":"page","source_lead_id":null,"waiting_detail":null}
```

## Lead block

One fenced block creates one task. Keys ignore case. The first column fence, CR LF, blank lines, and a final multiline `details` follow the existing block parser style.

```aic-task
group: Login feature
title: Design login
kind: ai
target: any
order: 10
depends-on: t_00
related: t_05
sequence: false
details: Describe the UI, the failure states, and the questions still open.
Keep this brief self-contained and tell the lead what to report.
```

`group` and `title` are required. `kind` is `ai` or `command`; omitted means `ai`. `target` is a card ID/name or `any`; omitted means `any`. `order` is optional and defaults after the last task. `depends-on` and `related` are comma-separated task IDs. `sequence: true` means depend on the preceding `aic-task` in this reply. `details` is the final multiline key. A command task uses the runner block fields described in [runner cards](./runner-cards.md).

The block is carried out by the server. Agents on another device are not given a command or asked to reach the API.

## CLI

| Command | Does and JSON result |
|---|---|
| `aic task group add <project> <name> [--archive-hours N]` | Creates a group; `Group` |
| `aic task group list <project> [--archived]` | Lists groups; `{"groups":[Group]}` |
| `aic task group show <project> <group>` | Shows one group and tasks; `Group` |
| `aic task group restore <project> <group>` | Restores one archived group; `Group` |
| `aic task add <project> <group> <title> --kind ai\|command [--target any\|card] [--details TEXT] [--depends ID...] [--related ID...] [--order N] [--command TEXT\|--script NAME] [--cwd DIR] [--timeout SECONDS]` | Creates one task; `Task` |
| `aic task add ... --sequence` | Creates a task depending on the last task in the requested group order; `Task` |
| `aic task list <project> [--group ID] [--state STATE] [--archived]` | Lists tasks; `{"tasks":[Task]}` |
| `aic task show <project> <task>` | Shows one task; `Task` |
| `aic task link <project> <task> <dependency>` | Adds an edge; `Task` |
| `aic task done <project> <task>` | Marks a task done; `Task` |
| `aic task retry <project> <task>` | Makes a failed task eligible again; `Task` |
| `aic task skip <project> <task>` | Skips unfinished work; `Task` |
| `aic task archive <project> <group>` | Archives a fully terminal group; `Group` |

Question answers use the commands in [question cards](./question-cards.md). Every command above prints exactly its documented value with `--json`.

## Tests

- `core/tasks/tests/tasks.rs`: schema creation, WAL, CRUD, JSON round trips, same-group DAGs, repeated real claim races across one and two stores, busy waits, per-card uniqueness, stop as failure, dependency state changes, archived-group create and terminal-retry conflicts, manual done, question closure, priority ordering, restore-aware archive time, and restart recovery.
- `core/store/tests/store.rs`: `Card.kind` defaults and round trips; new and existing `.gitignore`; import and clone leave `tasks.db`, `tasks.db-wal`, and `tasks.db-shm` out.
- `core/coord/tests/coord.rs`: the task block example parses and sequences link the previous task. Dependency graph validation belongs only to `core/tasks/tests/tasks.rs`.
- `core/server/tests/task_queue.rs`, `core/server/tests/http.rs`: API validation; idle-agent replacement under `max_running`; no working card is stopped; lost claims stay ready; start failures are failed; tasks never start twice; group reuse; session-ID continuation without copying; dependency blocking; report timing; chain cap; archive; card-removal refusal; crash recovery; and stale attempts.
- `core/cli/tests/tasks.rs`: every command and `--json` shape, plus usage and server errors.
- `ui/src/state/tasks.test.ts`, `ui/src/state/events.test.ts`: grouping, progress, state order, archive visibility, dependency links, event updates, task-ID filtering, and switching between direct and recent task chat.
- `ui/src/api/client.test.ts`: every task route, token header, JSON body and API error.
- `npm run build` in `ui/`: the task UI type-checks and builds.

## Decisions

- 2027-01-01 [active] Until m7-06b3 connects blocks to the queue, a root card reply containing any number of `aic-task` blocks gets one whole-reply problem: the task queue is not available in this version; use `aic-assign` for work a worker should do now. Without a human message in between, later task-block replies get only a notice, preventing a retry loop. A human message resets the one-message rule. Assign blocks in the same reply still run. m7-06b3 replaces this temporary refusal with durable task creation.
- 2027-01-01 [must] SQLite task knowledge belongs only to the new `core/tasks` package. The CLI, UI, agents and all other packages use the server.
- 2027-01-01 [must] A blocked task waits in the queue while its target card remains free and chat-capable. The runtime never makes one card wait for another.
- 2027-01-01 [must] Starting is an atomic database claim with a unique active claim per card. Reaching `max_running` leaves an unclaimed task `ready`.
- 2027-01-01 [active] A task found `running` after a server restart becomes `failed`. This avoids automatic duplicate side effects; the human must inspect and retry.
- 2027-01-01 [must] Stop never restarts work. A stopped running task is failed with `stopped by you`; only explicit Retry makes it eligible.
- 2027-01-01 [replaced] Reaching `max_running` leaves work in the queue until an agent slot becomes free.
- 2027-01-01 [active] `max_running` may retire the longest-idle active agent before a task start. Session files remain. Working, starting and queued-message cards are never retired.
- 2027-01-01 [active] `aic-assign session: continue` reuses a saved session ID. The server never reads or copies engine session-file contents.
- 2027-01-01 [must] Removing a card cannot orphan an unfinished targeted task or a waiting task's required session.
- 2027-01-01 [active] Legacy `aic-assign` work becomes a targeted task. The existing lead report and `max_chain` rules remain.
- 2027-01-01 [active] Task databases are ignored in every existing project on first load, without replacing custom `.gitignore` lines. Import and clone never bring a task database.
- 2027-01-01 [must] Visible copy says "the engine", never the underlying product name. Task work has no git or language assumption.

