# Task: m2-03-store

**Status:** done
**Model:** mai-code-2-flash
**Flow file:** [project-store](../flows/project-store.md)
**Depends on:** nothing

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Implement the store: projects, cards, card files, scripts and the per-card event log, all as plain files under one root folder.

## Background

The project is a web app that runs AI agent sessions as cards. Its core is a Rust workspace with one package per part, so that any part can be replaced later. A package uses only what another package exports, and knowledge of one outside tool stays in one package.

## Files

Create or change only these. They exist already, holding the public interface with `todo!()` bodies:

- `core/store/src/lib.rs`. You may split it into modules under `core/store/src/` if you keep the same public names exported from `lib.rs`.

Do not touch:

- Nothing else in this package.
- Any `Cargo.toml`. Other tasks run at the same time. If you need a dependency that is not there, name it in your plan.
- Any file under a `tests` folder. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Any other package.

## Interface

The stub files hold it. Keep every public name and signature as it is, because the tests are compiled against them. Private items are yours to choose.

## Rules

- `project.json` is written as indented JSON, and written whole each time.
- Event numbers must be unique and rising when several threads append at once. Keep the next number per card in memory behind a lock, and find it from the file on first use.
- Paths given back to callers are built with `Path::join`, never by gluing strings.
- `default_root` reads `AIC_HOME`, then `USERPROFILE` on Windows or `HOME` elsewhere.
- It must build and pass on Windows and Linux.
- Do not run `cargo fmt` or any tool that rewrites files outside this brief. Format only your own files, for example `rustfmt --edition 2021 <file>`.
- Build and test only your own package (the check command below). Another package failing to build is not yours to fix.

## Out of scope

- Running git. Starting agents. Any network access.

## Check

Run from the repo root:

```
cargo test -p aic-store
```

Done means every test in that output passes.

## Your plan

- [x] Implement `Store::new`, `Store::default_root`, `Store::root`, `Store::project_dir`, and `Store::card_dir`/`Store::chat_dir`, plus private helpers for disk paths, project loading, indented JSON writes, and directory creation.
- [x] Implement `slug` and `recommended_limits`, then `Store::create_project` and `Store::import_project`, including project/card folders, `.gitignore`, limits, and import exclusions for `chats`, `work`, and `.git`.
- [x] Implement `Store::list_projects`, `Store::load_project`, and `Store::save_project`, with readable `project.json` filtering and case-insensitive name sorting.
- [x] Implement `Store::add_card`, `Store::update_card`, and `Store::remove_card`, including ID validation, uniqueness, parent checks, and `max_cards` enforcement.
- [x] Implement `Store::card_file_path`, `Store::read_card_file`, and `Store::write_card_file`, plus the four card-file name mappings and empty reads.
- [x] Implement `Store::script_dirs` and `Store::list_scripts`, including shared/private ordering, frontmatter `name`/`description` parsing, quote trimming, and folder-name fallbacks.
- [x] Implement `Store::append_event` and `Store::read_events` with a lock-protected in-memory next-sequence map initialized from the event file, JSONL writing, restart recovery, and per-card sequence filtering.
- [x] Implement `parse_plan` for indented `- ` and `* ` checklist lines and all supported todo, doing, and done states.
- [x] Format only `core/store/src/lib.rs` or its permitted module files with `rustfmt --edition 2021`, and run `cargo test -p aic-store` from the repository root.

Questions

- nothing

Looks wrong

- nothing

## Review of plan

Approved, 2026-12-19. Notes:

- `update_card` and `remove_card` on a card that is not in the project give `NotFound`.
- Check the card is in the project (by loading `project.json`) before reading or writing its files or events.
- Write `project.json` to a temporary file in the same folder and rename it over the old one, so a crash cannot leave half a file.
- The test for `default_root` changes an environment variable; do not cache the root in a static.

## Result

```
   Compiling aic-store v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\store)
    Finished `test` profile [unoptimized + dev] target(s) in 4.12s
     Running unittests src\lib.rs (target\debug\deps\aic_store-9d86ae74d8bceb22.exe)

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\store.rs (target\debug\deps\store-d99d81b00d50f00d.exe)

running 15 tests
test default_root_follows_aic_home ... ok
test plan_text_becomes_items ... ok
test recommended_limits_follow_the_processor_count ... ok
test slug_makes_safe_ids ... ok
test project_names_must_be_usable_and_unique ... ok
test a_new_project_has_one_card_and_its_folders ... ok
test saving_a_project_keeps_changes ... ok
test each_card_has_its_own_event_numbers ... ok
test events_are_numbered_and_survive_a_restart ... ok
test the_card_limit_is_enforced ... ok
test scripts_are_listed_from_the_project_and_the_card ... ok
test card_files_read_empty_until_written ... ok
test projects_are_listed_by_name_and_broken_folders_are_skipped ... ok
test cards_can_be_added_changed_and_removed ... ok
test a_saved_project_can_be_imported ... ok

test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s

   Doc-tests aic_store

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Handover

Implemented the complete `core/store` public interface in `core/store/src/lib.rs`, including project/card CRUD, card files, scripts, plan parsing, imports, atomic whole-file project saves, and lock-protected per-card event sequencing.

Nothing is left in this task. No tests, flow files, or dependency manifests were changed.

Surprise: the package built cleanly and all 15 store tests passed on the final run; no concurrent-agent lock or fake-`pi` dependency delay was encountered.

## Follow-up 1 (lead agent, 2026-12-19)

Found by running the program by hand: the runtime writes `cards/<card>/system-prompt.md` for the engine, and git listed it as a file to commit. It is built from the card's prompt plus the tool's rules and holds paths that differ per device, so it must not be saved. The flow file and the test `a_new_project_has_one_card_and_its_folders` now require a third line in the `.gitignore` a new project gets:

```
chats/
work/
cards/*/system-prompt.md
```

Change only `core/store/src/lib.rs`. Check: `cargo test -p aic-store`. Record the result below.

### Result of follow-up 1

```
   Compiling aic-store v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\store)
    Finished `test` profile [unoptimized + dev] target(s) in 5.06s
     Running unittests src\lib.rs (target\debug\deps\aic_store-9d86ae74d8bceb22.exe)

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\store.rs (target\debug\deps\store-d99d81b00d50f00d.exe)

running 15 tests
test default_root_follows_aic_home ... ok
test plan_text_becomes_items ... ok
test recommended_limits_follow_the_processor_count ... ok
test slug_makes_safe_ids ... ok
test project_names_must_be_usable_and_unique ... ok
test events_are_numbered_and_survive_a_restart ... ok
test the_card_limit_is_enforced ... ok
test a_new_project_has_one_card_and_its_folders ... ok
test saving_a_project_keeps_changes ... ok
test projects_are_listed_by_name_and_broken_folders_are_skipped ... ok
test scripts_are_listed_from_the_project_and_the_card ... ok
test card_files_read_empty_until_written ... ok
test each_card_has_its_own_event_numbers ... ok
test cards_can_be_added_changed_and_removed ... ok
test a_saved_project_can_be_imported ... ok

test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.34s

   Doc-tests aic_store

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Follow-up 2 (lead agent, 2026-12-19)

Found in the browser: a project's only card could be removed, and so could a card that still had workers, which left cards the board cannot show. `StoreError` has a new variant, `InUse`, and the flow file (step 3) and the new test `a_card_with_workers_and_the_last_card_cannot_be_removed` say what is wanted:

- `remove_card` gives `InUse` when the card is the project's only card, or when any other card has it as `parent`. Check `NotFound` first.

Change only `core/store/src/lib.rs`. Check: `cargo test -p aic-store`.

### Result of follow-up 2

```
   Compiling aic-store v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\store)
    Finished `test` profile [unoptimized + dev] target(s) in 4.69s
     Running unittests src\lib.rs (target\debug\deps\aic_store-9d86ae74d8bceb22.exe)

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\store.rs (target\debug\deps\store-d99d81b00d50f00d.exe)

running 16 tests
test default_root_follows_aic_home ... ok
test plan_text_becomes_items ... ok
test recommended_limits_follow_the_processor_count ... ok
test slug_makes_safe_ids ... ok
test project_names_must_be_usable_and_unique ... ok
test events_are_numbered_and_survive_a_restart ... ok
test the_card_limit_is_enforced ... ok
test each_card_has_its_own_event_numbers ... ok
test scripts_are_listed_from_the_project_and_the_card ... ok
test card_files_read_empty_until_written ... ok
test projects_are_listed_by_name_and_broken_folders_are_skipped ... ok
test a_card_with_workers_and_the_last_card_cannot_be_removed ... ok
test cards_can_be_added_changed_and_removed ... ok
test a_saved_project_can_be_imported ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s

   Doc-tests aic_store

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Follow-up 3 (lead agent, 2026-12-19)

The runtime needs to describe a script that lives on another device, from the text of its `SKILL.md`. A stub `script_from_skill(folder, path, skill_text, shared) -> Script` is at the end of `core/store/src/lib.rs`, and the new test `a_script_is_described_by_its_skill_file` says what it must do: the name and description come from the `name:` and `description:` lines between the `---` lines at the top, with surrounding quotes removed; without them the name is the folder name and the description is empty.

You already do this inside `list_scripts`. Move that logic into `script_from_skill` and have `list_scripts` call it, so there is one place that reads a `SKILL.md`.

Change only `core/store/src/lib.rs`. Check: `cargo test -p aic-store` (17 tests).

### Result of follow-up 3

```
    Blocking waiting for file lock on build directory
   Compiling aic-store v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\store)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.72s
     Running unittests src\lib.rs (target\debug\deps/aic_store-9d86ae74d8bceb22.exe)

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\store.rs (target\debug\deps/store-d99d81b00d50f00d.exe)

running 17 tests
test a_script_is_described_by_its_skill_file ... ok
test plan_text_becomes_items ... ok
test default_root_follows_aic_home ... ok
test recommended_limits_follow_the_processor_count ... ok
test slug_makes_safe_ids ... ok
test project_names_must_be_usable_and_unique ... ok
test a_new_project_has_one_card_and_its_folders ... ok
test saving_a_project_keeps_changes ... ok
test events_are_numbered_and_survive_a_restart ... ok
test each_card_has_its_own_event_numbers ... ok
test scripts_are_listed_from_the_project_and_the_card ... ok
test the_card_limit_is_enforced ... ok
test projects_are_listed_by_name_and_broken_folders_are_skipped ... ok
test card_files_read_empty_until_written ... ok
test a_card_with_workers_and_the_last_card_cannot_be_removed ... ok
test cards_can_be_added_changed_and_removed ... ok
test a_saved_project_can_be_imported ... ok

test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s

   Doc-tests aic_store

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```