# Flow: resources

**Purpose:** Support media/resource cards (audio, image, video) and shared project memory/context promotion across cards.
**Starts at:** A card or human adding/promoting a note snippet or referencing a media artifact in a project.
**Ends with:** Shared `memory.md` readable by all cards, or a media resource previewed/played on the canvas.
**Model:** mai-code-2

## Steps

1. **Shared memory & promote** — `core/store/src/lib.rs`, `core/server/src/http.rs`
   - Each project has a shared `memory.md` readable by every card (injected/linked in card context).
   - `GET /api/projects/{p}/memory` returns `{"text"}`.
   - `POST /api/projects/{p}/memory/promote` appends a curated snippet (with source card + timestamp) to `memory.md` or a card's `notes.md`.

2. **Storage location option** — `core/store/src/lib.rs`
   - A project can store Grid metadata either in the single central folder (optionally backed by one GitHub repo) or inside the project's own code folder (`.grid/`).

3. **Serve media artifacts** — `core/server/src/http.rs`
   - `GET /api/projects/{p}/resources/{id}` validates the path stays inside the project's allowed folder (rejecting path traversal with 400) and streams with the proper MIME type for image, audio, and video.

4. **UI panels & Resource card** — `ui/src/cards/ContextPanel.tsx`, `ui/src/cards/ResourceCard.tsx`
   - `ContextPanel` lets the human view each card's own `notes.md`, `notes-detail.md`, `plan.md`, and shared `memory.md`, with a **"Save to context"** action on replies/snippets.
   - `ResourceCard` renders on the canvas and previews images or plays audio/video artifacts directly.

## Tests

- `core/store/tests/store.rs`: `.grid/` inside code folder vs central folder, `memory.md` read/promote, safe template storage.
- `core/server/tests/http.rs`: `/api/projects/{p}/memory`, `/promote`, and `/resources/{id}` MIME types + path-traversal rejection.

## Decisions

- 2026-12-20 [must] Media serving never allows paths outside the project folder; any `..` or absolute escape returns 400.
