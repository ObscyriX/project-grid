# Task: m6-06-ui-data

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [engine-install](../flows/engine-install.md) (steps 2, 3), [provider-login](../flows/provider-login.md) (steps 2, 3), [project-chats](../flows/project-chats.md) (steps 9, 10), [ui](../flows/ui.md) (steps 12, 16, 28: the `state/` files only)
**Depends on:** nothing

Read this brief, the flow files above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

The page's data layer for the new features exists and is tested: the API client methods and types for the engine, providers, gateways and the User Chat, and the pure logic modules the views will sit on. No view is changed in this task. The view tasks (m6-07 to m6-10) use what this task exports.

## Background

The page is React and TypeScript, built by Vite. Three `[must]` boundaries in the ui flow: only `ui/src/api/` calls the server; `ui/src/state/` holds all data and logic and imports no React component; only `ui/src/chat/` imports assistant-ui. Tests are pure `.test.ts` files run by vitest in a Node environment (`ui/vite.config.ts`); there is no DOM test library and none is to be added.

## Files

Create or change only these:

- `ui/src/api/client.ts`, `ui/src/api/types.ts`: the new routes in the server-api flow (engine status, install, remove; providers list, save and remove token; gateway create, update, refresh, remove) and the User Chat changes (tail paging, message outcome, stream terminal events).
- `ui/src/state/engine.ts` (new): `engineView`, `engineNodeMessage`, `engineActions`, `engineErrorText`, `shouldPollEngine`.
- `ui/src/state/providers.ts` (new): `providerRowView`, `gatewayAddressView`, `validateGatewayAddress`, `validateTokenField`, `clearTokenAfter`.
- `ui/src/state/projectChat.ts` (new): `canStartSend`, `reduceStream`, `mergeOlderMessages`, `retryText`, `EMPTY_STATE_COPY`, `QUICK_PROMPTS`.
- `ui/src/state/devices.ts` (new): `deviceCheckView`.
- `ui/src/state/theme.ts` (new): `resolveTheme`, `loadThemeChoice`, `saveThemeChoice`.
- `ui/src/state/format.ts`: only what its tests ask for.

Do not touch:

- Any test file. The tests are written before you start; if one looks wrong, stop and say so.
- Any `.tsx` file, `ui/src/index.css`, `ui/index.html`, `ui/package.json`: the view tasks own them.
- Any flow file, anything under `core/`.

## Interface

The tests written for this task are the interface: `ui/src/api/client.test.ts`, `ui/src/state/engine.test.ts`, `providers.test.ts`, `projectChat.test.ts`, `devices.test.ts`, `theme.test.ts`, `format.test.ts`, `events.test.ts`, and `ui/src/chat/convert.test.ts`. Route paths, bodies and response shapes are in the [server-api](../flows/server-api.md) route table and the project-chats flow, steps 7 and 8.

## Rules

- Keep the page building: existing exports that views use today must keep working. Add new methods and types beside the old ones; do not rename or remove an export a `.tsx` file imports. The view tasks remove what becomes unused.
- A token or gateway token is never put in a URL, in `localStorage` or `sessionStorage`, or kept in a module-level variable.
- No produced label or message names the underlying engine product; say "engine" or "agent engine".
- `state/` modules are pure: no React import, no `fetch`, no timers. Anything that reads `localStorage` takes the storage as a parameter or guards for its absence, as `viewportStore.ts` does.
- Do not run a formatter over files outside this list.

## Out of scope

- Dialogs, panels, menus, CSS, the theme palettes.
- The server side of any route.

## Check

Run from the repo root:

```
cd ui
npm test
npm run build
```

Done means vitest reports every test file and test passed with none failed, and the build ends with `built in`.

## Your plan

- [x] `ui/src/api/types.ts`: add `EngineStatus` and `NodeStatus` for engine administration, `ProviderStatus` for built-in providers/gateways, `ProjectChatOutcome`, and optional `outcome` on `ProjectChatMessage`; keep every existing shape and export intact.
- [x] `ui/src/api/client.ts`: keep the current `createApi`, `Api`, `ApiError`, and all existing methods and request-body types intact. A search of `.tsx` imports found the only direct imports are `createApi` in `ui/src/shell/App.tsx` and type `GitAction` in `ui/src/shell/GitPanel.tsx`; those continue to work unchanged. Extend the private `request` helper to parse non-empty `202` responses while still treating `204` as `void`; extend `projectChat` with an optional `size` query so existing two-argument calls remain unchanged; and extend `sendProjectChatMessageStream` to parse named SSE events, return `outcome`, and attach `outcome` plus optional `chat` to terminal `ApiError`s. Add, without renaming anything, `engineStatus`, `installEngine`, `removeEngine`, `providers`, `saveProviderToken`, `removeProviderToken`, `createGateway`, `updateGateway`, `refreshGateway`, `removeGateway`, plus the `GatewayBody` request type.
- [x] `ui/src/state/engine.ts`: create the pure exports `engineView`, `engineNodeMessage`, `engineActions`, `engineErrorText`, and `shouldPollEngine`, using `EngineStatus` and `NodeStatus` from `ui/src/api/types.ts`; implement neutral labels, Node guidance, status-specific actions and polling, and package-name-safe errors.
- [x] `ui/src/state/providers.ts`: create the pure exports `providerRowView`, `gatewayAddressView`, `validateGatewayAddress`, `validateTokenField`, and `clearTokenAfter`, using `ProviderStatus` from `ui/src/api/types.ts`; implement saved/unsaved gateway actions, URL/token validation, and token clearing for every outcome.
- [x] `ui/src/state/projectChat.ts`: create `canStartSend`, `reduceStream`, `mergeOlderMessages`, `retryText`, `EMPTY_STATE_COPY`, `QUICK_PROMPTS`, plus the exported `ProjectChatStreamView` and `StreamRecord` types. Use `ProjectChatMessage` and `ProjectChatOutcome` from `ui/src/api/types.ts`; keep stream terminal states idempotent, merge older pages without duplicates, and use only the supported prompt wording.
- [x] `ui/src/state/devices.ts`: create the pure `deviceCheckView` export and exported `DeviceCheckState` union, using `DeviceCheck` from `ui/src/api/types.ts` for successful/failed result shapes.
- [x] `ui/src/state/theme.ts`: create `resolveTheme`, `loadThemeChoice`, `saveThemeChoice`, `THEME_KEY`, and the exported `ThemeStorage` type; this module uses no type from `ui/src/api/types.ts` and will safely handle missing, invalid, or unavailable storage.
- [x] `ui/src/state/format.ts`: retain the existing exports and adjust only `formatTokens`, `formatTokensPerSec`, or `middleTruncateModel` if the listed tests expose a failing edge case; do not broaden its scope.
- [x] Run the listed check from the repository root as `cd ui`, then `npm test`, then `npm run build`. I expect Vitest to report every discovered test file and test passed with zero failed, followed by Vite reporting the production build completed with `built in`.
- [x] Paste the real command output into this brief and complete the Handover section; do not modify any test or flow file.

Questions:

- None.

Brief/flow/test review:

- No test or flow contradiction found. The current client differs from the approved contracts in two expected task areas: it discards `202` bodies and its SSE reader looks for a JSON `type` field instead of the SSE `event:` name; those are planned fixes in `ui/src/api/client.ts`.
- `ui/src/state/events.test.ts` and `ui/src/chat/convert.test.ts` are regression coverage only; their implementation files are not in this brief's editable file list.

## Review of plan

Approved, with one correction to the `sendProjectChatMessageStream` item.

The server today sends each stream record as a single `data: {"type": "<name>", ...}` line with NO `event:` line (core/server/src/http.rs, `send_project_chat_message_stream`). The server side is changed by a later task (m6-03), which will send both an `event: <name>` line and a `"type": "<name>"` field in the JSON. The page must work before and after that task. So the reader takes the record's name from the `event:` line when there is one, and otherwise from the `type` field of the JSON data. Treat the two as the same record; never require both. A `done` record without an `outcome` field (the server before m6-03) counts as `completed`, or `stopped` when its `aborted` field is true. An `error` record without an `outcome` counts as `failed`. If a test contradicts this, stop and say which one.

Everything else as planned. Keep every existing export working; the build must stay green with the views unchanged.

## Result

```text
> ui@0.0.0 test
> vitest run

 Test Files  16 passed (16)
      Tests  198 passed (198)
   Duration  1.29s (transform 44%, import 34%, tests 14%, worker 7%)

> ui@0.0.0 build
> tsc -b && vite build

✓ 3394 modules transformed.
...
(!) Some chunks are larger than 500 kB after minification.
✓ built in 799ms
```

## Handover

Done: the API types/client additions, engine/provider/User Chat/device/theme pure state modules, compatibility with all existing `.tsx` imports, and the required tests/build.

Left: none for this brief. The next dialog/panel tasks can consume the new exports; views and CSS remain untouched.

Surprised by: the pre-m6-03 SSE contract uses only the JSON `type` field, so the client now accepts either that legacy shape or an `event:` line and fills missing terminal outcomes (`completed`/`stopped`/`failed`). Gateway validation also treats any `@` in the submitted address as credential-bearing, matching the interface test.

Follow-up: `ui/src/api/client.ts` now omits `retry` unless explicitly true for both streamed and non-streamed User Chat sends.
Follow-up result: Vitest passed 16 files / 204 tests, and the Vite build passed (`built in 924ms`).
