# Flow: host-launch

**Purpose:** Let a card run on this device or on another one over SSH, by wrapping the command that starts its agent and by reading and writing its files there.
**Starts at:** Calls on a `Host`, from the card runtime.
**Ends with:** A command to start locally (`ssh ...` for a remote card), or a file read or written on the card's device.
**Model:** mai-code-2

All command, device and operating-system process knowledge is in `core/host/src/lib.rs` and `core/host/src/process.rs`. This is the only package that knows how to quote for a remote shell or use a Job Object/process group. The human sets up SSH so that it logs in without asking anything; the tool passes `-o BatchMode=yes`, so a login that would ask fails instead of hanging.

## Steps

1. **Wrap a command** — (`ssh_wrap`, `Host::wrap`)
   - In: a program, its arguments, a working folder and environment variables, and the target's host and system.
   - Does: builds `ssh -T -o BatchMode=yes <host> <remote command>`.
     - Linux: every value in single quotes, with `'` written as `'\''`: `cd '<dir>' && exec env 'K=v' '<program>' '<arg>'...`. `env` is left out when there are no variables, and `cd` when there is no folder.
     - Windows (the remote shell is `cmd`): every value in double quotes: `cd /d "<dir>" && set "K=v" && "<program>" "<arg>"...`.
     - `LocalHost` returns the command unchanged.
   - Out: the command to start on this device.
   - Fails: `Unsafe` for a value that cannot be quoted: a line break anywhere; for Windows also `"`, `%`, `^`, `&`, `|`, `<` or `>`; a variable name that is not letters, digits and `_`; a host that starts with `-`.

2. **Read a file** — (`ssh_read_command`, `Host::read_file`)
   - Does: locally, reads the file. Over SSH, runs a command that prints the file, or exits with code 3 when it does not exist.
   - Out: the text, or none when the file does not exist.
   - Fails: `Failed` with what SSH wrote, for any other exit code.

3. **Write a file** — (`ssh_write_commands`, `Host::write_file`)
   - Does: locally, makes the folder and writes the file. Over SSH, writes the text to a temporary local file, makes the remote folder, copies with `scp -q -B`, then removes the temporary file. For a Windows target the remote path given to `scp` uses `/`.
   - Fails: `Failed` with what the command wrote.

4. **List folders** — (`ssh_list_dirs_command`, `Host::list_dirs`)
   - Does: returns the names of the folders inside a folder, sorted without regard to case. Locally it reads the folder. Over SSH it runs a command that prints one name per line.
   - Out: the names; an empty list when the folder does not exist.
   - Fails: `Failed` with what SSH wrote when the device cannot be reached.

5. **Ensure a folder exists** — (`ssh_mkdir_command`, `Host::ensure_dir`)
   - In: a folder path.
   - Does: locally, creates the folder and any missing parent folders. Over SSH, runs a command that creates the folder and any missing parents (`mkdir -p -- '<path>'` on Linux; `if not exist "<path>" mkdir "<path>"` on Windows).
   - Out: nothing on success.
   - Fails: `Unsafe` for a value that cannot be quoted; `Failed` with what the command wrote.

6. **Find the home folder and join paths** — (`ssh_home_command`, `Host::home`, `Host::join`)
   - Does: `home` returns the user's home folder on the card's device, trimmed. `join` joins with `/` for Linux and `\` for Windows; `LocalHost` joins the way this system does.

7. **Prepare and attach a local engine** — `Cargo.lock`, `core/host/Cargo.toml`, `core/pi/Cargo.toml`, `core/host/src/process.rs`, `core/host/src/lib.rs` (`AgentProcessLifecycle` implementation, `SystemProcessTracker`)
   - In: an engine command, a spawned child handle and `AgentProcessOwner`.
   - Does: `core/host/Cargo.toml` adds `aic-agent` only for the engine-neutral lifecycle trait. `core/agent/Cargo.toml` enables tokio's process types for that trait.
   - Does: on Windows, creates a Job Object and immediately assigns the spawned root; it does not use `CREATE_SUSPENDED`. `core/host/Cargo.toml` adds the already-locked `windows-sys 0.61.2` Foundation, JobObjects and Threading features. On Linux it sets a new process group.
   - Does: returns only an opaque engine handle to `core/pi`. Attach errors are included in the handle and are non-fatal; the card continues with `tracking:false`.
   - Out: a tracked engine identity or a same-shaped untracked identity.
   - Fails: spawn remains the engine package's failure. A host attachment error is returned to the runtime as visible diagnostic data.

8. **Classify and stop Grid-owned processes** — `core/host/src/process.rs` (`ProcessRegistry`, `SystemProcessTracker`)
   - In: shell `command_started`/`command_finished` times, process identities and an opaque Background stop ID.
   - Does: a process is Background when it started inside a shell window or has a tracked Background ancestor. One top-most row owns its descendants; other job/group members are engine-owned.
   - Does: stop rescans the row. Exited members count as stopped and a PID with a different start time is skipped as not ours; every still-matching process is stopped.
   - Does: orderly engine stop may leave Background. Force stop uses the whole Windows job or Linux group, retaining wrapper-safe behaviour.
   - Out: aggregate process snapshots and stop results. No arbitrary PID can enter the registry.
   - Fails: 500 only when matching processes remain after the stop. An escaped or already-exited process is not rediscovered from PID or parent walks.

## Tests

- `core/host/tests/host.rs`: the exact command for Linux and Windows targets; every refused value; local file read and write; local folder creation and the command built for a remote one; listing folders locally and the command built for a remote one; an unreachable host failing without hanging.
- `core/host/tests/process.rs`: Windows Job attachment without suspension, attach failure as non-fatal, shell-window and later-ancestor classification, engine-owned helpers outside the window, child-count and aggregate metrics, stop after an already-exited descendant, PID-reuse pure classification, unknown IDs, and ordinary versus forced stop.

## Decisions

- 2026-12-19 [must] Only names and paths are passed on a remote command line. Free text, such as a system prompt, goes in a file.
- 2026-12-19 [active] Nothing in this flow has been run against a real SSH server. The tests check the commands that are built, not that a remote shell accepts them. The Windows forms are the least certain.
- 2027-01-01 [must] `core/host` owns all operating-system process knowledge. Other packages use only the small engine-lifecycle and registry interfaces.
- 2027-01-01 [must] Windows uses the already-locked `windows-sys 0.61.2` Job Object APIs and does not use `CREATE_SUSPENDED`.
- 2027-01-01 [must] The existing target-Unix `libc 0.2.191` dependency moves from `core/pi` to `core/host`; Linux process knowledge no longer lives in the engine package.
- 2027-01-01 [replaced] Background stop required every represented process to retain its identity or the whole stop failed.
- 2027-01-01 [must] Background stop rescans, skips gone/reused identities, and stops every matching member. Force engine stop uses the complete tracked job or process group.
