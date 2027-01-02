# Flow: project-store

**Purpose:** Keep projects, cards, their files and their saved chats on disk, so every other part asks this one and nothing else knows the folder layout.
**Starts at:** Calls on `Store`, from the server and the card runtime.
**Ends with:** Files under `<root>/projects/<project>/`.
**Model:** mai-code-2-flash

`<root>` is `AIC_HOME` when set, otherwise `.aic` in the user's home folder. All code is `core/store/src/lib.rs`.

The store owns the layout but not the contents of `tasks.db`; that database is owned only by [task queue](./task-queue.md)'s `core/tasks`.

```
<root>/projects/<project>/
  project.json        the Project, as indented JSON
  prompts.json        optional sparse project prompt overrides
  .gitignore          chats/, work/, cards/*/system-prompt.md and private task database files
  tasks.db            task queue owned by core/tasks
  cards/<card>/       prompt.md, notes.md, notes-detail.md, plan.md, scripts/<name>/SKILL.md
  chats/<card>/       events.jsonl (the event log); the engine's own session files
  scripts/<name>/     scripts shared by every card
  work/               default working folder
```

## Steps

1. **Create a project** — (`Store::create_project`, `slug`, `recommended_limits`)
   - In: a name, and optionally a group and a working folder.
   - Does: the ID is the name lower-cased with every run of other characters turned into one `-`, trimmed of `-`. Makes the folders and `.gitignore`, and a first card `main` (engine `pi`, device `local`, created by `human`). Limits start at the recommended values: cards running at once is the processor count kept between 2 and 8, and total cards is twice that.
   - Out: the `Project`, also saved as `project.json`.
   - Fails: `Invalid` when the ID comes out empty; `NameTaken` when the folder exists.

2. **List, load, save** — (`list_projects`, `load_project`, `save_project`)
   - Does: lists every folder holding a readable `project.json`, sorted by name without regard to case; folders without one are skipped. Saving writes the whole file.
   - Fails: `NotFound` for an unknown project.

3. **Cards** — (`add_card`, `update_card`, `remove_card`, `is_thinking_level`, `Card`)
   - In: a `NewCard` or existing card.
   - Does: a new card's ID is the slug of its name; it gets engine `pi`, device `local`, `thinking: null` (the engine's default) and its folder. Updating replaces the card with the same ID. Removing takes the card out of the project and leaves its folders on disk, so a card added later under the same name picks up the old chat and notes. `thinking` is one of `off`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max` or null, and `is_thinking_level` says whether a word is one of them.
   - `Card.kind` is `ai` or `runner`, defaulting to `ai` when absent. Runner cards have no model or AI prompt. `replace_system_prompt` is ignored for old files.
   - Out: a saved `Card`, or a removed ID.
   - Fails: `Invalid` for an empty ID; `NameTaken` for an ID in use; `NotFound` for an unknown parent or card; `LimitReached` for the card cap; `InUse` for the only card or a parent.
   - The server checks [task queue](./task-queue.md) first and may refuse removal with 409 for an unfinished target or a waiting task session.

4. **Card files** — (`read_card_file`, `write_card_file`, `card_file_path`)
   - Does: reads or writes one of the four card files. A file that does not exist yet reads as empty text.
   - Fails: `NotFound` when the card is not in the project.

5. **Scripts** — (`script_dirs`, `list_scripts`)
   - Does: lists every folder holding a `SKILL.md` under the project's `scripts/` (shared), then under the card's `scripts/`, each sorted by folder name. Name and description come from the `name:` and `description:` lines between the `---` lines at the top of `SKILL.md`, with surrounding quotes removed. Without them the name is the folder name and the description is empty.
   - Out: `Script`s; `path` is the script's folder. `script_from_skill` does the describing from a folder name and the text of a `SKILL.md`, and is public so the runtime can use it for scripts on another device.

6. **Event log** — (`append_event`, `read_events`)
   - In: a JSON event for one card.
   - Does: appends one line `{"seq", "at_ms", "event"}` to `chats/<card>/events.jsonl`. `seq` starts at 1 per card and carries on from the last line of the file after a restart. Appends from several threads never share a number.
   - Out: the stored event; `read_events` returns those with `seq` greater than `since`.
   - Fails: `NotFound` when the card is not in the project.

7. **Plan text** — (`parse_plan`)
   - Does: reads checklist lines, at any indent, starting `- ` or `* `: `[ ]` is todo, `[~]` is doing, `[x]` or `[X]` is done. Other lines are ignored.

8. **Import and clone-template** — (`import_project`, `clone_project_template`)
   - In: a folder.
   - Does: when it holds a `project.json`, copies the folder into the projects folder under the project's ID, leaving out `chats/`, `work/` and `.git`, then makes empty `chats/` and `work/`.
   - A project's optional `prompts.json` is copied by import and by clone-template because it is part of the versioned project behaviour. Clone-template still leaves chat, notes and plan history out.
   - `tasks.db`, `tasks.db-wal`, and `tasks.db-shm` are never imported or cloned. Existing-project loads add them to `.gitignore` without replacing custom lines.
   - Out: an imported or cloned `Project`.
   - Fails: `NotAProject` without a `project.json`; `NameTaken` when that ID exists.

9. **Prompt overrides** — (`load_global_prompts`, `load_project_prompts`, `save_global_prompts`, `save_project_prompts`)
   - In: `<root>/prompts.json`, or a known project's `<project>/prompts.json`.
   - Does: owns all reads and atomic replacements of sparse key-to-text prompt objects. A missing file is an empty map. See [prompts](./prompts.md), step 3.
   - Out: a `PromptOverrides` map, or a saved file.
   - Fails: broken JSON, unreadable files and failed replacements are store errors visible to the caller; they never become an empty fallback.

10. **Delete a project** — (`Store::delete_project`)
    - In: a project ID.
    - Does: under the projects lock, checks the project exists, then removes the whole `<root>/projects/<project>/` folder: `project.json`, `prompts.json`, `.gitignore`, every card folder with its prompt, notes, plan and scripts, every chat folder, shared scripts, `work/`, `tasks.db` with its `-wal` and `-shm` files, and `.git` when the folder is a repo. The working folder is never touched, wherever it is, including an imported code repo or an external media folder, and nothing outside the project folder is touched.
    - Out: nothing; the folder is gone, so the project no longer lists.
    - Fails: `NotFound` for an unknown project; `Io` when the folder cannot be removed. There is no undo: unlike card removal, which keeps files on disk, this is the one destructive store action. A caller that can race a live engine or chat turn waits for it first; see [server-api](./server-api.md), step 11.

## Tests

- `core/store/tests/store.rs`: every step above, including numbering, limits, `Card.kind` compatibility, task-file `.gitignore` updates on new and existing projects, old prompt compatibility, prompt JSON, what import or clone-template leaves out, and that project delete removes the whole folder including chats, work, tasks.db and `.git`, leaves an external working folder and files outside it untouched, and returns `NotFound` for an unknown project.

## Decisions

- 2026-12-19 [must] The tool's own files live in the project folder, never in a card's working folder.
- 2026-12-19 [active] Recommended limits use the processor count only. Memory is not measured, because how much one engine process needs is not known yet.
- 2026-12-19 [active] `cards/*/system-prompt.md` is ignored by git. The runtime writes it for the engine from the card's own prompt plus the tool's rules, and it holds paths that differ from one device to the next.
- 2026-12-19 [active] Removing a card keeps its files, so a mistake can be undone by hand.
- 2026-12-19 [active] Import leaves `.git` behind; a project brought in by `git clone` keeps it because the clone is made in place (see [project-git](./project-git.md)).
- 2027-01-01 [must] `prompts.json` files are owned and atomically replaced only by the store. A broken prompt file is an error, never silent fallback.
- 2027-01-01 [active] Project prompt overrides stay in git, and are copied by project import and clone-template.
- 2027-01-01 [must] Task SQLite files are private to one project copy. They are ignored for new and existing projects and omitted by import and clone.
- 2027-01-01 [must] Card removal cannot orphan an unfinished targeted task or a waiting task's required session.
- 2027-01-02 [active] Project delete removes the whole project folder and has no undo, unlike card removal which keeps files. Only the project folder goes: the working folder, an external media folder, a git remote and card folders on remote devices stay, so a deleted project's real work is still recoverable from its remote or working folder. The task database goes with the folder, so no task check stands in the way.
- 2027-01-02 [active] The human directed that the lead agent write the project-delete steps of this flow itself, because the MAI Code models named in this file's header are not configured on this machine. This applies to the project-delete steps only.
