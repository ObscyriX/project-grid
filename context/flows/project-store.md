# Flow: project-store

**Purpose:** Keep projects, cards, their files and their saved chats on disk, so every other part asks this one and nothing else knows the folder layout.
**Starts at:** Calls on `Store`, from the server and the card runtime.
**Ends with:** Files under `<root>/projects/<project>/`.
**Model:** mai-code-2-flash

`<root>` is `AIC_HOME` when set, otherwise `.aic` in the user's home folder. All code is `core/store/src/lib.rs`.

```
<root>/projects/<project>/
  project.json        the Project, as indented JSON
  .gitignore          chats/, work/ and cards/*/system-prompt.md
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

3. **Cards** — (`add_card`, `update_card`, `remove_card`, `is_thinking_level`)
   - Does: a new card's ID is the slug of its name; it gets engine `pi`, device `local`, `thinking: null` (the engine's default) and its folder. Updating replaces the card with the same ID. Removing takes the card out of the project and leaves its folders on disk, so a card added later under the same name picks up the old chat and notes. `thinking` is one of `off`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max` or null, and `is_thinking_level` says whether a word is one of them.
   - Fails: `Invalid` for an empty ID; `NameTaken` for an ID in use; `NotFound` for an unknown parent or card; `LimitReached` when the project already has `max_cards` cards; `InUse` when removing the project's only card, or a card that other cards have as their parent.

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

8. **Import** — (`import_project`)
   - In: a folder.
   - Does: when it holds a `project.json`, copies the folder into the projects folder under the project's ID, leaving out `chats/`, `work/` and `.git`, then makes empty `chats/` and `work/`.
   - Fails: `NotAProject` without a `project.json`; `NameTaken` when that ID exists.

## Tests

- `core/store/tests/store.rs`: every step above, including numbering after a restart, limits, skipped folders, the thinking field round-tripping, and what import leaves out.

## Decisions

- 2026-12-19 [must] The tool's own files live in the project folder, never in a card's working folder.
- 2026-12-19 [active] Recommended limits use the processor count only. Memory is not measured, because how much one engine process needs is not known yet.
- 2026-12-19 [active] `cards/*/system-prompt.md` is ignored by git. The runtime writes it for the engine from the card's own prompt plus the tool's rules, and it holds paths that differ from one device to the next.
- 2026-12-19 [active] Removing a card keeps its files, so a mistake can be undone by hand.
- 2026-12-19 [active] Import leaves `.git` behind; a project brought in by `git clone` keeps it because the clone is made in place (see [project-git](./project-git.md)).
