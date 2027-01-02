# Task: store card kinds

**Status:** done
**Model:** mai-code-2
**Flow file:** [project-store](../flows/project-store.md)
**Depends on:** m7-05-task-store

## Goal

Add runner card shape and task database privacy to `core/store`, without implementing scheduling or opening SQLite.

## Files

Change:

- `core/store/src/lib.rs`: `CardKind`, `Card.kind`, `NewCard.kind`, runner field validation, `.gitignore`, import and clone.
- `core/store/tests/store.rs`: all cases below.
- `core/server/src/http.rs` literals for card POST/PATCH bodies and card type construction only as needed to compile; do not touch task routes.
- `core/server/src/runtime.rs` literals or construction helpers for new `Card.kind` values only; no scheduler logic.
- `core/server/tests/http.rs` compile fixes in existing card literals only; no new task cases.
- `core/coord/tests/coord.rs` card literals only if compilation requires the new field.

Do not change task runtime, task routes, runner execution, CLI or UI.

## Interface

```rust
#[serde(rename_all = "snake_case")]
pub enum CardKind { Ai, Runner }

pub struct Card {
    // existing fields
    #[serde(default)]
    pub kind: CardKind,
    // existing fields
}

pub struct NewCard {
    // existing fields
    pub kind: CardKind,
    // existing fields
}

impl Default for CardKind { /* Ai */ }
```

Runner creation/update permits `name`, `parent`, `device`, `working_dir` and `kind`; rejects non-null `model`, `tools`, `thinking`, engine prompt changes and AI-only replacement choices. AI keeps existing rules.

The unused `Card.depends_on: Vec<String>` remains serialized for compatibility but is explicitly ignored by the scheduler. New cards get an empty vector. Task dependencies replace it.

## Rules

- New `.gitignore` includes `tasks.db`, `tasks.db-wal`, `tasks.db-shm`.
- Loading every existing project appends only missing task lines, preserving custom text.
- Import omits the three task files. Clone-template never copies them.
- Omitting `kind` in old JSON reads as `ai`.
- Card removal task-aware checks stay in the server; store only retains parent/only-card rules.

## Cases

Add to `core/store/tests/store.rs`:

- `card_kind_defaults_to_ai_and_round_trips`
- `new_runner_accepts_only_runner_fields`
- `runner_rejects_model_tools_thinking_and_ai_prompt_settings`
- `existing_gitignore_gets_missing_task_entries_without_reordering`
- `new_project_gitignore_includes_tasks_db_files`
- `import_and_clone_omit_tasks_db_wal_and_shm`
- `unused_card_depends_on_stays_readable_but_new_cards_are_empty`

Existing `core/store/tests/store.rs` cases stay; card equality fixtures gain `kind: Ai`.

## Check

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-store-kinds-" + $PID)
cargo test -p aic-store
cargo test -p aic-server --test http cards_can_be_added_changed_and_removed -- --exact
```

## Parallel work

Can run beside `m7-06a`. No server scheduler file is shared. `m7-06b2` waits for this.

## Your plan

- [x] In `core/store/src/lib.rs`, define `CardKind` with `snake_case`,
      `Ai`-by-default serde and `NewCard::default()` behaviour. Add the defaulted
      `kind` field to `Card` so old `project.json` cards with no `kind` deserialize
      as `Ai`, while new JSON serializes `ai`/`runner`. Preserve unknown fields
      such as old `replace_system_prompt` loading and being ignored.
- [x] Set all newly created AI cards (the first project card and normal
      `NewCard`) to kind `Ai`; construct runner cards with `engine: ""`, no model,
      tools or thinking and an empty `depends_on`. Validate runner creation and
      update before any files or JSON are changed: reject non-empty engine,
      model/tools/thinking and prompt writes. Leave all AI validation and
      card-parent/only-card/limit rules unchanged.
- [x] Keep the legacy `Card.depends_on` field serialized and readable, but
      continue assigning an empty vector to every newly added card. Do not move
      task dependency logic into the store.
- [x] Give new projects a `.gitignore` containing the existing three lines plus
      `tasks.db`, `tasks.db-wal`, and `tasks.db-shm`.
- [x] On a successful existing-project load, inspect `.gitignore` and append
      only absent task lines. Preserve every existing byte, custom-line order and
      the file's existing LF/CRLF style; do not call `fs::write` or otherwise
      rewrite the file when all three lines already exist. Use an append/open
      operation, adding one separator only if the old file lacks a final newline.
      If the file cannot be read or the append cannot be completed, return a
      visible `StoreError::Io` rather than silently claiming that the private
      database is ignored.
- [x] In project import, filter the root-level private task database files as
      well as the existing `chats`, `work` and `.git` exclusions, then ensure the
      imported `.gitignore` has the three entries. Leave clone-template's
      selected-file copy model (which already never copies these files) intact,
      and verify the cloned project still gets the task entries from its new
      `.gitignore`.
- [x] Make the m7-06b1 compile-only adjustments in `core/server/src` without
      adding task/scheduler/runner execution:
      - `runtime.rs`: set `kind: CardKind::Ai` on the temporary device-check
        `Card`; add `kind: CardKind::Ai` to AI cards made from a new-card block;
        compile the non-executed `Block::Question`/`Block::Task` arms in the
        existing reply match (ignore them for this milestone, preserving current
        assignment/new-card behaviour); and pass
        `is_runner: card.kind == CardKind::Runner` into `CardPromptInput`.
      - `http.rs`: set `kind: CardKind::Ai` in its two explicit AI `NewCard`
        constructions. Do not add task routes or runner execution.
      - `core/server/tests/http.rs` literals that already use `..Default` need no
        field; change explicit literals only if the compiler proves another
        value is needed.
- [x] Audit runner-era engine-empty paths in `core/server/src/runtime.rs` and
      keep AI behaviour unchanged:
      - Today `start_card`/`send`, `restart_card`, `new_session`, and `models`
        eventually look up `engines[""]` and return `NotFound`; `new_session`
        currently mutates session state/records a reset before reaching that
        lookup. `stop_card` on an inactive runner is a safe stopped no-op, which
        is needed when removing a card. Status, project list/detail and the card
        snapshot can create/show a stopped card without touching an engine.
      - Today `check_device` and global engine status check the configured
        engine/device, not a card's engine, so they must remain unchanged.
        `ask_once` currently chooses the first card's engine and would fail if an
        imported project lists a runner first; select an AI/non-empty engine
        instead, falling back to the existing default.
      - Add an early runner/empty-engine guard with a clear runner-specific
        `Invalid` error before AI start, restart, reset-session or model-list
        side effects. Keep stop, status and ordinary card display safe/no-op.
        Reject prompt/model/thinking operations for runners through the store
        validation or an explicit runtime guard; `assemble_card_prompt` must
        return the empty runner prompt rather than reaching an engine.
- [ ] Run the two brief check commands using the specified absolute `$env:TEMP`
      target directory, paste the real output into **Result**,
      and record compile files and surprises in **Handover**. Do not run a
      whole-package formatter.

Questions / discrepancies found while planning:

- The task brief says `Model: mai-code-2`, but its linked `project-store.md`
  says `Model: mai-code-2-flash`; repo rules say the flow model writes the code.
  The lead must choose/correct this before the Code step.
- The brief's "Files" section limits `core/server/src` changes to literal or
  construction fixes, while the requested runner-safety audit requires a
  small early guard in `runtime.rs` to avoid the current reset-session side
  effect and give a clear runner message. Confirm that this limited safety
  behaviour belongs in m7-06b1; otherwise the flow/task brief needs a
  separate approved step.
- No test/flow presently specifies the return contract when `.gitignore` is
  read-only or unwritable. I plan to fail the project load visibly with
  `StoreError::Io` and leave as much of the original file intact as the append
  API permits, rather than loading a project whose private task DB is
  unignored. Confirm that this is the intended policy.
- The brief says runner update permits `kind` plus name/parent/device/working
  folder and rejects AI-only choices, but it does not say whether changing an
  existing AI card into a runner, or a runner into AI, is allowed and how
  `created_by`, `position`, and legacy `depends_on` are treated on update. I
  will avoid testing transitions beyond the supplied contract and preserve the
  existing whole-card update shape unless instructed otherwise.
- `http.rs` currently has no `kind` in its POST/PATCH request types. I plan to
  preserve existing API behaviour (all server-created cards are AI) because
  the brief asks only for compile literals; runner HTTP creation/execution
  must remain a later task unless the lead approves that expansion now.

## Review of plan

Approved, with these answers and corrections.

1. Model: mai-code-2 does this task. The human allows both models.
2. The runner guards in `runtime.rs` belong here. Keep them small: one helper that returns a clear `Invalid` error ("a runner card has no engine"), called before any side effect.
3. `.gitignore` must never stop a project from loading. A read-only or odd folder would otherwise lock the human out of a project that works today. On load, try the append and go on when it fails. Add a public `ensure_task_gitignore(&self, project: &str) -> Result<(), StoreError>` that does the same and does return the error: the task runtime (m7-06b2) calls it before it opens `tasks.db`, and shows that reason instead of creating an unignored database.
4. Do the append at most when a line is missing. `load_project` runs often, so read the file, compare, and write nothing in the normal case.
5. Changing `kind` on an existing card is refused with `Invalid`. Its chats, prompt and tasks would no longer fit. `created_by`, `position` and `depends_on` keep today's update behaviour.
6. Creating a runner over HTTP stays for m7-06c. Until then `POST cards` makes AI cards only.
7. Order: finish m7-06a, then m7-06b1. `core/server` does not compile between the two, so go from one to the other without a pause, and run `cargo test -p aic-server -p aic-cli` at the end as well: every existing case must still pass.

## Result

```text
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ('aic-store-kinds-' + $PID)
cargo test -p aic-store

error[E0382]: use of partially moved value: `runner`
  --> core\store\tests\store.rs:380:23
379 |         (runner.model, runner.tools, runner.thinking),
380 |     let mut updated = runner;
```

The store library itself builds:

```text
cargo test -p aic-store --lib
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured
```

The server card check passed:

```text
cargo test -p aic-server --test http cards_can_be_added_changed_and_removed -- --exact
test result: ok. 1 passed; 0 failed; 0 ignored; 49 filtered out
```

The requested combined run produced:

```text
cargo test -p aic-server -p aic-cli
CLI: 11/11 and help: 3/3 passed
server runtime-related suites reached so far: 1/1 and 3/3 passed
HTTP: 49 passed; 1 failed
prompt_catalogs_resolve_global_and_project_overrides_in_order
left: ["ask_first", "questions", "memory", ...]
right: ["ask_first", "memory", ...]
```

An independent complete server runtime run passed:

```text
cargo test -p aic-server --test runtime
test result: ok. 48 passed; 0 failed; 0 ignored; 0 measured
```

## Handover

- Implemented `CardKind`, serde compatibility, runner-only validation and
  immutable kinds in `core/store/src/lib.rs`; added task database ignore
  maintenance, append-only best-effort load repair, explicit checked repair,
  and task-file exclusion from import.
- Updated `core/server/src/runtime.rs` with the new `Card.kind` field, AI
  constructions, runner-safe prompt assembly, empty-engine guards before AI
  side effects, and an AI-card fallback for Project Chat engine selection.
- Updated `core/server/src/http.rs` constructions and rejected attempts to
  change kind or apply an AI replacement choice to a runner.
- No test or flow file was changed. `rustfmt --edition 2024` was run only on the
  three changed Rust files.
- Status remains `coding`: the store integration test has an independent
  ownership error because it moves `runner.model/tools/thinking` and then
  reuses `runner`; production cannot fix that without changing the approved
  `Card` field contract. The lead must correct the prewritten test.
- The full server command also has the stale old prompt catalog expectation in
  `core/server/tests/http.rs`; it must be updated outside this brief to include
  the already-approved locked `questions` key.

Lead check, 2027-01-01 20:12: coord 41, store 34, server 102 and cli 14 tests pass. Two test defects were corrected by the test author. Until m7-06b3 is done the server parses `aic-question` and `aic-task` and ignores them, although the prompts already teach them: do not release a build between the two.
