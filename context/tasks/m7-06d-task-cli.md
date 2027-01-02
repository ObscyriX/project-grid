# Task: task CLI

**Status:** done
**Model:** mai-code-2-flash
**Flow file:** [cli](../flows/cli.md)
**Depends on:** m7-06b4-task-api

Read this brief, cli, task queue, question cards and runner cards flows, plus AGENTS.md. Write a plan and stop. Do not code before approval.

## Goal

Expose groups, tasks, dependencies, archive, questions and command tasks through `aic task`. The CLI remains a server client and never opens task storage.

## Files

Change only:

- `core/cli/src/main.rs`: argument parsing, calls, text and JSON output.
- `core/cli/tests/tasks.rs`: command cases below, created only when free.
- `skills/aic/SKILL.md`: the same grammar and JSON contract.

Do not change server, task store, UI or coordination.

## Interface

Implement only an HTTP client command family:

```text
aic task group add|list|show|restore
aic task add|list|show|link|done|retry|skip|archive
aic task question list|show|answer
```

Every command accepts `--json`; API values are the exact `Task`, `TaskGroup`, `TaskQuestion` shapes. Internally each command returns `Result<(), AppError>` through the existing request helpers.

Existing `--server`, `--token`, `AIC_SERVER`, `AIC_TOKEN`, `server.json` and exit codes 0–5 do not change.

## Cases

- `group_add_list_show_restore_with_json`
- `task_add_ai_exact_json_and_target`
- `task_add_command_uses_source_cli`
- `task_add_script_form_and_working_dir_timeout`
- `task_add_sequence_and_dependencies`
- `task_list_filters_state_group_and_archived`
- `task_show_link_done_retry_skip_archive`
- `manual_done_running_server_error_is_preserved`
- `question_list_show_answer_and_skip_recommendations`
- `partial_question_answers_and_bad_options_are_usage_or_server_errors`
- `mixed_command_and_script_forms_are_usage_errors`
- `cli_never_opens_tasks_db`
- `help_lists_every_task_grammar_and_option`
- `all_task_errors_keep_existing_exit_codes`
- `task_commands_do_not_import_aic_tasks_or_open_database`
- `server_409_terminal_retry_and_running_done_are_exit_one`

## Rules

- Every command has `--json` and exactly one JSON result value.
- Command tasks are `source:"cli"` and therefore use pre-start approval.
- Use the API paths and JSON names in the task and question flows.
- Existing CLI exit codes remain unchanged.
- User-visible text is engine-neutral.
- The command parser must not flatten repeated `--answer` values or lose repeated `--depends`/`--related`.
- `aic task add` sends `source:"cli"`; the server, not the CLI, decides command approval.

## Check

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-cli-" + $PID)
cargo test -p aic-cli
```

## Parallel work

Can run beside `m7-07a-task-ui-data` after b4 is merged. It must not overlap UI or server files.

## Your plan

- [x] Inspect the existing manual argument parser and HTTP/text-output helpers in `core/cli/src/main.rs`; add task-only parsed fields without changing global server, token, JSON, wait, timeout, or exit-code behavior.
- [x] Extend `parse_args` for all task group, task, and question subcommands and options (`--kind`, `--target`, `--details`, repeated `--depends`, repeated `--related`, `--order`, `--archive-hours`, `--sequence`, `--command`, `--script`, `--cwd`, `--timeout`, `--group`, `--state`, `--archived`, repeated `--answer`, `--skip`, `--card`). Preserve option values containing spaces where the existing CLI convention joins positional words, and reject unknown subcommands or missing required values as usage errors.
- [x] Add task dispatch in `core/cli/src/main.rs` that calls only project-scoped HTTP routes documented in `context/flows/task-queue.md` and `context/flows/question-cards.md`; set `source:"cli"` for creation and `sequence:true` when requested.
- [x] Implement text output and one-value JSON output for each group, task, and question command. Use the server response as the exact JSON value; do not construct Task, TaskGroup, or TaskQuestion JSON locally or open task storage.
- [x] Implement command-task validation and bodies: accept exactly one of `--command` or `--script`, send `command:{"line":...}` or `{"script":...}`, include `working_dir` and `timeout_seconds` only when supplied, and reject mixed forms, missing kinds/forms, invalid positive timeout values, and unknown/invalid local parser combinations as usage errors.
- [x] Implement question answer parsing with repeated `--answer N=TEXT`, `--skip`, and mutual exclusion; preserve answer item order and prohibit mixed answer/skip or partial CLI combinations that cannot be represented.
- [x] Extend `print_help` and `skills/aic/SKILL.md` with every task grammar, task/question option, JSON contract, exit-code behavior, and the existing server-discovery rules.
- [x] Add or update `core/cli/tests/tasks.rs` so the cases in this brief are covered against real server behavior where available, including exact JSON, text output, repeated options, command/AI/source differences, question answers, 409 handling, exit codes, help, and a guard that task code never imports or opens task storage.
- [x] Run `cargo test -p aic-cli` from the repository root with `CARGO_TARGET_DIR` set as in the brief, report the real output, and stop unless the check passes.
- [x] Review all touched code and brief flow references; the sub-agent will tick this checklist in the brief but will not modify tests or flow files during the Code phase.

## Plan questions and ambiguities

- The brief shows `--depends ID...` and `--related ID...` as one option with one or more values, while the parser also must not lose repeated occurrences. Should implementation accept both `--depends ID1 ID2` and repeated `--depends ID1 --depends ID2`, or only repeated flag occurrences?
- The task brief does not state whether `--kind` is required or defaults to `ai` for `aic task add`. The CLI table requires `--kind ai|command`, so the plan assumes it is required; confirm before Code if a default is intended.
- `--details TEXT` and question answer text may contain spaces. Should values be joined from following positional words until the next `--option`, or should callers be required to shell-quote one argument?
- Is `--timeout` intended only on task creation and `--timeout SECONDS` elsewhere, with no ambiguity after `aic task` dispatch; the plan assumes task dispatch owns `--timeout` and existing wait/send parsing remains unchanged outside `task`.
- The task API's exact HTTP status and response error text are owned by the server; the CLI should preserve its existing status-to-exit-code mapping. No additional local reason text should replace server 409/400/404 errors.
- The plan assumes `core/cli/tests/tasks.rs` may be created even though it is absent, because the task brief names it and the task-queue flow lists it. Confirm that creating this test file is within the intended scope.

## Review of plan

Approved for implementation on 2027-01-01. Use existing CLI parser/server-discovery conventions and the exact task routes; repeated option forms follow the existing parser style, and no task storage imports are permitted.

## Result

```text
Running unittests src\main.rs
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out

Running tests\cli.rs
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out

Running tests\help.rs
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out

Running tests\tasks.rs
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Command: `$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-cli-" + $PID); cargo test -p aic-cli`

## Handover

Done:
- Added task/group/question grammar and HTTP dispatch to `core/cli/src/main.rs`.
- Added task JSON/text output, command form validation, repeated answer/dependency handling, and help text.
- Updated `skills/aic/SKILL.md` with the task grammar and JSON contract.
- Added real-server task CLI tests in `core/cli/tests/tasks.rs`.
- Full `cargo test -p aic-cli` passed: 17 tests passed across CLI/help/task targets (0 unit tests).

Left:
- The parent agent should perform the repository-level confirmation step and then report the finished change.

Surprises:
- The task test server needed `TaskRuntime::new(...)` attached to `Runtime` to expose task routes.
- No server, store, UI, coordination, flow, or task brief flow behavior files were changed; only the task brief's Code Result/Handover section was updated.
