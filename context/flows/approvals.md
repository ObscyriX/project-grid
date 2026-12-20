# Flow: approvals

**Purpose:** Gate agent actions behind a global human-in-the-loop approval policy (`auto`, `assisted`, or `manual`) with a Jira-style notification tray in the header.
**Starts at:** An engine requesting permission to run an action (shell command, file write/edit, delete, git push, etc.), or the human clicking Approve/Reject in the UI.
**Ends with:** The decision delivered back to the waiting card runtime and logged in the card's event log.
**Model:** mai-code-2

Engine-neutral types live in `core/agent/src/lib.rs` (`ApprovalRequest`, `ApprovalDecision`, `ApprovalMode`), so replacing Pi with another engine keeps this flow intact.

## Steps

1. **Evaluate policy** — `core/server/src/approvals.rs` (`ApprovalGate::request`)
   - In: a project, card, action summary, risk level (`low` | `high`), and optional command/diff preview.
   - Does: checks the global mode (`auto`: allow immediately; `assisted`: allow `low`, queue `high`; `manual`: queue everything). Pending requests are stored with a unique ID and broadcast over WebSocket.
   - Out: `Allow`, `AllowSimilar` (auto-allows matching pattern for this session), or `Reject` (with optional reason).
   - Fails: cancelling/stopping the card resolves all its pending approvals as `Reject` so no task ever deadlocks.

2. **Expose over HTTP** — `core/server/src/http.rs`
   - `GET /api/approvals` lists pending approvals across all projects.
   - `POST /api/approvals/{id}/decide` takes `{"decision": "allow"|"allow_similar"|"reject", "reason"?}`.
   - `PUT /api/settings/approval-mode` sets `auto` | `assisted` | `manual` (persisted in `server-settings.json`).

3. **Header bell & Jira-style tray** — `ui/src/shell/ApprovalsBell.tsx`, `ui/src/shell/ApprovalDrawer.tsx`
   - Does: shows an Approvals button in the top header with a live badge count. Clicking opens a notification tray displaying Jira-style approval cards (project/card badge, action summary, command/diff preview, and Approve / Reject / Allow similar buttons) plus a quick mode selector.

## Tests

- `core/server/tests/approvals.rs`: `auto`/`assisted`/`manual` policy, approve/reject/allow-similar, card stop resolves pending approval without deadlock, HTTP auth and validation.
- `core/agent/tests/contract.rs`: engine-neutral approval request/decision contract against `FakeEngine`.

## Decisions

- 2026-12-20 [active] Global approval mode defaults to `assisted` so low-risk reads don't interrupt workflows while shell/write/push actions wait for human confirmation.
- 2026-12-20 [must] Stopping or resetting a card always cancels its pending approvals so background tasks cannot hang.
