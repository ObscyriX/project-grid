# Flow: approvals

**Purpose:** Gate engine actions and pre-start runner commands behind a global human-in-the-loop approval policy, with a Jira-style notification tray in the header.
**Starts at:** An engine action, a non-page command task ready to start, or the human clicking Approve/Reject in the UI.
**Ends with:** The decision delivered back to the waiting card runtime and logged in the card's event log.
**Model:** mai-code-2

Engine-neutral types live in `core/agent/src/lib.rs` (`ApprovalRequest`, `ApprovalDecision`, `ApprovalMode`), so replacing Pi with another engine keeps this flow intact.

## Steps

1. **Evaluate policy** — `core/server/src/approvals.rs` (`ApprovalGate::request`)
   - In: a project, card, action summary, risk level (`low` | `high`), and optional command/diff preview.
   - Does: checks the global mode (`auto`: allow immediately; `assisted`: allow `low`, queue `high`; `manual`: queue everything). Pending requests are stored with a unique ID and broadcast over WebSocket.
   - Out: `Allow`, `AllowSimilar` (auto-allows matching pattern for this session), or `Reject` (with optional reason).
   - Fails: cancelling/stopping the card resolves all its pending approvals as `Reject` so no task ever deadlocks.

2. **Gate command tasks before process start** — `core/server/src/runner.rs` (`before_start`), `core/server/src/task_runtime.rs`
   - In: a claimed command task with source `page`, `cli`, or `ai`.
   - Does: only `page` bypasses this pre-start gate. `cli` and `ai` request the current policy before any process is spawned. A wait keeps the task `running`, sets `waiting for approval`, and owns the runner card.
   - Does: allow clears that detail; reject or Stop fails the task. Stale attempt decisions are conflicts and change nothing.
   - Fails: every caller holds the same server token, so this is an accident guard, not a security boundary against a caller with the token.

3. **Expose over HTTP** — `core/server/src/http.rs`
   - `GET /api/approvals` lists pending approvals across all projects.
   - `POST /api/approvals/{id}/decide` takes `{"decision": "allow"|"allow_similar"|"reject", "reason"?}`.
   - `PUT /api/settings/approval-mode` sets `auto` | `assisted` | `manual` (persisted in `server-settings.json`).

4. **Header bell & Jira-style tray** — `ui/src/shell/ApprovalsBell.tsx`, `ui/src/shell/ApprovalDrawer.tsx`
   - Does: shows an Approvals button in the top header with a live badge count. Clicking opens a notification tray displaying Jira-style approval cards (project/card badge, action summary, command/diff preview, and Approve / Reject / Allow similar buttons) plus a quick mode selector.

## Tests

- `core/server/tests/approvals.rs`: `auto`/`assisted`/`manual` policy, approve/reject/allow-similar, card stop resolves pending approval without deadlock, HTTP auth and validation.
- `core/server/tests/approvals.rs`: AI and CLI command tasks wait before spawn, page tasks bypass, runner state shows waiting approval, stale decisions are conflicts, and stop fails the task.
- `core/agent/tests/contract.rs`: engine-neutral approval request/decision contract against `FakeEngine`.

## Decisions

- 2026-12-20 [active] Global approval mode defaults to `assisted` so low-risk reads don't interrupt workflows while shell/write/push actions wait for human confirmation.
- 2026-12-20 [must] Stopping or resetting a card always cancels its pending approvals so background tasks cannot hang.
- 2027-01-01 [must] Runner approval happens before spawn. Only page-created commands bypass it; CLI and AI commands do not.
- 2027-01-01 [active] Task `source` is diagnostic provenance, not proof of identity, because all API callers use the same token.
