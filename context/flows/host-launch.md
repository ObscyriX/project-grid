# Flow: host-launch

**Purpose:** Let a card run on this device or on another one over SSH, by wrapping the command that starts its agent and by reading and writing its files there.
**Starts at:** Calls on a `Host`, from the card runtime.
**Ends with:** A command to start locally (`ssh ...` for a remote card), or a file read or written on the card's device.
**Model:** mai-code-2

All code is `core/host/src/lib.rs`. It is the only package that knows how to quote for a remote shell. The human sets up SSH so that it logs in without asking anything; the tool passes `-o BatchMode=yes`, so a login that would ask fails instead of hanging.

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

## Tests

- `core/host/tests/host.rs`: the exact command for Linux and Windows targets; every refused value; local file read and write; local folder creation and the command built for a remote one; listing folders locally and the command built for a remote one; an unreachable host failing without hanging.

## Decisions

- 2026-12-19 [must] Only names and paths are passed on a remote command line. Free text, such as a system prompt, goes in a file.
- 2026-12-19 [active] Nothing in this flow has been run against a real SSH server. The tests check the commands that are built, not that a remote shell accepts them. The Windows forms are the least certain.
