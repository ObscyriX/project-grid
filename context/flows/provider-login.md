# Flow: provider-login

**Purpose:** Let the human sign in to built-in model providers or configure a custom OpenAI-compatible gateway, while returning only non-secret provider state.
**Starts at:** The "Sign in to a provider" button in the page.
**Ends with:** Provider credentials in the portable engine's private auth file, a custom gateway in its models file, or both removed.
**Model:** mai-code-2

This flow uses the portable copy's isolated agent directory from [engine-install](./engine-install.md). It does not use a terminal login and it never drives an OAuth or browser flow.

## Steps

1. **Open machine-wide provider sign-in** — `ui/src/shell/ProviderLoginDialog.tsx` (`ProviderLoginDialog`)
   - In: the human opens the page's machine-wide settings entry defined by [ui](./ui.md), then chooses "Sign in to a provider".
   - Does: lists built-in providers and a "Custom gateway" section. A gateway form takes a display name, base address and token, and each saved gateway shows its address, model count and Edit, Refresh models and Remove actions. The token field is cleared after each outcome and is never copied into browser storage.
   - Out: one provider credential action, with no token in dialog state after it completes.
   - Fails: while the portable engine is missing, the dialog tells the human to download it and disables Save. Network and server errors are shown as plain text.

2. **Read and send provider shapes** — `ui/src/api/client.ts` (`providers`, `saveProviderToken`, `removeProviderToken`), `ui/src/api/types.ts` (`ProviderStatus`)
   - In: `GET /api/providers`, the built-in credential routes, or the custom-gateway routes in [server-api](./server-api.md).
   - Does: treats provider IDs as opaque. It sends a token only in a JSON body over the authenticated API and never adds it to a URL, event, model setting or local storage.
   - Out: non-secret `ProviderStatus` values, including an optional address and model count for a custom gateway.
   - Fails: an error is shown and the token field is still cleared by step 3, as after every other outcome.

3. **Build the pure provider view** — `ui/src/state/providers.ts` (`providerRowView`, `gatewayAddressView`, `validateGatewayAddress`, `validateTokenField`, `clearTokenAfter`)
   - In: one provider status, the gateway name, address and token text, an outcome, and the close action.
   - Does: produces the status, model count and action choices. It trims an address, accepts only `http` or `https`, rejects embedded URL credentials, and trims and validates a non-empty token. Save, Replace, Edit, Refresh models and Remove are offered only when valid.
   - Out: a row view and token action state with no React dependency.
   - Fails: invalid input disables the action. `clearTokenAfter` returns an empty token after every result, including failure, and on close.

4. **Expose provider administration** — `core/agent/src/lib.rs` (`ProviderStatus`, `GatewaySpec`, `ProviderAdministration`)
   - In: engine-neutral built-in credential calls and custom-gateway create, update, refresh and remove calls.
   - Does: extends the administration interface beside `EngineAdministration`. IDs and names are opaque; address, status and model count may be returned, but no token shape exists. Package, file, provider and protocol details stay in the implementation.
   - Out: provider status only. No token-bearing read shape exists.
   - Fails: an unknown ID, invalid token or unsupported engine returns a typed error.

5. **Serve provider routes** — `core/server/src/http.rs` (`list_providers`, `save_provider_token`, `remove_provider_token`, `create_gateway`, `update_gateway`, `refresh_gateway`, `remove_gateway`), `core/server/src/runtime.rs` (`Runtime::providers`, `Runtime::save_provider_token`, `Runtime::remove_provider_token`, `Runtime::create_gateway`, `Runtime::update_gateway`, `Runtime::refresh_gateway`, `Runtime::remove_gateway`)
   - In: the routes in [server-api](./server-api.md).
   - Does: passes the token body directly to the registered implementation. It logs only method, safe path, status and time, never the body.
   - Out: provider status from step 4, or 204 for removal.
   - Fails: 400 for an empty name/token or a bad address/body; 404 for an unknown provider; 409 without the portable engine; 500 for a safe storage error. Errors never echo the token.

6. **Discover gateway models** — `core/pi/src/gateway.rs` (`discover_models`, `validate_gateway_address`), `core/pi/Cargo.toml`
   - In: a trimmed gateway address and token.
   - Does: sends one `GET <address>/models` with `Authorization: Bearer <token>`, reads `{"data":[{"id":"..."}]}`, and accepts at most 10,000 unique non-empty IDs. The HTTP client is `ureq`, already in the workspace lockfile for `core/cli`, with its `native-tls`/JSON build so TLS uses the operating system certificate store.
   - Out: the model IDs, or a safe gateway error. Certificate checks remain on.
   - Fails: unreachable address, untrusted TLS certificate, 401/403 with the token refused in the gateway's own words, invalid shape, or an empty list. More than 10,000 models is refused without truncating the list and asks the human to reduce or change the gateway catalogue.

7. **Write gateway and token atomically** — `core/pi/src/gateway.rs` (`save_gateway`), `core/pi/src/auth.rs` (`PiProviderAdministration::save_token`, `credential_entry`), `core/pi/src/lib.rs`
   - In: an opaque provider ID and a token.
   - Does: keeps other providers in `models.json`, then writes this one under `{"providers":{"<id>":{"baseUrl":address,"api":"openai-completions","models":[{"id"}]}}}`. The token is separately written as that provider's `{"type":"api_key","key"}` entry in `auth.json`; it is not written into `models.json`.
   - Out: `{"kind":"gateway","id","name","address","signed_in":true,"model_count":n}`. Each JSON update uses an owner-only temporary file in its folder and an atomic rename, and a failed pair leaves the old pair.
   - Fails: storage or rename errors return a safe error and remove temporary files. The token is never written to a card, project or log.

8. **List providers and gateways** — `core/pi/src/auth.rs` (`list`, `has_token`), `core/pi/src/gateway.rs` (`list_gateways`)
   - In: the supported provider catalogue and `<root>/engine/agent/auth.json` plus `models.json`.
   - Does: reports Anthropic, OpenAI, Gemini, OpenRouter and GitHub Copilot, plus every saved custom gateway. It accepts a credential only when it is non-empty. Gateway rows include display name, address and model count, never the token.
   - Out: non-secret status for each built-in provider and each saved gateway, including address and model count for gateways.
   - Fails: a missing file means no signed-in providers. Invalid JSON is reported as a safe auth-file error and no partial credential list is returned.

9. **Refresh or edit a gateway** — `core/pi/src/gateway.rs` (`refresh_gateway`, `update_gateway`)
   - In: a gateway ID, a stored credential for refresh, or a new name, trimmed address and token for edit.
   - Does: repeats one model-list request and atomically replaces only the gateway's provider entry. Edit also replaces the credential. More than one gateway can exist; provider IDs and the `models.json` shape stay in `core/pi`.
   - Out: a fresh non-secret `ProviderStatus`.
   - Fails: every failure from step 6 or a storage failure leaves the previous files unchanged.

10. **Remove one provider or gateway** — `core/pi/src/auth.rs` (`remove_token`), `core/pi/src/gateway.rs` (`remove_gateway`)
   - In: a provider ID.
   - Does: for a built-in provider removes only its auth entry. For a gateway removes both its `models.json` provider and auth entry. Each file is updated through an owner-only same-folder temporary file and atomic rename, with rollback of the pair on failure. An absent entry is already removed.
   - Out: no credential for that provider, and for a custom gateway no provider in `models.json`.
   - Fails: a read, write or rename failure leaves the original file, removes an unfinished temporary file and returns a safe 500. It never deletes `models.json`.

11. **Running and future cards** — `core/pi/src/engine.rs` (`PiEngine::start`), `core/server/src/runtime.rs`
   - Does: a new local card started from the portable copy sees `<root>/engine/agent` and can read the saved auth file. The routes do not change a running card, expose provider environment variables or write a token into `AgentSpec`.
   - Out: saved credentials are available to the portable engine on its next auth-file read.
   - Fails: no timing claim is made for an already-running process. Pi's documentation does not say when a running process re-reads `auth.json`, so the page tells the human to restart a running card if the provider is not available after sign-in or removal.

12. **Keep secrets out of records** — `core/server/src/http.rs` (`log_request`), `core/debug/src/lib.rs` (`DebugLog::hide`)
   - In: a provider save request and its result.
   - Does: request-body logging remains absent. The submitted token is registered for redaction before the storage call, and a failed error is reduced to text that contains no token. Provider routes emit no event and no WebSocket event.
   - Out: logs contain the route and outcome only. `project.json`, event logs, engine traffic and git see no token.
   - Fails: if a token cannot be registered for redaction, Save is refused rather than writing it.

## Tests

- `core/pi/tests/auth.rs`: every supported provider status; add, replace and remove one provider; unrelated entries kept; missing and malformed files; owner-only temporary and final files where the test OS supports it; same-folder atomic rename for save and removal; injected crash or rename failure leaving the old files whole and no token leak; no token in status or error values; and no network access.
- `core/pi/tests/gateway.rs`, using a local stand-in HTTP server: exact one `GET /models` and bearer header; OpenAI-compatible IDs; multiple gateways; create, edit, refresh and remove; atomic update of both files and rollback; unreachable server; TLS failure with checks still on; 401/403 in the gateway's words with the token redacted; wrong shape; empty list; 10,000 accepted and 10,001 refused; and no external network.
- `core/server/tests/http.rs`: list, save and remove shapes; blank token, unknown provider and missing portable engine; tokens absent from responses, the event log, debug files and `project.json`; provider operations emit no WebSocket event.
- `ui/src/api/client.test.ts`: built-in credential and all custom-gateway request and response shapes, including token omission after each request and never putting a token in a URL.
- `ui/src/state/providers.test.ts`: Signed in and Not signed in rows; model count; custom-gateway actions Save, Edit, Refresh models and Remove; HTTP/HTTPS address trimming and embedded-credential refusal; trimming and rejecting an empty token; clearing it after every outcome and on close; and no React imports.
- **By hand in a browser:** the lead agent checks the dialog's layout and focus, and that the token field is a password field the browser is not offered to save, with screenshots against the stand-in engine.

## Decisions

- 2027-01-01 [replaced] Provider and gateway sign-in was blocked while providers were configured directly in the engine. Replaced by the GitHub/Microsoft API token-paste implementation requested by the human.
- 2027-01-01 [must] Provider sign-in uses API token paste only. Grid does not start a browser OAuth flow or terminal login.
- 2027-01-01 [active] A model-provider token is accepted only by a token-paste API. Grid does not run a provider login in a terminal, browser or OAuth flow.
- 2027-01-01 [must] The token is written only to owner-only files in the portable engine's private agent folder. It is never returned by an API route, put in an event or debug log, stored in `project.json`, put in git or returned in an error.
- 2027-01-01 [active] The API reports only `signed_in`; no token-reading API or token-bearing type exists.
- 2027-01-01 [must] All package names, auth-file shapes, provider IDs and provider environment-variable names stay in `core/pi`. The server and UI use opaque provider IDs and neutral shapes.
- 2027-01-01 [must] The engine's `auth login <provider> --api-key` command was not chosen. Grid writes the documented auth-file shape directly because how the command reads a key is not documented. A key is never passed as a command-line argument, where it would be visible in the process list; this also rules out the engine's `--api-key <key>` option.
- 2027-01-01 [active] Saving or removing a token does not restart or interrupt a running card. The human restarts a card if the new state is not observed, because the re-read point of a running process is not known.
- 2027-01-01 [active] Portable-engine provider sign-ins are local to Grid's `<root>/engine/agent`; remote cards keep their own engine and provider setup.
- 2027-01-01 [active] The portable engine keeps its own settings folder. Grid now configures custom OpenAI-compatible gateways there from the page because the human's main model source is their gateway. More than one gateway may be configured.
- 2027-01-01 [active] Gateway discovery uses `core/pi`'s own HTTP client. `ureq` is chosen because it is already in the workspace lockfile, and it is built with TLS that uses the operating system certificate store; the gateway's token never goes to another package.
- 2027-01-01 [active] The engine's documented credential order is runtime API key, stored auth credential, models-file key, then environment variables. Grid uses the stored auth credential and lists every model; it performs no automatic endpoint discovery.
- 2027-01-01 [active] A custom gateway's address and model count are non-secret and may be returned. Its token stays only in the private auth file; the `models.json` shape and `openai-completions` value stay in `core/pi`.

## Open questions

- At what point, if any, does a running Pi process re-read `<agent-dir>/auth.json`? The available documentation does not say.
- Is a GitHub Copilot credential saved as an API-key entry accepted? The docs list `COPILOT_GITHUB_TOKEN`, but the kind of GitHub token that variable accepts is not known.
- Should the page provide a later "Restart local cards" action after a provider credential changes, or keep a restart instruction only?
- Does the engine read a custom provider's API key from `auth.json`? The documented credential order says it can, but the custom-endpoint example only shows `apiKey` in `models.json`. If it does not, the fallback would be a literal `apiKey` in `models.json`, making that a second secret file under the same owner-only, never-returned, never-logged, never-event, never-project and never-git rules. Do not choose this fallback yet.
- Does opening the model picker reload `models.json` for an RPC-mode engine process, or must running cards restart after create, edit or refresh?
