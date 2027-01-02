# Flow: prompts

**Purpose:** Let a human edit Grid's added prompt text globally or for one project, while keeping the engine's own prompt and the tool-dependent text safe.
**Starts at:** Prompt routes, a card start, or a User Chat turn.
**Ends with:** Saved overrides, or the prompt text appended to a fresh engine session.
**Model:** mai-code-2

This flow owns prompt definitions and assembly. Card-specific handling is in [card-runtime](./card-runtime.md), hand-off wording in [assign-and-report](./assign-and-report.md), and User Chat in [project-chats](./project-chats.md). No product name is user-visible: say "the engine".

The default `ask_first` text is:

```text
## Ask before assuming
- Before you start, check that you know the goal, where to work and what finished looks like. If a missing answer would change the result, ask. Do not guess.
- First look for the answer in the task, your notes, shared memory and the project files. Ask only what you cannot find there.
- Ask before you change any files where you can. Ask again before anything that is hard to undo, or when the work turns out to be larger or different than described.
- Ask all your questions at once: numbered and short, each with the options you see and the one you recommend. Then end your reply and wait. Do not carry on with the part that depends on the answer.
- For a small choice that is easy to change later, choose, and say what you chose.
```

The locked `questions` section is sent only to AI card prompts, directly after `ask_first`. It is not sent to User Chat or runners:

````text
## Questions for the human
- A plain-text question does not pause a task. When you need an answer, end your reply with one valid `aic-question` block and then wait.
- Start every item with `question:`; `options:` is optional and separates choices with `|`; finish every item with `recommended:`.
- A working block is:

```aic-question
question: Which login flow should be built first?
options: Email | SSO
recommended: Email
```
````

## Steps

1. **Define and validate sections** — `core/coord/src/lib.rs` (`PromptSection`, `PromptSectionKey`, `PromptSource`, `PromptValues`, `PromptError`, `PROMPT_TEXT_MAX_CHARS`, `prompt_sections`, `validate_prompt_text`)
   - In: global and project overrides, and values for the current card or project.
   - Does: defines the ordered keys `ask_first`, `questions`, `memory`, `notes`, `scripts`, `user_chat`, `tools`, `safety`, `worker_limits`, `handoff`, `devices`, `new_cards`, `user_chat_actions`. `ask_first`, `memory`, `notes`, `scripts` and `user_chat` are editable; the rest are locked.
   - Public defaults add `QUESTIONS_DEFAULT_TEXT`. The question section is fixed and has no override.
   - Each section has a key, title, one-line help, editable flag, required placeholders, default text, level texts, source and resolved text. A blank override turns that section off.
   - `memory` uses `{memory}`; `notes` uses `{notes}`, `{notes_detail}` and `{plan}`; `scripts` uses `{shared_scripts}` and `{scripts}`. Lock-dependent values such as tools and devices are built from their real runtime inputs.
   - Does: validates editable text as at most 8,000 Unicode characters and keeps every required `{placeholder}`. Unknown `{words}` stay exactly as written.
   - Out: sections in card or User Chat assembly order, resolved from project, then global, then built-in.
   - Fails: a locked key, unknown key, text over 8,000 characters, or a missing required placeholder returns a plain validation error.

2. **Build the full added prompt** — `core/coord/src/lib.rs` (`assemble_card_prompt`, `assemble_user_chat_prompt`)
   - In: card `prompt.md` or User Chat base text, resolved sections, and paths or card data used by placeholders.
   - Does: assembles an AI card as its own prompt, `ask_first`, `questions`, `memory`, `notes`, `scripts`, `tools`, `safety`, `worker_limits`, then `handoff`, `devices` and `new_cards` lead sections. Runner cards have no prompt assembly.
   - Does: assembles User Chat as `user_chat`, then `ask_first`, then `user_chat_actions`.
   - `ask_first` remains byte-for-byte unchanged. The new locked section is the only question guarantee. User Chat does not receive it. Memory is omitted for a remote card.
   - Out: the complete Grid-owned prompt text. The engine's own prompt is not part of this value and cannot be shown.
   - Fails: never after section resolution; callers handle placeholder errors before assembly.

3. **Store sparse overrides atomically** — `core/store/src/lib.rs` (`load_global_prompts`, `load_project_prompts`, `save_global_prompts`, `save_project_prompts`)
   - In: `<root>/prompts.json`, or `<project>/prompts.json`; each is a JSON object from key to text.
   - Does: keeps only keys whose text differs from the next lower level. Project JSON is part of the project folder, so project import copies it and clone-template copies it.
   - Does: replaces each file atomically. Missing files mean no overrides at that level.
   - Out: sparse override maps.
   - Fails: unreadable text or broken JSON is a visible store error. The runtime never silently falls back to defaults.

4. **Make legacy and engine configuration append-only** — `core/store/src/lib.rs` (`Card`), `core/agent/src/lib.rs` (`AgentSpec`), `core/pi/src/engine.rs` (`PiEngine::start`), `core/pi/src/launch.rs` (`SessionSpec`, `build_command`), `core/server/src/main.rs` (`SessionSpec` construction), `core/server/src/runtime.rs` (`start_locked`)
   - In: cards and sessions started with a Grid-owned prompt file.
   - Does: removes `replace_system_prompt` from `Card`, `AgentSpec`, `SessionSpec` and command building. `build_command` emits only `--append-system-prompt`.
   - Legacy `project.json` may still contain `replace_system_prompt`; unknown data loads and the value is ignored. A card PATCH that still sends the field is accepted and ignored.
   - User Chat's `ask_once` and `ask_once_streaming` append its assembled prompt too.
   - Out: the engine's own prompt first, then Grid's prompt.
   - Fails: start errors are the existing `AgentError`; invalid old prompt choices are not errors.
   - Not verified: how the real engine's own prompt behaves when User Chat has no tools.

5. **Resolve prompts and restart affected runs** — `core/server/src/runtime.rs` (`prompt_sections`, `set_prompt_section`, `reset_prompt_section`, `user_chat_prompt`, `system_prompt_for`, `set_prompt`)
   - In: a global or project prompt change, or a request to assemble a card or User Chat prompt.
   - Does: resolves catalog text through `core/coord`, saves through `core/store`, and returns the changed section at the level requested.
   - On a change, a running card that resolves through the changed text gets the same-session restart policy as `set_prompt`: now when idle, after settling when busy. Cards whose project override shields them from a global change do not restart.
   - `system_prompt_for` uses the card's assembled sections and `user_chat_prompt` uses the User Chat order.
   - Out: resolved sections or a complete added prompt.
   - Fails: unknown project is 404; disk, JSON and runtime failures remain visible. A failed save does not restart cards.

6. **Expose prompt routes** — `core/server/src/http.rs` (`get_prompts`, `get_project_prompts`, `put_prompt`, `delete_prompt`, `update_card`)
   - In: global routes `GET /api/prompts`, `PUT /api/prompts/{key}`, `DELETE /api/prompts/{key}`; project routes are the same under `/api/projects/{p}`.
   - GET returns `{"sections":[{"key","title","help","editable","placeholders":[...],"default_text","global_text":string|null,"project_text":string|null,"source":"default|global|project","text"}]}` in assembly order. The global response has `project_text: null` and never uses source `project`.
   - PUT takes `{"text"}`; DELETE takes no body. Both return the affected resolved section.
   - Out: catalog data, or the saved/reset section.
   - Fails: unknown key or project is 404. Locked section, missing placeholder, or text over 8,000 characters is 400. Unreadable or broken prompt files are a visible server error.

7. **Add prompt data to the API client** — `ui/src/api/client.ts`, `ui/src/api/types.ts`
   - In: a global or project scope, key, and optional text.
   - Does: types the section and source response. Adds list, save and reset calls for both route families and reports the server's plain error.
   - Out: typed prompt catalogs and one typed changed section.
   - Fails: network, JSON and server errors become visible to the dialog.

8. **Keep prompt decisions pure** — `ui/src/state/prompts.ts`, `ui/src/state/prompts.test.ts`
   - In: loaded sections, a draft, the active level, and dialog scope.
   - Does: derives `Default`, `Edited`, `Edited for this project` and `Locked`; derives reset wording and the text shown as the default or lower-level source; detects unsaved edits.
   - Does: keeps blank text, placeholder text and unknown braces unchanged for the server to validate.
   - Out: immutable labels, draft state and close decisions for React.
   - Fails: no side effects; invalid server text is represented as a visible error.

9. **Edit one scope in one dialog** — `ui/src/dialogs/PromptsDialog.tsx`
   - In: machine scope or one project.
   - Does: lists sections with title, one-line help and source badge; locked sections are read-only and show representative text. Editable sections have an editor, **Save**, and **Reset to default** or **Use the all-projects text**.
   - Does: makes the default visible, says the engine's own prompt is always sent first and cannot be shown, and asks before closing unsaved edits.
   - Out: the selected scope's sparse overrides and a refreshed catalog.
   - Fails: locked, long, broken-placeholder, load and save errors remain visible without closing the dialog.

10. **Open prompt editing from the right place** — `ui/src/dialogs/PromptDialog.tsx`, `ui/src/shell/App.tsx`, `ui/src/cards/Board.tsx`
    - In: a machine Settings action, Project menu action, or card Prompt action.
    - Does: machine **Settings** opens **Agent prompts** for all projects. The Project menu opens **Project prompts** for this project.
    - Does: a card's Prompt dialog keeps its own `prompt.md` editor and read-only full added prompt, removes the replace switch, and links to **Project prompts**.
    - Out: the matching scope of `PromptsDialog`. The read-only view says the engine's own prompt is always first and cannot be shown.
    - Fails: no project-selected state leaves Project prompts unavailable; prompt dialog errors remain inline.

## Tests

- `core/coord/tests/coord.rs`: exact default `ask_first` remains byte-for-byte equal to the text above; ordered keys now include `questions` directly after `ask_first`; AI card order is own prompt, `ask_first`, `questions`, then existing sections; User Chat has no `questions`; runner assembly is absent; locked question example parses; all existing editable resolution tests stay; locked sections and engine-neutral wording remain.
- `core/store/tests/store.rs`: global and project sparse JSON reads and atomic writes; failed replacement leaves the last good file; broken or unreadable files error; old `replace_system_prompt` loads and is ignored; import and clone-template copy project prompt overrides.
- `core/pi/tests/launch.rs`, `core/pi/tests/pi_engine.rs`, `core/pi/tests/pi_session.rs`: `SessionSpec` has no replacement choice and a prompt file always emits `--append-system-prompt`, including the tool-free User Chat session.
- `core/server/tests/runtime.rs`: card and User Chat order; local and remote memory; no replacement flag; idle and busy same-session restart behaviour; unchanged cards do not restart; failed saves do not restart; old card data still starts.
- `core/server/tests/http.rs`: all global/project GET, PUT and DELETE routes, exact response shape, unknown and locked keys, missing placeholders, 8,000-character cap, broken files, old PATCH field accepted and ignored, and errors visible.
- `ui/src/api/client.test.ts`: every prompt route and body, null levels, source values, and error text.
- `ui/src/state/prompts.test.ts`: badges, reset labels, default/lower-level views, blank text, unsaved-close choice, and placeholders left intact.
- `npm run build` and `npm test` in `ui/`: the prompt API, state and dialogs type-check and pass.
- By hand in a browser: the machine and project entry points, locked/read-only views, save/reset, bad-placeholder and disk errors, unsaved-close prompt, responsive editor and project link.

## Not verified / Open questions

- How does the real engine's own prompt behave in tool-free User Chat when Grid's prompt is appended after it?

## Decisions

- 2027-01-01 [must] Our prompt is always added after the engine's own prompt; the engine's prompt is never replaced. The human chose this behaviour for cards and User Chat.
- 2027-01-01 [replaced] `tools`, `safety`, `worker_limits`, `handoff`, `devices`, `new_cards` and `user_chat_actions` stay locked because prompt editing cannot be allowed to remove guarantees on which the tool depends.
- 2027-01-01 [must] `questions`, `tools`, `safety`, `worker_limits`, `handoff`, `devices`, `new_cards` and `user_chat_actions` stay locked because prompt editing cannot remove safety or card-execution guarantees.
- 2027-01-01 [must] `questions` is a locked AI-card-only section. It cannot be overwritten, is sent directly after `ask_first`, and is never sent to User Chat or runners. `ask_first` remains editable and byte-for-byte unchanged.
- 2027-01-01 [must] Editable overrides are sparse and resolve project, global, then built-in. Broken files are errors, not a request to use hidden fallback text.
- 2027-01-01 [active] Project overrides live in the project folder and travel with import and clone-template, so prompt behaviour can be versioned with the project.
- 2027-01-01 [must] User-visible prompt text says "the engine" and never names the underlying engine product.
