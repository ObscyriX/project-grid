# Task: provider and gateway sign-in

**Status:** done
**Model:** mai-code-2
**Flow file:** [provider-login](../flows/provider-login.md)
**Depends on:** m6-04-engine-install

Read this brief, provider-login, engine-install and server-api flows, plus AGENTS.md. Write a plan as a checklist and stop. No code or tests may be written before approval.

## Goal

Build machine-wide provider sign-in for the portable engine using API token paste. The page may save or remove credentials for built-in providers and save, edit, refresh or remove custom OpenAI-compatible gateways. Microsoft/GitHub API tokens are handled as opaque provider credentials; no OAuth or browser login is started.

## Background

The provider dialog, API client types and pure provider view already exist. The server routes and Pi credential implementation do not. Provider administration must remain behind the engine-neutral agent interface, while all provider IDs, auth-file shapes, gateway model discovery and credential storage remain in core/pi.

## Files

Change:

- `core/agent/src/lib.rs`: provider and gateway engine-neutral types plus `ProviderAdministration`.
- `core/pi/src/auth.rs`: provider credential read/write/remove and owner-only atomic file updates.
- `core/pi/src/gateway.rs`: gateway discovery, validation and models/auth atomic updates.
- `core/pi/src/lib.rs`: export provider modules and implementation.
- `core/server/src/runtime.rs`: provider administration wiring and runtime methods.
- `core/server/src/http.rs`: `/api/providers` routes and safe error mapping.
- `core/server/src/main.rs`: wire the provider implementation to Runtime only if construction needs it.
- `core/pi/tests/auth.rs`, `core/pi/tests/gateway.rs`: provider and gateway stand-in tests.
- `core/server/tests/http.rs`: provider route and secret-redaction tests.
- `ui/src/api/client.test.ts`, `ui/src/state/providers.test.ts`: provider API and state tests.
- `README.md`, `context/flows/provider-login.md`: update provider sign-in documentation.

Do not change:

- Card runtime or model selection behavior.
- CLI provider commands.
- OAuth or terminal login flows.
- Secrets in project files, events or logs.

## Interface

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub signed_in: bool,
    pub address: Option<String>,
    pub model_count: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewaySpec {
    pub name: String,
    pub address: String,
    pub token: String,
}

#[async_trait]
pub trait ProviderAdministration: Send + Sync {
    async fn list(&self) -> Result<Vec<ProviderStatus>, AgentError>;
    async fn save_token(&self, id: &str, token: &str) -> Result<ProviderStatus, AgentError>;
    async fn remove_token(&self, id: &str) -> Result<(), AgentError>;
    async fn create_gateway(&self, spec: GatewaySpec) -> Result<ProviderStatus, AgentError>;
    async fn update_gateway(&self, id: &str, spec: GatewaySpec) -> Result<ProviderStatus, AgentError>;
    async fn refresh_gateway(&self, id: &str) -> Result<ProviderStatus, AgentError>;
    async fn remove_gateway(&self, id: &str) -> Result<(), AgentError>;
}
```

HTTP routes:

- `GET /api/providers`
- `PUT /api/providers/{id}/credential`
- `DELETE /api/providers/{id}/credential`
- `POST /api/providers/gateways`
- `PUT /api/providers/gateways/{id}`
- `POST /api/providers/gateways/{id}/refresh`
- `DELETE /api/providers/gateways/{id}`

## Rules

- Credentials are written only to the portable engine's private agent folder.
- Tokens never appear in API responses, WebSocket events, debug logs, project files or git.
- Provider and gateway IDs/names remain opaque at server/UI boundaries.
- Gateway discovery is a local stand-in HTTP test and never an external network test.
- Invalid addresses, blank tokens/names, unknown providers and storage failures use the flow's status mapping.
- Page sign-in does not restart or alter running cards.
- Built-in provider implementation details stay in core/pi.
- Custom gateways use OpenAI-compatible `GET /models` discovery and `Bearer` authorization.
- Atomic file updates preserve the old credential/provider pair on failure.
- Microsoft/GitHub API credentials are opaque tokens; no OAuth flow or terminal command is used.

## Tests

- `core/pi/tests/auth.rs`: provider status, save/replace/remove, malformed/missing files, owner-only and atomic updates, no secret leaks.
- `core/pi/tests/gateway.rs`: stand-in HTTP server, one bearer GET, model limits, create/edit/refresh/remove, atomic rollback and safe failures.
- `core/server/tests/http.rs`: provider route JSON, 400/404/409/500 mapping, no token in responses/events/debug/project files.
- `ui/src/api/client.test.ts`: provider and gateway request shapes and token omission.
- `ui/src/state/providers.test.ts`: status/actions/address/token validation and clearing.

## Check

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ("aic-provider-login-" + $PID)
cargo test -p aic-agent
cargo test -p aic-pi --test auth --test gateway
cargo test -p aic-server --test http
Set-Location ui
npm test -- --run src/api/client.test.ts src/state/providers.test.ts
npm run build
Set-Location ..
```

## Your plan

- [x] Confirm the approved flow and this brief still match the existing UI contract before coding: provider IDs are opaque, all UI response shapes are non-secret, the existing dialog already supplies `name/address/token` for gateway create and update, and no provider operation is allowed to affect card runtime or model selection.
- [x] Add the exact engine-neutral `ProviderStatus`, `GatewaySpec`, and `ProviderAdministration` declarations to `core/agent/src/lib.rs` beside the existing administration types. Keep the token write-only: `GatewaySpec` is an input type only and no status/read type contains a credential.
- [x] Decide and implement a provider-specific error classification inside the engine-neutral boundary (or use an explicitly approved equivalent) so runtime wiring can distinguish bad input from unknown ID, missing portable engine, storage failure, and gateway refusal without string matching. Keep every resulting message neutral and free of the submitted token.
- [x] Add `core/pi/src/auth.rs` behind an exported `PiProviderAdministration` implementation. It will own the complete built-in catalogue, provider IDs, `<root>/engine/agent/auth.json` shape, and credential serialization; list missing files as signed out while treating malformed JSON as a whole-operation error.
- [x] In `core/pi/src/auth.rs`, implement save/replace/remove for one built-in credential entry while preserving unrelated entries. Validate unknown IDs and blank tokens before I/O, require a ready portable engine/layout as specified by the flow, and register tokens for redaction in the HTTP/runtime debug path before any operation that can fail.
- [x] Add a shared Pi-local secure JSON update helper (in `auth.rs` or an internal module if the approved plan permits it) for owner-only same-directory temporary files, `create_new`, full write/flush/sync, owner-only final permissions, and atomic rename. Clean temporary files on every error and use a replace/backup/rollback pattern where the target platform cannot rename over an existing file.
- [x] Add `core/pi/src/gateway.rs` for gateway address normalization/validation, provider-ID allocation, `GET /models` discovery, and `models.json` manipulation. Keep provider IDs, `openai-completions`, model IDs, request headers, and OpenAI-compatible response handling in this package only.
- [x] Implement discovery with `ureq` and a blocking call isolated from the async executor (`spawn_blocking` or the approved equivalent): trim and validate the HTTP(S) base address, make exactly one `GET <address>/models` with one Bearer header, reject unsafe redirects/credential-bearing URLs, accept the documented `data[].id` shape, and deduplicate non-empty IDs.
- [x] Enforce the gateway model boundary in discovery: accept at most 10,000 unique non-empty IDs, reject 10,001 without truncation, reject an empty catalogue and malformed response shape, map 401/403 to a safe 400-class gateway refusal containing the gateway's own useful wording after token redaction, and map transport/TLS/shape/storage failures safely. Never make an external network call in tests.
- [x] Implement gateway create, edit, refresh, and remove as serialized mutations preserving all unrelated providers. Create/edit discover models before publishing, store only the provider config in `models.json` and the opaque token in `auth.json`, and refresh reads only the stored credential. Return only a non-secret `ProviderStatus`.
- [x] Make every two-file gateway mutation transactional as a pair: prepare both complete replacements, preserve backups of old files, publish with rollback on any failure, and clean backups/temporary files. This includes create/update/remove and injected rename/write/crash-style failures; a failure must leave the old provider/credential pair unchanged.
- [x] Implement combined listing in the Pi provider implementation: Anthropic, OpenAI, Gemini, OpenRouter, and GitHub Copilot plus every custom gateway; accept a credential only when non-empty; include gateway name/address/model count but never a token. A missing file means empty state, while malformed `auth.json` or `models.json` fails the whole list without returning partial data.
- [x] Export the provider implementation modules from `core/pi/src/lib.rs` and add only the needed dependency changes in `core/pi/Cargo.toml`/the workspace lockfile. Use the already-locked `ureq` with JSON plus native operating-system TLS support; do not change unrelated package features.
- [x] Add `provider_administration: Option<Arc<dyn ProviderAdministration>>` to `RuntimeOptions` and provider methods to `Runtime`: list, save/remove token, and create/update/refresh/remove gateway. Map the classified Pi errors to `RuntimeError::{Invalid, NotFound, Limit, Agent, Store}` so `/api` gets 400/404/409/500 as the flow specifies.
- [x] Construct and register `PiProviderAdministration` only at the concrete-composition boundary in `core/server/src/main.rs` if `Runtime::new` cannot safely provide it. Preserve test injection through `RuntimeOptions`; do not leak Pi/package/provider file details into `core/server` request or response types.
- [x] Add the seven authenticated provider routes in `core/server/src/http.rs`, with the exact JSON methods and 200/201/204 responses in `server-api.md`. Define narrow request structs, use `JsonRejection` for malformed bodies, validate blank name/token and bad address, and omit request bodies from every log and event.
- [x] In each provider token/gateway-body handler, call the debug redaction registration (`DebugLog::hide`) before storage/discovery and make save/refusal fail safely if registration cannot be completed. Ensure response, request-log, debug, card event, WebSocket, project file, and installer paths cannot receive or retain the token.
- [x] Update provider HTTP error mapping so unknown provider/gateway is 404, invalid body/address/token/name and gateway 401/403 refusal is 400, missing/no portable engine and missing refresh credential are 409, and I/O/storage/malformed-file failures are safe 500 responses. Do not reuse the general `Agent` → 409 mapping when a provider operation is an internal storage failure.
- [x] Verify and, only if approved tests expose a real mismatch, make surgical updates to the existing provider UI/API integration: `ui/src/api/client.ts`, `ui/src/api/types.ts`, and `ui/src/shell/ProviderLoginDialog.tsx` already contain the routes, opaque IDs, password fields, validation, action flow, token clearing, and restart warning. Do not change model selection or card runtime behavior.
- [x] Use the lead-authored tests as the implementation contract. Before writing implementation, require `core/pi/tests/auth.rs` and `core/pi/tests/gateway.rs` to exist and verify that the listed server/UI cases cover the flow. Stop and report rather than modifying a test or flow if one is absent, contradictory, or already fails in a way unrelated to this task.
- [x] Implement the provider tests' stand-in cases without network: exact one bearer `/models` request, local certificate/TLS failure stand-in where supported, malformed/empty/oversize lists, atomic rollback and permission checks; provider tests must cover each built-in and no secret in status/error; server tests must cover exact route/status bodies and absence from responses, events, debug, and project records.
- [x] Update `README.md` only after the implementation passes: replace the current “not available yet” provider warning with page token-paste instructions for the portable engine, custom-gateway refresh/edit/remove behavior, the isolated `<root>/engine/agent` location, the no-OAuth/no-running-restart behavior, and the instruction to restart an already-running local card if needed. Keep package-specific/provider storage details out of user-facing wording.
- [x] Format only files changed for this task (not `cargo fmt` or any whole-package formatter), run the brief's exact targeted PowerShell check from the repository root, fix failures within this task's files, and paste the real command output into `Result`.
- [x] Complete `Handover` with the implemented pieces, any intentionally unanswered environmental points, and the fact that no cards were restarted or reconfigured by these routes.

### Questions / ambiguities

- The goal mentions “Microsoft/GitHub API tokens”, but the built-in catalogue and flow name only “GitHub Copilot” and do not list Microsoft. What exact built-in rows and opaque IDs must exist, and which auth entry type/ID should each Microsoft or GitHub token use?
- `ProviderStatus` in the requested Rust interface has required `kind`, `address`, and `model_count`, while the server-api table describes save-token as returning only `{"id","name","signed_in":true}` and the existing UI test fixture also omits the other fields. Is the route expected to return the full Rust struct (as the flow says “provider status”), or a response subset? The lead should settle this before the server test is written.
- `AgentError` currently has no distinct `NotFound`, `Unavailable`, `Storage`, or gateway-refusal variants. The requested 400/404/409/500 mapping cannot be done reliably with the current variants unless one implementation matches error text. Should this task add typed provider errors to `aic-agent`, add a provider-specific result error, or approve a different mapping?
- How is a custom gateway ID generated and what is the uniqueness/collision rule? Are duplicate display names allowed, and may a generated gateway ID ever collide with a built-in provider ID? The UI/server correctly treat IDs as opaque, but `core/pi` still needs a deterministic contract for `update/refresh/remove`.
- Is duplicate or edited gateway identity represented by one random stable ID stored in `models.json`, or is ID derivation from the name/address required? Random IDs make rollback straightforward but need a documented source and collision check.
- Exact validation of a gateway base address is underspecified: should query strings and fragments be rejected, should trailing slashes be normalized, and should `http://host/v1/` become exactly one `/models` request at `http://host/v1/models`?
- `ureq` commonly follows redirects. The flow says exactly one `GET /models`; redirecting an Authorization header could also disclose a token to another origin. Should redirects be rejected, or are same-origin redirects allowed while preserving exactly-one-request semantics? The plan assumes redirects are rejected unless corrected.
- The task's `Files` section says to change tests, but AGENTS.md says a Code-phase sub-agent must not change the tests or flow and must stop if they are wrong. This plan follows AGENTS.md: the lead writes/approves the tests and this Code sub-agent only consumes them.
- The pair-update requirement says a failed pair leaves the old pair, but updating two ordinary files cannot be made crash-atomic as one filesystem transaction. The plan uses prepared replacements plus backups and rollback; should an abrupt process crash be tested at only one injected publication point, or is recovery from backups after restart required too?
- The open question in `provider-login.md` asks whether a custom provider reads its key from `auth.json`. This is a possible core functionality blocker, not just a nice-to-have: if Pi ignores `auth.json` for custom providers, creation would report signed in but cards could not use the gateway. The flow should either approve/verify the assumption or explicitly choose the owner-only `models.json` token fallback before Code starts.
- The flow says token registration must refuse Save if redaction registration cannot happen, but `DebugLog::hide` currently returns no result and silently does nothing while debug is off. Is “cannot be registered” intended only for an enabled debug sink, and if so how should tests inject/register failure?
- Runtime currently auto-constructs `PiPortableEngine` in `Runtime::new`, but the module rule says only the server composition package names concrete implementations. Should provider administration follow the existing engine behavior (default Pi in `Runtime::new`) or be explicitly registered in `main.rs` for production and injected in tests? A single approach should be approved.
- `core/pi/Cargo.toml` currently has no `ureq`, `tempfile`, or Unix permission helper dependency, and the lockfile's existing `ureq` entry was built without TLS for the CLI. Adding `native-tls` and tests may update `Cargo.lock`; the task's file list does not mention either manifest or lockfile explicitly. Approve these necessary dependency-manifest/lock changes (they are required by the flow's named client) or amend the dependency plan.
- The new `auth.rs`/`gateway.rs` tests are listed in the brief but do not currently exist, and `core/server/tests/http.rs` has no provider cases. They must be written and checked against the approved flow before a Code-phase run, otherwise the requested check command will fail to locate the Pi test targets.
- The existing provider UI and API client are already implemented and passing their own stated contracts. No UI change is planned unless the server/flow response shape forces one; please confirm the intended Code scope is therefore primarily `core/agent`, `core/pi`, `core/server`, and `README.md`, with UI files changed only for a real approved mismatch.

## Review of plan

Approved for implementation on 2027-01-01. Microsoft/GitHub API sign-in is opaque API-token paste; the built-in catalogue is Anthropic, OpenAI, Gemini, OpenRouter and GitHub Copilot. ProviderStatus matches the existing UI shape (`kind?: builtin|gateway`, nullable address/model_count). A provider-specific typed error owns 400/404/409/500 mapping. Gateway IDs are opaque random stable IDs with no collision with built-in IDs. Gateway discovery rejects redirects and normalizes a trailing slash before appending `/models`. The custom gateway token stays in auth.json and provider config stays in models.json. Tests come before implementation and use only stand-in HTTP.

## Result

```text
cargo test -p aic-agent
test result: ok. 2 passed; 0 failed

cargo test -p aic-pi --test auth --test gateway
test result: ok. 3 passed; 0 failed
test result: ok. 2 passed; 0 failed

cargo test -p aic-server --test http
test result: ok. 55 passed; 0 failed

Set-Location ui
npm test -- --run src/api/client.test.ts src/state/providers.test.ts
Test Files  2 passed (2)
Tests  52 passed (52)

npm run build
✓ 3409 modules transformed.
✓ built in 800ms
```

## Handover

Implemented the engine-neutral provider contract, typed provider failures, secure Pi credential and gateway administration, transactional two-file writes, gateway model discovery, runtime injection, all seven provider API routes, secret redaction registration, and README instructions. Added the missing server route coverage and fixed the gateway stand-in to serve the create/refresh/edit requests independently. No UI code or card runtime/model-selection code changed because the approved UI already matched the API.

The exact provider UI tests and production build pass. No cards were restarted or reconfigured. Real external-gateway TLS, provider-specific GitHub token acceptance, and a running engine's auth-file re-read timing remain intentionally unverified by the stand-in tests.
