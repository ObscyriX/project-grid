# Task: task store

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [task-queue](../flows/task-queue.md)
**Depends on:** nothing

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Create the `aic-tasks` crate that implements the durable one-database-per-project task store. The server will be its only concrete wiring point; CLI, UI and other packages will use the public interface instead of SQLite.

## Background

The store owns groups, tasks, dependencies, claims, questions and archive state in `<project>/tasks.db`. The complete public Rust contract, transition table, SQL shape, JSON names and test requirements are fixed in the flow file. `rusqlite` 0.44.0 with `bundled` compiles SQLite into the binary and requires a C compiler; no application machine installs SQLite.

## Files

Create or change only these:

- `Cargo.toml`: add `"core/tasks"` to the workspace members only after the new crate has compiled alone.
- `Cargo.lock`: add the `aic-tasks` package and its dependencies.
- `core/tasks/Cargo.toml`: define `aic-tasks`, `serde`, `serde_json`, and `rusqlite = { version = "0.44.0", features = ["bundled"] }`.
- `core/tasks/src/lib.rs`: public interface and exports.
- `core/tasks/src/schema.rs`: open checks, schema and migration.
- `core/tasks/src/store.rs`: connection and transaction plumbing.
- `core/tasks/src/transitions.rs`: transition guards.
- `core/tasks/src/dependencies.rs`: dependency validation and recalculation.
- `core/tasks/src/claims.rs`: atomic claim selection.
- `core/tasks/src/queries.rs`: stable hydration and reads.
- `core/tasks/src/questions.rs`: question mutations and hydration.

Read but do not change:

- `core/tasks/tests/tasks.rs`: the pre-written contract tests; if a flow rule or test looks wrong, stop and report it.
- `context/flows/task-queue.md`: the durable contract and transition table.
- `context/flows/question-cards.md` and `context/flows/runner-cards.md`: question and command semantics.

Do not touch:

- Any server, CLI, UI, coordination, host, engine, or store package.
- Any flow file or test file, including `core/tasks/tests/tasks.rs`.
- The shared workspace `target` folder.

## Interface

Implement the complete public interface under “Public Rust interface” in [task queue](../flows/task-queue.md). Its names are:

```rust
pub fn open(project_dir: &Path) -> Result<Arc<dyn TaskStore>, TaskError>;

pub trait TaskStore: Send + Sync {
    fn schema_version(&self) -> u32;
    fn apply(&self, mutation: TaskMutation) -> Result<TaskEvent, TaskError>;
    fn query(&self, query: TaskQuery) -> Result<TaskPage, TaskError>;
    fn claim_ready(&self, claim: ClaimRequest) -> Result<Option<Task>, TaskError>;
}
```

Public data types are `TaskState`, `TaskKind`, `TaskSource`, `QuestionState`, `TaskError`, `TaskProgress`, `TaskGroup`, `TaskCommand`, `Task`, `CreateGroup`, `CreateTask`, `EditTask`, `AttemptResult`, `AttemptFailure`, `QuestionItem`, `TaskQuestion`, `QuestionAnswer`, `OpenQuestion`, `AnswerQuestion`, `ClaimRequest`, `TaskMutation`, `TaskQuery`, `TaskPage`, and `TaskEvent`.

Copy every field and variant from the flow exactly. `TaskGroup.restored_at_ms` and `RestoreGroup { group_id, now_ms }` support restore-aware archiving. `Retry` has only `task_id`. `CreateTask.session_id` is `Option<String>`. `ArchiveDue`, `ApprovalGranted`, attempt-aware `WaitForApproval` and `Cancel`, `GroupsChanged`, and `schema_version` are part of the contract.

Every public struct and enum derives `Debug + Clone + PartialEq`. `Task`, `TaskGroup`, `TaskQuestion`, and the structs in their JSON derive `Serialize + Deserialize`. Their JSON names are the exact field names in the flow, and JSON enums are `snake_case`.

`Task.target` uses a private serde adapter: Rust `None` is JSON `"any"`, and `"any"` deserializes to `None`.

## Rules

- Only this crate depends on `rusqlite`; no SQLite name or connection appears outside it.
- Use `rusqlite` 0.44.0 with only the needed features plus `bundled`; building requires a C compiler.
- Create `tasks.db` on first use. Enable foreign keys and WAL, and set a busy timeout.
- Use prepared statements and bound parameter values only. Never interpolate values into SQL.
- Claims, dependency changes, question closure, approval detail changes, attempt checks and archive changes are one transaction.
- Busy database errors wait through the configured busy timeout; concurrent claims never turn an expected lock wait into `Storage`.
- CreateTask in an archived group returns `Conflict`. Retry accepts only failed or waiting-answer tasks; done and skipped always return `Conflict`.
- ArchiveDue compares `now_ms` with the later of the last task finish and `restored_at_ms`. Restore uses the caller's server-clock `now_ms`.
- `claim_ready` returns at most one `Task`. `ClaimRequest.card_id` may claim a matching target, `any`, or an answered task bound to that same card. Names are resolved to card IDs before this crate.
- Enforce self-link, unknown-task, cross-group and cycle refusal inside `core/tasks` in the dependency write transaction. The crate does not call `core/coord`.
- Stale attempt mutations return `TaskError::Conflict` and change nothing. `Cancel { attempt_no: None }` cancels the attempt currently running and conflicts when no attempt is running.
- Retry accepts only failed and waiting-answer tasks. Done and skipped tasks always return `Conflict`.
- Stop and start failure become `failed`; they are not put back in `ready`.
- A broken database returns `Storage` without replacing the file.
- Record schema version 1 for a new database. Reopening it must keep version 1.
- Compile and test the crate before adding it to root workspace members. Temporarily make the crate its own workspace if Cargo requires that, then remove that temporary workspace declaration before adding the member.
- Set `CARGO_TARGET_DIR` to a unique folder under `$env:TEMP`; never use the repository's shared `target` folder.
- Format only files made or changed by this task with `rustfmt <file>`. Never run `cargo fmt`.

## Out of scope

- Runtime scheduling, `max_running`, process starts, HTTP routes, CLI and UI.
- Changing the tests or flow files.
- Card-level `depends_on`, engine session files, and command execution.
- Publishing or committing the change.

## Check

First, before adding the root member, run from the repo root in PowerShell:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-tasks-" + $PID)
cargo test --manifest-path core/tasks/Cargo.toml
```

Then add the root workspace member and run:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-tasks-" + $PID)
cargo test -p aic-tasks
```

Done means every test case in `core/tasks/tests/tasks.rs` passes with `test result: ok`.

## Your plan

- [x] Re-read `context/flows/task-queue.md` and `core/tasks/tests/tasks.rs` before implementation, including the newly moved race tests and the corrected Retry/restore archive contract.
- [x] Create the standalone `aic-tasks` crate with only `serde`, `serde_json`, and `rusqlite 0.44.0` using `bundled`; expose the exact public types, derives, snake-case serde names, `Task.target` `"any"` adapter, `open`, and `TaskStore` contract from the flow. No SQLite or `rusqlite` names leave this crate.
- [x] Implement schema initialization as version **1** in `PRAGMA user_version` (not an application data row). In one initialization transaction create:
  - `task_groups(id TEXT PRIMARY KEY, name TEXT NOT NULL, order_no INTEGER NOT NULL, archive_after_hours INTEGER NOT NULL CHECK(archive_after_hours >= 0), created_at_ms/updated_at_ms INTEGER NOT NULL CHECK(... >= 0), archived_at_ms INTEGER NULL CHECK(... >= 0), restored_at_ms INTEGER NULL CHECK(... >= 0))`.
  - `tasks` with the flow's complete column set, `group_id` foreign key to `task_groups`, primary-key ID, non-null text/integers, enum `CHECK`s for `kind`, `state`, and `source`, nonnegative checks for timestamps/attempt number/timeout, and the nullable `target_card`, session-card, timestamps, result/error/approval-detail and command columns.
  - `task_dependencies(task_id, depends_on, PRIMARY KEY(task_id, depends_on), foreign keys to tasks)` and `task_related` with the same constraints.
  - `task_questions` with the complete question-flow columns, a task foreign key, question-state check, boolean check, and question/answer JSON stored as TEXT.
  - Indexes for group visibility/order, task group/state/order and claim selection `(kind,state,answered_at_ms,order_no,created_at_ms)`, reverse dependency and related lookup, question card/state/task lookup, and `CREATE UNIQUE INDEX ... ON tasks(session_card_id) WHERE state='running' AND session_card_id IS NOT NULL` so one running task can own a card. All foreign keys will be enabled on every connection.
- [x] Keep `tasks.db` ownership explicit: the store owns one `Mutex<Connection>` per `open` handle, so one handle serializes its connection use, while separate `open` handles own separate connections. Set a nontrivial busy timeout before any write and enable foreign keys plus WAL. Every write method, including schema setup, claim, edge validation, question changes, and archive work, uses `BEGIN IMMEDIATE`/`TransactionBehavior::Immediate`; it holds the transaction only across the guarded read/validation/write. Concurrent same-handle calls queue on the mutex; concurrent handles queue at SQLite's writer lock. The busy timeout plus WAL makes the second writer wait rather than return `database is locked`, while the conditional claim update/partial unique index guarantees that a lost claim is `Ok(None)`, not a duplicate running row.
- [x] Open safely: for a new file, create and migrate version 1 under the initialization transaction. For an existing file, validate `PRAGMA quick_check`, SQLite version/schema expectations, and `PRAGMA user_version` before any DDL or WAL mutation; reject unsupported versions/schema as `TaskError::Storage` and preserve the original database bytes. Translate I/O/SQL errors to `Storage`; never delete, replace, fall back, or silently reinitialize a broken database.
- [x] Put all transition permission and stale-attempt checks behind one internal transition/guard function used by `apply`; it maps `(current state, mutation)` to the next state or `Conflict`, including exact Done/Retry/Skip/Cancel/OpenQuestion/approval/attempt rules. Recheck the attempt and row state inside the same `BEGIN IMMEDIATE` transaction, perform no writes before every guard passes, and roll the whole transaction back on refusal. Stop/start failure/recovery become `failed`; skipped/done remain final; running Done is refused. `Retry { task_id }` accepts failed and waiting-answer tasks only; done and skipped always conflict.
- [x] Put dependency and related-list validation in one internal graph helper executed after any intended edge change but before commit. It rejects self, missing, cross-group, duplicate/conflicting edges, and cycles; the cycle walk sees the latest locked state, so concurrent opposite-edge requests serialize and exactly one commits. Create-task dependency creation, full `EditTask.depends_on` replacement, AddDependency, and RemoveDependency all use this path.
- [x] After every dependency edit or terminal task transition, recalculate queued `blocked`/`ready` states for the whole affected group from all direct dependencies (done/skipped are the only satisfied states), then continue over reverse dependencies until no state changes. Thus multi-level dependents are correct without changing running/waiting/failed/final states, and editing dependencies can move a non-running task from ready to blocked or back. Return the changed tasks in one `TasksChanged` event.
- [x] Implement `CreateTask` order/sequence/session semantics and refuse task creation in an archived group. A sequence task is linked to the prior group task; explicit dependencies are still validated; `session_id: Some` is reused exactly, and `None` generates a fresh task-session ID. Enforce AI/command shape at this boundary (AI has no command; command has exactly one line/script and a positive timeout when supplied).
- [x] Implement claim matching and ordering: exclude archived groups, select one `ready` task of the requested kind, allow a card-bound target/`any`, but an answered task only on its saved `session_card_id`; prioritize answered tasks before unanswered, then earliest answer, order, and creation time. In the immediate transaction, record the card, increment attempt, and update to running with a state guard; check/translate the per-card unique-index race as `Ok(None)`.
- [x] Atomically open, answer, close, and skip questions with task state/attempt/session checks. Validate complete numbered answers and option values in the store, close questions without synthetic answers for Done/Retry/Skip, preserve durable question/task data on reopen, and let recommendation answers move the attached task to ready with `answered_at_ms` priority.
- [x] Implement archive as complete terminal groups only (nonempty and every task done/skipped). ArchiveDue computes its baseline as the later of the group's last task `finished_at_ms` and nullable `restored_at_ms`, includes the exact `baseline + hours` boundary, and leaves unfinished/empty groups unchanged. Manual archive must reject unfinished work. `RestoreGroup { now_ms }` clears `archived_at_ms` and sets `restored_at_ms=now_ms`; its next automatic archive therefore waits a fresh configured delay.
- [x] Implement stable query hydration and JSON round trips: group progress, task dependency/related lists, command, question items/answers, card/session, result/error and waiting details; hide archived groups/tasks unless `archived=true`; return `NotFound` for unknown records and do not expose cursors that are not in the contract.
- [x] Keep the public entry points and data types in `core/tasks/src/lib.rs`. Split private implementation into `schema.rs`, `store.rs`, `transitions.rs`, `dependencies.rs`, `claims.rs`, `queries.rs` and `questions.rs`; the flow names all of them.
- [x] Validate with the exact two test commands from the brief: first use a unique `$env:TEMP` target while compiling/testing the crate alone, add the root workspace member only after that passes, then run `cargo test -p aic-tasks`. Format only task-owned Rust files with `rustfmt <file>`, capture the real `test result: ok` output in the brief, and never run `cargo fmt` or touch the shared repository target.

Questions / issues to resolve in plan check:

- `TaskGroup.restored_at_ms` and `RestoreGroup { group_id, now_ms }` are part of the contract.
- The two real race tests are module-level tests in `core/tasks/tests/tasks.rs`.

## Review of plan

Approved, with these answers and corrections.

1. Retry on done or skipped work is `Conflict`, archived or not, and takes no `now_ms`.
2. The two claim-race tests are module-level tests.
3. Split into the modules you name. The flow is being updated to list them.
4. Setting WAL can itself meet a busy database when two handles open at once. Set the busy timeout first, and treat "already WAL" as success. Two `open` calls on a new folder at the same moment must both succeed.
5. `quick_check` reads the whole file. Run it once per `open`, not per call.
6. IDs must stay unique across restarts and two handles. Do not build them from a counter kept in memory.
7. Ignore the line in the brief that says a Cancel without an attempt number "may be" treated as current: a Cancel with `attempt_no: None` stops whatever attempt is running now, and is `Conflict` when none is.

## Result

Standalone crate:

```text
CARGO_TARGET_DIR=C:\Users\shuklava\AppData\Local\Temp\aic-tasks-standalone-20296
cargo test --manifest-path core/tasks/Cargo.toml

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 20 tests
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.28s
```

Workspace:

```text
CARGO_TARGET_DIR=C:\Users\shuklava\AppData\Local\Temp\aic-tasks-workspace-36824
cargo test -p aic-tasks

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 20 tests
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.65s
```

Direct finished test binary, 10 consecutive runs with one test thread:

```text
race repetition 1/10  ... test result: ok. 20 passed; 0 failed
race repetition 2/10  ... test result: ok. 20 passed; 0 failed
race repetition 3/10  ... test result: ok. 20 passed; 0 failed
race repetition 4/10  ... test result: ok. 20 passed; 0 failed
race repetition 5/10  ... test result: ok. 20 passed; 0 failed
race repetition 6/10  ... test result: ok. 20 passed; 0 failed
race repetition 7/10  ... test result: ok. 20 passed; 0 failed
race repetition 8/10  ... test result: ok. 20 passed; 0 failed
race repetition 9/10  ... test result: ok. 20 passed; 0 failed
race repetition 10/10 ... test result: ok. 20 passed; 0 failed
all 10 direct binary runs passed
```

Workspace resolution:

```text
CARGO_TARGET_DIR=C:\Users\shuklava\AppData\Local\Temp\aic-tasks-server-check-20416
cargo check -p aic-server

warning: field `replace_system_prompt` is never read
Finished `dev` profile [unoptimized + debuginfo] target(s) in 35.71s
```

## Handover

Implemented and verified the complete `aic-tasks` crate: exact public contract/serde, version-1 WAL schema and corruption checks, transaction-safe mutations/transitions/questions/archive, same-group DAG validation and cascading state recalculation, hydrated queries, and race-safe per-card claims. IDs use SQLite random blobs so separate handles/restarts cannot share an in-memory counter.

Changed task-owned files: `Cargo.toml`, root `Cargo.lock`, `core/tasks/Cargo.toml`, and the seven `core/tasks/src/*.rs` modules. The temporary `[workspace]` declaration and standalone `core/tasks/Cargo.lock` were removed. No test or flow file was changed. All 20 contract tests pass standalone, from the root workspace, and in 10 consecutive direct-binary race runs. `cargo check -p aic-server` also passes; its only warning is the pre-existing unread `replace_system_prompt` field. Nothing is left.

