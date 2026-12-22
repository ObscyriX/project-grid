# Flow: project-chats

**Purpose:** Give each project a VS Code-style multi-thread **User Chat** docked on the right side of the canvas (replacing the docked `Main` card chat). It manages and debugs the project's cards while keeping `aic` self-contained alongside external CLI control (`aic chat`).
**Starts at:** Opening the right-side **User Chat** tab, creating a new chat thread, or sending a message to a User Chat thread (from the UI, HTTP API, or `aic chat` CLI).
**Ends with:** The thread persisted under the project folder and its messages/replies streamed live.
**Model:** mai-code-2

## Boundary

- **Project chats = control plane:** saved with the project under `<project>/chats/<thread-id>.json`, never on the canvas as a worker card, and never editing repo code behind `Main`'s back.
- **System prompt:** `core/coord/src/lib.rs` (`project_assistant_prompt`) defines its control-plane purpose, available tools/actions, and hard boundary against direct code edits or leaking tokens.
- **`Main` & worker cards = execution plane:** continue to live on the canvas, work in the repo, and remain controllable by external agents through the `aic` CLI.

## Steps

1. **Store chat threads per project** — `core/store/src/lib.rs`
   - Each project stores assistant threads under `chats/<id>.json` (`{id, title, model?, thinking?, created_ms, updated_ms, messages: [{role, text, thinking?, at_ms}]}`).
   - `list_project_chats(project)`, `create_project_chat(project, title?)`, `load_project_chat(project, id)`, `append_project_chat_message(project, id, role, text)`, `append_project_chat_message_with_thinking(project, id, role, text, thinking)`, `rename_project_chat(project, id, title)`, `set_project_chat_model(project, id, model)`, `set_project_chat_thinking(project, id, thinking)`, `delete_project_chat(project, id)`.

2. **Expose HTTP routes** — `core/server/src/http.rs`, `core/server/src/runtime.rs`
   - `GET /api/projects/{p}/chats` — lists threads (newest updated first).
   - `POST /api/projects/{p}/chats` — body `{"title"?}`; creates a new thread and returns it.
   - `GET /api/projects/{p}/chats/{t}` — returns the thread with messages; supports optional `?limit=N`, `?after_ms=T`, and `?include_thinking=false` for efficient reads.
   - `PATCH /api/projects/{p}/chats/{t}` — body `{"title"?, "model"?, "thinking"?}`; renames, sets model, or sets validated thinking level on a thread.
   - `DELETE /api/projects/{p}/chats/{t}` — removes a thread (204).
   - `POST /api/projects/{p}/chats/{t}/messages` — body `{"text"}`; appends the human message, runs the reply using the thread's `model` and `thinking` level (falling back to the lead card's model when unset), saves any assistant thinking text, and returns the updated thread.
   - `POST /api/projects/{p}/chats/{t}/messages/stream` — body `{"text"}`; same turn streamed as Server-Sent Events (`thinking_delta`, `text_delta`, `done` with the saved thread, or `error`).
   - `POST /api/projects/{p}/chats/{t}/abort` — triggers server-side abort of the active assistant run for that thread (`{"aborted": true/false}`).

3. **VS Code-style right-side panel** — `ui/src/shell/ProjectChatPanel.tsx` (replaces docked `Main` chat in `ui/src/shell/MainChatDrawer.tsx`)
   - Header has: thread selector dropdown, inline **Rename thread** button, **`+` New chat** button, **Delete thread** button (with inline confirmation before deleting), and tab switcher (`Chat` | `Tasks`).
   - Model selector sits in the composer footer as a searchable popover (`ui/src/shell/ProjectChatPanel.tsx`, reusing `ui/src/state/models.ts` and `ui/src/state/modelPrefs.ts`):
     - Search box filters across provider, model ID, and display name.
     - **Recent** models (last 8 chosen in this browser under `aic.models`) are pinned at the top, followed by **Favourites** (star toggle on each row) and grouped models.
     - Includes a **Free only** toggle, `upstream` and `free` badges, full `provider/id` tooltip, and a failure note for models whose last call failed.
     - Picking a model records it in `modelPrefs.noteUsed(key)` so recents stay shared with the card model picker.
     - Shows loading and retry states if the model list fails to load.
   - Empty state explains that this assistant is scoped to the open project and shows clickable quick-prompt chips (*"Show status of all cards"*, *"Why did a card fail?"*, *"List plans"*).
   - Message list auto-scrolls to the newest message, shows the latest 50 messages by default with a **Show earlier messages** button for long threads, shows timestamps, provides a copy button per message, streams live collapsible **Thinking…** and assistant reply text via SSE, displays live response speed (`tok/s`) and elapsed time while streaming and on the finished assistant message, persists collapsible thinking blocks on saved assistant messages, and provides a **Stop** button that aborts the run on the server and cancels the stream.
   - The composer footer also includes **Thinking** enable/disable and level controls saved directly on the active project chat thread (`setProjectChatThinking`).
   - Failed thread loads show an error toast instead of failing silently.
   - Messages are saved per project and survive reloads and server restarts.
   - `Main` remains fully accessible by clicking its card on the canvas (no longer docked on the right).

## Tests

- `core/store/tests/store.rs`: create/list/load/append/rename/delete project chat threads persisted on disk.
- `core/server/tests/http.rs`: all 6 `/api/projects/{p}/chats` routes (auth, 404 on unknown thread, persistence, message round-trip).
- `ui/src/api/client.test.ts`: chat thread API client methods.
- `ui/src/state/models.test.ts` and `ui/src/state/modelPrefs.test.ts`: filtering, grouping, labels, recents, favourites, and failed models used by the picker.
- `npm run build` and `npm test` in `ui/`: type-check, build, and unit tests.

## Decisions

- 2026-12-20 [active] Replace docked `Main` chat on the right with a project-scoped multi-thread assistant chat (VS Code style) so `aic` is self-contained while staying controllable by external agents via the `aic` CLI.
- 2026-12-20 [must] Project chat threads live in `<project>/chats/*.json` and are strictly separate from canvas worker cards and `Main`'s task session.
- 2026-12-21 [active] The right-side Project Chat model selector shares `aic.models` (`modelPrefs`) with the card model picker so recently selected and favourited models stay in sync across both. Model selection sits in the composer footer to keep the narrow header readable.
