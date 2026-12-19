# Task: m2-06-host

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [host-launch](../flows/host-launch.md)
**Depends on:** nothing

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Implement the device layer: wrapping a command so it runs on another device over SSH, with correct quoting for a Linux or a Windows remote shell, and reading and writing a file locally or over SSH.

## Background

The project is a web app that runs AI agent sessions as cards. Its core is a Rust workspace with one package per part, so that any part can be replaced later. A package uses only what another package exports, and knowledge of one outside tool stays in one package.

## Files

Create or change only these. They exist already, holding the public interface with `todo!()` bodies:

- `core/host/src/lib.rs`.

Do not touch:

- Nothing else in this package.
- Any `Cargo.toml`. Other tasks run at the same time. If you need a dependency that is not there, name it in your plan.
- Any file under a `tests` folder. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Any other package.

## Interface

The stub files hold it. Keep every public name and signature as it is, because the tests are compiled against them. Private items are yours to choose.

## Rules

- The exact command strings are fixed by the tests in `core/host/tests/host.rs`. Match them character for character.
- Refuse what cannot be quoted safely; never try to escape it for `cmd`.
- `SshHost` runs its commands with `tokio::process::Command`, with stdin closed, and returns `Failed` with stderr when the exit code is anything but 0 (or 3 for a missing file when reading).
- This machine has an `ssh` program but no SSH server to connect to, so only the command building and one unreachable-host case can be tested. Keep the code that runs SSH short and plain.
- It must build and pass on Windows and Linux.
- Do not run `cargo fmt` or any tool that rewrites files outside this brief. Format only your own files, for example `rustfmt --edition 2021 <file>`.
- Build and test only your own package (the check command below). Another package failing to build is not yours to fix.

## Out of scope

- Starting agents. Reconnecting after a dropped connection. Storing keys or passwords.

## Check

Run from the repo root:

```
cargo test -p aic-host
```

Done means every test in that output passes.

## Your plan

- [x] Implement `Os::parse` for case-insensitive `linux` and `windows`, rejecting all other values.
- [x] Add private validation and quoting helpers for remote-shell values: Linux will reject line breaks and single-quote every value, replacing each `'` with `'\''`; Windows will reject line breaks, `"`, `%`, `^`, `&`, `|`, `<`, and `>` and double-quote every value without escaping.
- [x] Add private helpers to reject hosts beginning with `-` and invalid environment names, then implement `ssh_wrap` to build the exact SSH command, including Linux `cd`/`exec env` and Windows `cd /d`/`set` rules and omitting absent components.
- [x] Implement `ssh_read_command`, `ssh_write_commands`, and `ssh_home_command` with the Linux single-quote rule and Windows double-quote/refusal rule, including missing-file exit code 3, remote directory creation, and `/` normalization for Windows SCP destinations.
- [x] Implement `LocalHost::label`, `wrap`, `join`, `home`, `read_file`, and `write_file` with native path/file operations and missing-file handling.
- [x] Implement `SshHost::label`, `wrap`, and `join`, plus `home`, `read_file`, and `write_file` using short `tokio::process::Command` execution with stdin closed, stderr in `Failed`, exit code 3 mapped to `None` for reads, and temporary-file cleanup for writes.
- [x] Format only `core/host/src/lib.rs`, then run `cargo test -p aic-host` from the repository root and record the exact output.

### Questions

- nothing

### Looks wrong

- `ssh_home_command` returns `HostCommand` rather than `Result<HostCommand, HostError>`, so it cannot return `Unsafe` for a host beginning with `-` as required by the flow's quoting-safety rule.

## Review of plan

Approved, 2026-12-19. On what looked wrong: you are right that `ssh_home_command` cannot refuse a host. Keep its signature. Refuse a host that starts with `-` inside `SshHost::home`, before anything is run, and in the other three builders, which do return a `Result`.

- An empty host is refused too.
- For reads, any exit code other than 0 or 3 is `Failed`; SSH itself uses 255 when it cannot connect.

## Result

```text
   Compiling aic-host v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 4.51s
     Running unittests src\lib.rs (target\debug\deps\aic_host-86ec97a4ce741168.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\host.rs (target\debug\deps\host-09858b5f0cb23ddf.exe)

running 13 tests
test a_command_without_a_folder_has_no_cd ... ok
test asking_for_the_home_folder ... ok
test linux_environment_and_quotes_are_escaped ... ok
test ssh_host_wraps_and_local_host_does_not ... ok
test text_that_cannot_be_quoted_is_refused ... ok
test windows_commands_are_double_quoted_for_cmd ... ok
test os_names ... ok
test paths_are_joined_the_way_the_device_writes_them ... ok
test reading_a_remote_file ... ok
test writing_a_remote_file_makes_the_folder_then_copies ... ok
test local_files_are_read_and_written ... ok
test an_unreachable_ssh_host_fails_without_hanging ... ok

test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s

   Doc-tests aic_host

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Handover

Done: implemented the complete local/SSH host layer, exact command builders, quoting and validation, path joining, local file operations, SSH execution, and temporary upload cleanup.

Left: nothing.

Surprised: `ssh_home_command` cannot itself report an unsafe host because of its fixed return type, so validation is correctly performed by `SshHost::home` before execution, as approved.

Outside listed files: nothing; only the task brief and `core/host/src/lib.rs` were changed.

## Follow-up 1 (lead agent, 2026-12-19)

The runtime needs to list a card's script folders on another device. The flow file has a new step 4, "List folders", and `core/host/tests/host.rs` has two new tests at its end. The stubs are in `core/host/src/lib.rs`: `Host::list_dirs` on the trait (so `LocalHost` and `SshHost` do not compile until they have it) and `ssh_list_dirs_command`.

- `LocalHost::list_dirs`: the names of the folders directly inside `path`, sorted without regard to case; an empty list when `path` does not exist or is not a folder.
- `ssh_list_dirs_command`: the exact strings are in the test. Linux quotes with single quotes as elsewhere; Windows refuses what cannot be quoted, as elsewhere.
- `SshHost::list_dirs`: runs that command, splits stdout into lines, trims each, drops empty ones and sorts the same way. On a Windows target `dir /b /ad` exits with code 1 and prints nothing to stdout when the folder has no subfolders: treat exit code 1 with empty stdout as an empty list. Any other failure is `Failed`. Refuse a bad host before running anything.

Change only `core/host/src/lib.rs`. Check: `cargo test -p aic-host` (15 tests).

### Result of follow-up 1

```text
   Compiling aic-host v0.1.0 (C:\Users\shuklava\Desktop\prWorkspace\project-aic\core\host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.77s
     Running unittests src\lib.rs (target\debug\deps\aic_host-86ec97a4ce741168.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\host.rs (target\debug\deps\host-09858b5f0cb23ddf.exe)

running 15 tests
test a_command_without_a_folder_has_no_cd ... ok
test linux_environment_and_quotes_are_escaped ... ok
test os_names ... ok
test text_that_cannot_be_quoted_is_refused ... ok
test windows_commands_are_double_quoted_for_cmd ... ok
test listing_the_folders_in_a_remote_folder ... ok
test paths_are_joined_the_way_the_device_writes_them ... ok
test reading_a_remote_file ... ok
test ssh_host_wraps_and_local_host_does_not ... ok
test writing_a_remote_file_makes_the_folder_then_copies ... ok
test asking_for_the_home_folder ... ok
test linux_commands_are_single_quoted ... ok
test local_folders_are_listed_and_a_missing_one_is_empty ... ok
test local_files_are_read_and_written ... ok
test an_unreachable_ssh_host_fails_without_hanging ... ok

test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.40s

   Doc-tests aic_host

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```