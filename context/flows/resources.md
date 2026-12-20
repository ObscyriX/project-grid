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

3. **Serve media artifacts & attachments** — `core/server/src/http.rs`
   - `GET /api/projects/{p}/resources/{id}` validates the path stays inside the project's allowed folder (rejecting path traversal with 400) and streams with the proper MIME type for image, audio, and video.
   - `GET /api/projects/{p}/media?dir=<path>` lists image, audio, video, and PDF files in the given folder (defaulting to the project's `working_dir` or `work/`).
   - `GET /api/projects/{p}/media/file?path=<full_path>` streams a media file with its proper MIME type.
   - `POST /api/projects/{p}/cards/{c}/attachments` saves a base64-encoded attachment (photo, Excel, PDF, CSV, text, JSON, etc., capped at 20 MB) into the project's `work/attachments/` folder and returns its saved path.

4. **UI panels, Resource card & Media viewer** — `ui/src/cards/ContextPanel.tsx`, `ui/src/cards/ResourceCard.tsx`, `ui/src/cards/MediaViewerCard.tsx`, `ui/src/chat/CardChat.tsx`
   - `ContextPanel` lets the human view each card's own `notes.md`, `notes-detail.md`, `plan.md`, and shared `memory.md`, with a **"Save to context"** action on replies/snippets.
   - `ResourceCard` renders on the canvas and previews images or plays audio/video artifacts directly.
   - `MediaViewerCard` is a canvas card with compact view (folder path + file list) and a big modal viewer/player (images, audio, video, PDFs, sidebar list, Previous/Next controls).
   - `CardChat` provides a file attachment button (`Paperclip`) for photos, Excel, PDF, CSV, and text files, uploading via the attachment route and referencing the saved path in the prompt.

## Tests

- `core/store/tests/store.rs`: `.grid/` inside code folder vs central folder, `memory.md` read/promote, safe template storage.
- `core/server/tests/http.rs`: `/api/projects/{p}/memory`, `/promote`, and `/resources/{id}` MIME types + path-traversal rejection.

## Decisions

- 2026-12-20 [must] Media serving never allows paths outside the project folder; any `..` or absolute escape returns 400.
