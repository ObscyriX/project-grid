# Task: m6-07-ui-dialogs

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [engine-install](../flows/engine-install.md) (steps 1, 9), [provider-login](../flows/provider-login.md) (step 1)
**Depends on:** m6-06-ui-data

Read this brief, the flow files above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Two new dialogs exist as self-contained components: one to download, check, remove and re-install the agent engine, and one to sign in to model providers and custom gateways by pasting a token. They are thin views over the pure modules from m6-06. A later task (m6-09) adds the Settings menu that opens them.

## Background

The page is React and TypeScript with shadcn/ui components in `ui/src/components/ui`. Logic lives in `ui/src/state/`; only `ui/src/api/` calls the server. Look at `ui/src/shell/ServerDialog.tsx` and `ui/src/shell/DevicesDialog.tsx` for how existing dialogs take the API client, load data, show errors and are opened and closed.

## Files

Create only these:

- `ui/src/shell/EngineInstallDialog.tsx`: exports `EngineInstallDialog`.
- `ui/src/shell/ProviderLoginDialog.tsx`: exports `ProviderLoginDialog`.

Do not touch:

- Any other file. In particular not `ui/src/shell/App.tsx` or `Sidebar.tsx` (m6-09 wires the dialogs in), not `ui/src/state/*`, not `ui/src/api/*`, no test file, no flow file.

## Interface

Both components take the same two props as the existing dialogs take for opening and closing, so m6-09 can mount them without reading their code:

```ts
export function EngineInstallDialog(props: { open: boolean; onOpenChange: (open: boolean) => void }): JSX.Element
export function ProviderLoginDialog(props: { open: boolean; onOpenChange: (open: boolean) => void }): JSX.Element
```

They get the API client the way `ServerDialog.tsx` gets it. If that way needs a different prop, say so in your plan before coding.

## Rules

- All decisions about what to show come from `ui/src/state/engine.ts` and `ui/src/state/providers.ts`. Do not re-implement them in the component.
- The token field is a password field with `autoComplete="off"`. Its value lives only in component state, is cleared after every outcome and when the dialog closes, and is never written to storage or logged.
- No text names the underlying engine product. Say "engine" or "agent engine".
- While an install is running the dialog polls the status, as `shouldPollEngine` says, and stops polling when it closes.
- Errors are shown inside the dialog, which stays open. Destructive actions (Remove engine, Remove sign-in, Remove gateway) ask for confirmation and say what is kept.
- Every control has a visible label or an accessible name. The dialogs work at 1024 px wide and in both a light and a dark palette: use the existing theme tokens (`bg-background`, `text-muted-foreground` and so on), no fixed colours.
- Do not run a formatter over files outside this list.

## Out of scope

- The Settings menu and any entry point.
- New logic in `state/`, new client methods.

## Check

Run from the repo root:

```
cd ui
npm test
npm run build
```

Done means vitest reports every test passed and the build ends with `built in`. The lead agent then checks the dialogs by eye with screenshots.

## Your plan

- [x] Create only `EngineInstallDialog.tsx` and `ProviderLoginDialog.tsx`; obtain the existing
      `Api` client from `useApp((state) => state.api)`, exactly like `ServerDialog.tsx`, so the
      Interface props `{ open, onOpenChange }` are sufficient and neither component needs an
      additional API prop. While busy, keep closure requests from dismissing the dialog.
- [x] Implement the engine dialog as a thin view over `engineView`, `engineNodeMessage`,
      `engineActions`, `engineErrorText` and `shouldPollEngine`: load status on open and show
      request errors inside the open dialog.
      - `missing` ("Not downloaded"): show Download engine only when Node.js is OK.
      - `installing` ("Downloading"): show no action; after an install response, poll the status
        while `shouldPollEngine(status)` is true, stopping on a terminal state, close or unmount.
      - `ready` ("Ready"): show Remove engine and, when Node.js is OK, Re-install engine.
      - `outdated` ("Update available"): show Remove engine and, when Node.js is OK,
        Re-install engine.
      - `failed` ("Download failed"): show Download engine only when Node.js is OK.
      Always show the installed version when present and the state module's Node.js message.
- [x] Make Remove engine use a nested confirmation dialog. Its title will be "Remove agent engine?"
      and its explanation will say removal affects local cards and does not install or remove
      anything on another device; the portable runtime is removed, but provider sign-ins are kept,
      and the engine can be downloaded again. Cancel leaves it unchanged; confirm calls
      `removeEngine`, reloads status and keeps failures in the main dialog.
- [x] Implement provider loading on open and render separate "Providers" and "Custom gateways"
      sections. Built-ins use `providerRowView` for status and actions: not signed in gets Save,
      while signed in gets Replace and Remove. A signed-in row's paste field supports Replace;
      Save/Replace is enabled only for a trimmed non-empty token. Custom gateways show their
      trimmed address and model count plus Edit, Refresh models and Remove from the state module.
      Call `engineStatus()` on open, show a download-engine instruction when it is not ready and
      disable Save, Replace and the gateway form while still showing provider results.
- [x] Implement the gateway form with visible Display name, Base address and Token password fields
      (`autoComplete="off"`). Name must be non-empty after trimming; address must pass
      `validateGatewayAddress`; token must pass `validateTokenField`. Create calls `createGateway`,
      Edit pre-fills name/address and calls `updateGateway` with a newly required token. Refresh
      calls `refreshGateway` without replacing the stored token. Use the state module's
      `clearTokenAfter` after every success, every failure and on close; reset/cancel the edit form
      without retaining a token. Failures stay in the open dialog and tokens are never persisted
      or logged.
- [x] Confirm destructive provider operations with nested dialogs. "Remove sign-in for <name>?"
      says that only that saved sign-in is removed, other sign-ins are kept, and a running card
      may need to restart. "Remove gateway <name>?" says that gateway's model configuration and
      sign-in are removed, the agent engine and other providers/gateways are kept, and a running
      card may need to restart. Reload provider status after successful saves/removals/refreshes.
- [x] Use only existing shadcn/ui components: `Dialog` (content, header, title, description and
      footer), `Button`, `Input`, `Label`, `Alert`/`AlertDescription`/`AlertTitle`, `Badge` and
      `Separator`, all with theme tokens and responsive spacing; use `lucide-react` only for
      action/loading icons. Cover 1024 px layouts without fixed colours.
- [x] Run `cd ui`, `npm test`, then `npm run build`; paste the real output into `## Result`.
      Afterwards complete the handover without changing tests, flow files or any file beyond the
      two new components and this brief.

Questions:

- None about the Interface: the existing dialogs use the app-state `api`, and the two stated props
  are enough.
- Is a gateway edit allowed to proceed only with a new token, as the required `GatewayBody.token`
  suggests? The plan assumes yes and leaves it blank until entered.
- For a missing-engine provider state, may the dialog identify the 409 from `providers()` as the
  prerequisite condition rather than making a separate `engineStatus()` request? The plan assumes
  yes to avoid redundant requests and reuses the returned safe message.

Looks wrong:

- Nothing in the brief or linked flow steps conflicts with the implemented state contracts or
  available client methods. The task correctly creates no test file and expects the existing
  `ui/src/state` tests plus the production build to validate this UI-only task.

## Review of plan

Approved. Answers to the two questions:

1. Yes. Editing a gateway needs the token entered again. The edit route takes `{"name","address","token"}` and replaces the credential (server-api route table; provider-login step 9), and the page never holds a saved token, so it cannot send the old one. The edit form says so in one short line, for example "Enter the token again to save changes."

2. No. Do not infer a missing engine from an error of `providers()`: `GET /api/providers` documents no 409. Call `engineStatus()` when the dialog opens and use its state to decide whether saving is possible. When the engine is not ready, show a line telling the human to download the agent engine first and disable Save, Replace and the gateway form. Still show whatever `providers()` returns. If a save returns 409 anyway, show the server's error text in the dialog.

Also: keep both files near the size of the existing dialogs; if one grows well past about 400 lines, split a private sub-component inside the same file rather than adding a new file.

## Result

```text
> ui@0.0.0 test
> vitest run

 Test Files  16 passed (16)
      Tests  198 passed (198)
   Start at  17:15:18
   Duration  1.48s (transform 45%, import 31%, tests 16%, worker 7%)
```

```text
> ui@0.0.0 build
> tsc -b && vite build

[plugin builtin:vite-reporter]
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions.codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 969ms
```

```text
npx oxlint src/shell/EngineInstallDialog.tsx src/shell/ProviderLoginDialog.tsx
```

Oxlint exited successfully with no findings.

## Handover

Done:

- Added `EngineInstallDialog.tsx` (247 lines) with status-derived actions, install polling,
  Node.js status, safe errors and a sign-in-preserving removal confirmation.
- Added `ProviderLoginDialog.tsx` (541 lines) with private row components for built-in providers
  and gateways, engine readiness gating, gateway validation/create/edit/refresh/remove, password
  fields cleared after success/failure/close, and all destructive confirmations.
- No state, API, test or flow files changed. Vitest, the production build and oxlint all pass.

Left:

- The lead agent must check both dialogs by eye with screenshots.
- `m6-09` must mount the exports from the Settings UI.

Surprised:

- The approved correction was important: `providers()` has no documented missing-engine 409, so
  the provider dialog makes its own `engineStatus()` request and still displays provider results
  independently.

For a mount in another file under `ui/src/shell/`:

```ts
import { EngineInstallDialog } from './EngineInstallDialog'
import { ProviderLoginDialog } from './ProviderLoginDialog'
```

Both take exactly:

```tsx
<EngineInstallDialog open={engineOpen} onOpenChange={setEngineOpen} />
<ProviderLoginDialog open={providersOpen} onOpenChange={setProvidersOpen} />
```
