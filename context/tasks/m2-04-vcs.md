# Task: m2-04-vcs

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2-flash
**Flow file:** [project-git](../flows/project-git.md)
**Depends on:** nothing

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Implement a small wrapper that runs the `git` program for one folder: init, status, commit, remote, push, fetch, pull and clone.

## Background

The project is a web app that runs AI agent sessions as cards. Its core is a Rust workspace with one package per part, so that any part can be replaced later. A package uses only what another package exports, and knowledge of one outside tool stays in one package.

## Files

Create or change only these. They exist already, holding the public interface with `todo!()` bodies:

- `core/vcs/src/lib.rs`.

Do not touch:

- Nothing else in this package.
- Any `Cargo.toml`. Other tasks run at the same time. If you need a dependency that is not there, name it in your plan.
- Any file under a `tests` folder. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Any other package.

## Interface

The stub files hold it. Keep every public name and signature as it is, because the tests are compiled against them. Private items are yours to choose.

## Rules

- Run `git` with `std::process::Command`; this package is synchronous.
- Git must never stop to ask a question: set `GIT_TERMINAL_PROMPT=0` on every call.
- Read status with `git status --porcelain=v1 -z --untracked-files=all` so paths with spaces and files in new folders come out right. A staged or unstaged delete is `deleted`, an untracked or added file is `new`, anything else is `modified`.
- This machine has no git name or email set, so the fallback identity in the flow file is needed for the tests to pass. Pass it with `-c user.name=... -c user.email=...` only when `git config user.name` or `user.email` is empty.
- `push` uses `git push -u origin HEAD`. `pull` uses `git pull --ff-only`.
- `ahead` and `behind` come from `git rev-list --left-right --count HEAD...@{upstream}` and are none when there is no upstream.
- Errors carry git's own stderr text, trimmed.
- It must build and pass on Windows and Linux.
- Do not run `cargo fmt` or any tool that rewrites files outside this brief. Format only your own files, for example `rustfmt --edition 2021 <file>`.
- Build and test only your own package (the check command below). Another package failing to build is not yours to fix.

## Out of scope

- Merging, rebasing, branches, stashing. Storing any login.

## Check

Run from the repo root:

```
cargo test -p aic-vcs
```

Done means every test in that output passes.

## Your plan

- [x] Implement private command helpers in `core/vcs/src/lib.rs`: start `git` with `GIT_TERMINAL_PROMPT=0`, run commands in `Git::_dir`, distinguish not-started commands as `VcsError::NotAvailable`, and trim stderr for `VcsError::Failed`.
- [x] Implement `Git::new` and `Git::available` with no git command for construction and `git --version` for availability.
- [x] Implement `Git::is_repo` and `Git::init` using `git rev-parse --is-inside-work-tree` and `git init`, mapping command-start failures to `NotAvailable`.
- [x] Implement `Git::status` by running `git branch --show-current`, `git remote get-url origin`, `git status --porcelain=v1 -z --untracked-files=all`, and `git rev-list --left-right --count HEAD...@{upstream}`; convert branch/remotes and NUL-separated new/modified/deleted paths, use `/` separators, and leave ahead/behind as `None` when the upstream comparison is absent.
- [x] Implement `Git::commit`: reject whitespace-only messages as `Failed`, require a repo, run `git add -A`, use `git diff --cached --quiet --exit-code` to return `NothingToCommit`, check `git config user.name` and `git config user.email`, and add `-c user.name=aic -c user.email=aic@localhost` only if either value is empty before `git commit -m <message>`; return `git rev-parse --short HEAD`.
- [x] Implement `Git::set_remote` by checking the repo, running `git remote get-url origin` and then `git remote set-url origin <url>` or `git remote add origin <url>` as appropriate.
- [x] Implement `Git::push`, `Git::fetch`, and `Git::pull`: each first requires a repo and origin, then runs `git push -u origin HEAD`, `git fetch origin`, and `git pull --ff-only` respectively.
- [x] Implement `Git::clone_into` with `git clone <url> <dest>` and return `Git::new(dest)` on success.

Questions

- none

Looks wrong

- none

## Review of plan

Approved, 2026-12-19, with one correction that matters for safety:

- `is_repo` must be true only when this folder itself holds `.git`. Do not use `git rev-parse --is-inside-work-tree`: a project folder that happens to sit inside some other repo would count, and a commit would then stage that outer repo's files. Check that `<dir>/.git` exists.
- Global options such as `-c user.name=...` go before the subcommand.
- In `-z` status output a rename entry is followed by a second path; skip it. Report a rename as `modified`.
- In `commit`, check the empty message first, then the repo.

## Result

```text
   Compiling windows-sys v0.61.2
   Compiling syn v3.0.10
   Compiling tempfile v3.27.0
   Compiling thiserror-impl v2.0.21
   Compiling thiserror v2.0.21
   Compiling aic-vcs v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\vcs)
    Finished `test` profile [unoptimized + dev] target(s) in 12.60s
     Running unittests src\lib.rs (target\debug\deps\aic_vcs-ee32246e7712ba91.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\vcs.rs (target\debug\deps\vcs-6a5d3044e78b20d2.exe)

running 10 tests
test a_plain_folder_is_not_a_repo ... ok
test clone_of_a_bad_address_fails ... ok
test git_is_available_here ... ok
test ignored_files_are_not_committed ... ok
test init_makes_a_repo_and_is_safe_to_repeat ... ok
test remote_actions_need_a_remote ... ok
test committing_nothing_is_reported ... ok
test status_lists_new_modified_and_deleted_files ... ok
test pull_refuses_when_both_sides_have_moved ... ok
test push_clone_fetch_and_pull_round_trip ... ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 41.22s

  Doc-tests aic_vcs

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Handover

Implemented the `core/vcs/src/lib.rs` Git wrapper and formatted only that file with `rustfmt --edition 2021`.

Done: all planned init, status, commit, remote, push, fetch, pull, and clone behavior is implemented.
Left: none.
Surprised: none.
Outside listed files: none.