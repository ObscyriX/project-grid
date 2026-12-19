# Flow: project-git

**Purpose:** Save and share a project's context files with git, from buttons in the UI.
**Starts at:** Calls on `Git`, from the server's git routes.
**Ends with:** Commits in the project folder's own repo, and pushes or pulls against the remote the human typed.
**Model:** mai-code-2-flash

All code is `core/vcs/src/lib.rs`. It runs the `git` program and is the only package that does. It acts on a project folder only, never on a card's working folder.

## Steps

1. **Init** — (`Git::init`, `is_repo`, `available`)
   - Does: runs `git init` in the folder. Doing it again changes nothing.
   - Fails: `NotAvailable` when `git` cannot be started.

2. **Status** — (`Git::status`)
   - Does: reports the branch, the `origin` address, and every changed file as `new`, `modified` or `deleted`, with paths using `/`. Files in folders are listed one by one. Ignored files are left out. `ahead` and `behind` compare with the remote branch as last fetched; both are none when there is nothing to compare with.
   - Out: `GitStatus`. A folder that is not a repo gives `is_repo: false` and nothing else.

3. **Commit** — (`Git::commit`)
   - In: a message.
   - Does: stages everything and commits. When the device has no git name or email set, the commit is made as `aic <aic@localhost>`.
   - Out: the new commit's short hash.
   - Fails: `Failed` for an empty message (checked first); `NotARepo`; `NothingToCommit`.

4. **Remote** — (`Git::set_remote`)
   - Does: sets `origin` to the address, adding or replacing it.

5. **Push, fetch, pull** — (`Git::push`, `fetch`, `pull`)
   - Does: push sends the current branch to `origin` and sets it as upstream. Fetch updates what is known of the remote. Pull fetches, then moves forward only when no merge is needed.
   - Fails: `NotARepo`; `NoRemote` without an `origin`; `Failed` with git's own message otherwise, such as a rejected push, a failed login, or a pull that would need a merge. A refused pull leaves the folder as it was.

6. **Clone** — (`Git::clone_into`)
   - In: an address and a folder that does not exist yet.
   - Does: clones into it.
   - Fails: `Failed` with git's message.

## Tests

- `core/vcs/tests/vcs.rs`: every step, using folders and a bare repo made for the test: no network and no login.

## Decisions

- 2026-12-19 [must] No password or token is stored or asked for. Login is the device's own git setup, and git is run so that it never stops to ask a question.
- 2026-12-19 [active] No merge is ever started. When both sides have moved, pull and push fail with git's message and the human sorts it out in a terminal.
