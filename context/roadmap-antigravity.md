# Grid Roadmap — Antigravity-Inspired Improvements

Ideas captured on 2026-12-20 to evolve **Grid** while keeping every outside tool behind its own small interface (`core/agent`, `core/host`, `core/store`, `core/vcs`, `core/coord`, `ui/src/chat`).

## 1. First-class Artifacts Shelf
- Promote high-value outputs (plans, test reports, diffs, generated media) into a dedicated project **Artifacts** shelf instead of burying them inside chat scrollback.
- **Module fit:** `core/store` (artifact metadata), `core/server` (list/read routes), `ui/src/cards` (artifact viewer).

## 2. Live Focus Label & Step Checklist on Cards
- Let each running card emit a 3–6 word focus label (e.g. `"Running HTTP integration tests"`) and live step ticks directly on the compact canvas card, rather than only raw tool commands.
- **Module fit:** `core/agent` (optional focus event), `core/server/src/runtime.rs`, `ui/src/cards/Card.tsx`.

## 3. Reactive Wait (`aic wait <project>`) Instead of Polling
- Replace the 20–30 s `aic cards` polling loop with a single CLI command that blocks on the WebSocket until all running cards settle and returns one compact summary JSON.
- **Module fit:** `core/cli` (WebSocket client), `skills/aic/SKILL.md`.

## 4. Automatic Git Worktree Isolation for Parallel Workers
- When `Main` launches multiple coding workers in parallel, automatically give each worker its own `git worktree` branch so two agents physically cannot overwrite the same file.
- **Module fit:** `core/vcs` (worktree create/merge/remove), `core/server/src/runtime.rs`.

## 5. Inline Diff Review Inside Approvals
- Show a compact inline diff preview (with Approve / Reject per action) inside the Jira-style Approvals tray before a worker's file write or push lands.
- **Module fit:** `core/server/src/approvals.rs` (`preview` field already exists), `ui/src/shell/ApprovalsBell.tsx`.

## 6. Model Fallback Chain
- Allow each card to declare `primary → fallback` models so `429`, timeout, or quota failures automatically fail over without losing the run.
- **Module fit:** `core/store` (card config), `core/server/src/runtime.rs`.

## 7. Auto-Compact Command (`/compact`)
- When a card crosses a configurable token threshold (e.g. `150k`), summarize key facts into `notes.md` and emit `session_reset` automatically to keep sessions fast and cheap.
- **Module fit:** `core/server/src/runtime.rs` (already has `new_session` + `session_reset`), `ui/src/chat/CardChat.tsx`.

## 8. Reusable Workflow Macros / Slash Commands
- Bind short presets like `/bugfix`, `/review`, and `/test` to saved templates (`clone-template`) and default approval modes (`auto` / `assisted` / `manual`).
- **Module fit:** `core/store` (template presets), `ui/src/shell/MainChatDrawer.tsx`.
