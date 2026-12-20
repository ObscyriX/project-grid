# Flow: project-chats

**Purpose:** Give each project a VS Code-style multi-thread **Project Assistant** chat docked on the right side of the canvas (replacing the docked `Main` card chat). It manages and debugs the project's cards while keeping `aic` self-contained alongside external CLI control.
**Starts at:** Opening the right-side **Chat** tab, creating a new chat thread, or sending a message to a project chat thread.
**Ends with:** The thread persisted under the project folder and its messages/replies streamed live.
**Model:** mai-code-2

## Boundary

- **Project chats = control plane:** saved with the project under `<project>/chats/<thread-id>.json`, never on the canvas as a worker card, and never editing repo code behind `Main`'s back.
- **System prompt:** `core/coord/src/lib.rs` (`project_assistant_prompt`) defines its control-plane purpose, available tools/actions, and hard boundary against direct code edits or leaking tokens.
- **`Main` & worker cards = execution plane:** continue to live on the canvas, work in the repo, and remain controllable by external agents through the `aic` CLI.

## Steps

1. **Store chat threads per project** — `core/store/src/lib.rs`
   - Each project stores assistant threads under `chats/<id>.json` (`{id, title, created_ms, updated_ms, messages: [{role, text, at_ms}]}`).
   - `list_project_chats(project)`, `create_project_chat(project, title?)`, `load_project_chat(project, id)`, `append_project_chat_message(project, id, role, text)`, `rename_project_chat(project, id, title)`, `delete_project_chat(project, id)`.

2. **Expose HTTP routes** — `core/server/src/http.rs`
   - `GET /api/projects/{p}/chats` — lists threads (newest updated first).
   - `POST /api/projects/{p}/chats` — body `{"title"?}`; creates a new thread and returns it.
   - `GET /api/projects/{p}/chats/{t}` — returns the full thread with messages.
   - `PATCH /api/projects/{p}/chats/{t}` — body `{"title"}`; renames a thread.
   - `DELETE /api/projects/{p}/chats/{t}` — removes a thread (204).
   - `POST /api/projects/{p}/chats/{t}/messages` — body `{"text"}`; appends the human message, builds a concise project-state snapshot (cards, states, errors, plans, memory summary, recent assignments), runs a reply using the existing project control helpers (or configured engine/assistant hook), appends the reply, and returns the updated thread.

3. **VS Code-style right-side panel** — `ui/src/shell/ProjectChatPanel.tsx` (replaces docked `Main` chat in `ui/src/shell/MainChatDrawer.tsx`)
   - Header has: thread selector dropdown, **`+` New chat** button, **Delete thread** button, and tab switcher (`Chat` | `Tasks`).
   - Empty state explains that this assistant is scoped to the open project and suggests quick prompts (*"Show status of all cards"*, *"Why did a card fail?"*, *"List plans"*).
   - Messages are saved per project and survive reloads and server restarts.
   - `Main` remains fully accessible by clicking its card on the canvas (no longer docked on the right).

## Tests

- `core/store/tests/store.rs`: create/list/load/append/rename/delete project chat threads persisted on disk.
- `core/server/tests/http.rs`: all 6 `/api/projects/{p}/chats` routes (auth, 404 on unknown thread, persistence, message round-trip).
- `ui/src/api/client.test.ts`: chat thread API client methods.

## Decisions

- 2026-12-20 [active] Replace docked `Main` chat on the right with a project-scoped multi-thread assistant chat (VS Code style) so `aic` is self-contained while staying controllable by external agents via the `aic` CLI.
- 2026-12-20 [must] Project chat threads live in `<project>/chats/*.json` and are strictly separate from canvas worker cards and `Main`'s task session.
