# Task: m4-02-ui-views

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [ui](../flows/ui.md)
**Depends on:** It compiles against the data layer's stubs today. The page only runs once m4-01-ui-data is done.

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Implement everything the human sees, steps 1 and 5 to 10 of the flow file: the app shell and theme, the project sidebar and dialogs, the card board with compact and expanded cards, the chat built on the assistant-ui thread, the plan, activity and scripts sub-cards, the system-prompt and model popups, and the git panel.

## Background

The project is a web app that runs AI agent sessions as cards: each card is one agent with its own chat, and a lead card can hand tasks to worker cards. A Rust server (`core/server`) offers an HTTP and WebSocket API, described in `context/flows/server-api.md`, and serves this UI's build output. The UI is in `ui/`: React 19, TypeScript 7, Vite 8, Tailwind 4, shadcn/ui components in `ui/src/components/ui`, the assistant-ui chat thread in `ui/src/components/assistant-ui`, and zustand for state. The JSON shapes are in `ui/src/api/types.ts`.

Node.js is installed but is not on this shell's PATH. Start every command with:

```
$env:Path = 'C:\Program Files\nodejs;' + $env:Path; Set-Location C:\Users\shuklava\Desktop\prWorkspace\project-aic\ui
```

## Files

Create these (the folders exist):

- `ui/src/main.tsx`, `ui/src/App.tsx` (re-export from `shell/App.tsx`), `ui/src/shell/App.tsx`, `ui/src/index.css` (keep its imports; set the theme variables).
- `ui/src/shell/Sidebar.tsx`, `ProjectDialog.tsx`, `SettingsDialog.tsx`, `GitPanel.tsx`.
- `ui/src/cards/Board.tsx`, `Card.tsx`, `PlanPanel.tsx`, `ActivityPanel.tsx`, `ScriptsPanel.tsx`.
- `ui/src/chat/CardChat.tsx` and `ui/src/chat/convert.ts` (a stub that throws; implement `toThreadMessages`).
- `ui/src/dialogs/PromptDialog.tsx`, `ModelDialog.tsx`.

You may add small helper files in those folders.

Do not touch:

- `ui/src/api` and `ui/src/state`: the other UI task. Use them through their exported names: `Api` and `createApi` from `api/client`, `useApp` from `state/store`, `CardView` and `ChatItem` from `state/events`, `groupProjects` from `state/groups`.
- `ui/src/components/ui`: generated shadcn components. Use them; do not rewrite them.
- `ui/src/components/assistant-ui`: the generated chat thread. Prefer wrapping it. If a change inside it cannot be avoided, keep it small and list it in Handover.
- `ui/package.json`, `ui/vite.config.ts`, the `tsconfig` files, `ui/components.json`. If you need a package that is not installed, name it in your plan; do not install it yourself.
- Any `*.test.ts` file. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Anything outside `ui/`.

## Interface

The stub files hold it: exported names, types and signatures. Keep them as they are, because the tests and the other UI task are compiled against them. Anything not exported is yours to choose.

## Rules

- **Use what is installed before writing your own.** shadcn components available: alert, avatar, badge, button, card, collapsible, command, dialog, dropdown-menu, input, input-group, label, popover, scroll-area, select, separator, skeleton, sonner, switch, tabs, textarea, tooltip. Icons come from `lucide-react`.
- **Chat:** only `ui/src/chat` imports `@assistant-ui/react`. Use its external-store runtime (`useExternalStoreRuntime` with `AssistantRuntimeProvider`) so the zustand store stays the source of truth: `messages` from `toThreadMessages(view.items)`, `isRunning` from the view, `onNew` calling `api.sendMessage`, `onCancel` calling `api.abortCard`. Draw it with the `Thread` component from `@/components/assistant-ui/elements/thread.aui`. Read the types in `node_modules/@assistant-ui/react` for the exact shapes; do not guess them.
- **`toThreadMessages`** is pure and is fixed by `ui/src/chat/convert.test.ts`. A message's ID is the ID of the first chat item in it.
- **Theme:** dark by default (`index.html` already has `class="dark"`). Set the shadcn variables under `.dark` in `index.css` to the Copilot agent window's colours: background `#121314`, card and popover `#191a1b`, input `#202122`, foreground `#bfbfbf`, muted foreground `#8c8c8c`, primary `#297aa0` with `#ffffff` text, border `#242526`, input border `#333536`, ring `#3994bc`, links `#48a0c7`. The sidebar uses the background colour.
- **Token:** read `token` from the page address, store it in `sessionStorage` under `aic.token`, and remove it from the address bar with `history.replaceState`. Create the client with `createApi({ base: '', token })`.
- **After any change** made through the API (a card added, a model set, a project renamed), call `useApp.getState().refreshDetail()` so the page shows it.
- **Errors** from the API (`ApiError`) are shown where the human acted: inside the dialog, or as a `sonner` toast for a button on a card. Nothing fails silently.
- **Layout:** sidebar on the left (about 260 px), board on the right. Top-level cards in a row; each one's workers in a row beneath it, joined by a simple line. One card is expanded at a time; the expanded card is wide enough for a chat (about 720 px) with its sub-cards beside or below it.
- **Compact card:** name, the model's short name with the full one in a tooltip, a state badge (stopped, idle, running, failed), what it is doing, and cost and tokens. A card created by a lead is marked.
- **Read-only text** such as the full system prompt or a tool's output goes in a scroll area with a monospace font.
- Keep components small: one file per component named in the flow file, with helpers beside it.
- TypeScript is strict here, with `erasableSyntaxOnly` and `verbatimModuleSyntax`: no enums, no constructor parameter properties, and `import type` for types.
- Do not run a formatter or linter that rewrites files outside this brief.
- Another task is editing other files under `ui/src` at the same time. A type error in a file that is not yours is not yours to fix: wait a minute and try again.

## Out of scope

- Dragging cards, drawing connections, a light theme, editing notes or plans.

## Check

```
npm test -- src/chat
npm run build
```

Done means every command above succeeds.

## Your plan

- [x] Implement `ui/src/main.tsx`, `ui/src/App.tsx`, `ui/src/shell/App.tsx`: keep the dark document shell, read `?token=`, save it in `sessionStorage` as `aic.token`, replace the address, create `createApi({ base: '', token })`, initialize `useApp`, and render token/setup, loading, retry/banner and connected states; mount the sidebar, board and git panel plus `sonner`'s `Toaster`. `App.tsx` will only re-export the shell. Use shadcn `Alert`, `Button`, `Skeleton` and `TooltipProvider`.
- [x] Implement the theme in `ui/src/index.css`: preserve the imports and set the `.dark` variables to background `#121314`, card/popover `#191a1b`, foreground variants `#bfbfbf`, muted foreground `#8c8c8c`, primary `#297aa0` with white text, border `#242526`, input/background `#202122`, ring `#3994bc`, and a link token `#48a0c7`; keep the sidebar `#121314` and provide a distinct `#333536` input-border token for generated `border-input`/form classes.
- [x] Implement `ui/src/shell/Sidebar.tsx`: render `groupProjects` output with project running badges and project switching, new/settings entry points, and an about-260px left rail. Use shadcn `Collapsible`, `Button`, `Badge`, `Separator` and `Tooltip`.
- [x] Implement `ui/src/shell/ProjectDialog.tsx`: add the three project flows (new, local folder, git URL), typed or server-listed local paths, inline `ApiError` text, and refresh-detail/list behavior after successful mutations. Use shadcn `Dialog`, `Tabs`, `Input`, `Label`, `Switch`, `Button`, `ScrollArea`, `Alert` and `Command` for folder browsing.
- [x] Implement `ui/src/shell/SettingsDialog.tsx`: edit the open project fields, limits (with `api.recommendedLimits()`), remote and lead-card permission; preserve focus and keep the dialog open with inline `ApiError` failures; refresh detail after save. Use shadcn `Dialog`, `Input`, `Label`, `Switch`, `Button` and `Alert`.
- [x] Implement `ui/src/shell/GitPanel.tsx`: load and display repository/branch/remote/changes/ahead/behind, gate unavailable actions with explanations, collect commit messages, and refresh detail after init/commit/push/fetch/pull. Use shadcn `Card`, `Badge`, `Button`, `Dialog`, `Input`, `Alert`, `ScrollArea` and `Tooltip`; report action errors with `toast`.
- [x] Implement `ui/src/cards/Board.tsx`: read `detail`, statuses and the single `expanded` id from `useApp`, lay top-level cards in a row with each parent's workers beneath and simple connectors, and provide add-card entry with name/optional parent. Use shadcn `Button`, `Dialog`, `Input`, `Label`, `Select` and `Alert`.
- [x] Implement `ui/src/cards/Card.tsx`: render compact/expanded cards and failed state; show model short/full name, state, action, cost/tokens and lead-created mark. Wire start/stop/prompt/model/remove controls, `refreshDetail()` after mutations, and toast API failures. Use shadcn `Card`, `Badge`, `Button`, `Tooltip`, `DropdownMenu`, `Alert` and `Dialog`.
- [x] Implement `ui/src/chat/convert.ts`: pure conversion with one message per user/system split and one assistant run between; set the assistant/user/system message ID to the first `ChatItem` ID, and convert a tool into `{ type: "tool-call", toolCallId, toolName, args, argsText, result?, isError? }`, where `args` is a JSON object (`argsText` is its serialized fallback), running calls omit `result`, failed calls set `isError: true`, and streaming assistant messages use a running `status`.
- [x] Implement `ui/src/chat/CardChat.tsx`: read the card's `CardView` from `useApp`, build `ThreadMessageLike[]` through `toThreadMessages(view.items)`, and create the installed assistant-ui runtime with `useExternalStoreRuntime<ThreadMessageLike>({ ... })` and the required `ExternalStoreAdapter` fields `messages`, `isRunning`, `convertMessage: message => message`, `onNew`, and `onCancel`. `onNew` receives an `AppendMessage`: join its user text parts and call `api.sendMessage`; `onCancel` calls `api.abortCard`; then render `<AssistantRuntimeProvider runtime={runtime}><Thread /></AssistantRuntimeProvider>` from `@assistant-ui/react` and the generated `Thread` prop shape (`components?`, `autoFocus?`). No shadcn component is needed here beyond the generated `Thread`.
- [x] Implement `ui/src/cards/PlanPanel.tsx`: render the card plan and assignment statuses, last-change time and hide control in an attached panel. Use shadcn `Card`, `Collapsible`, `Badge` and `Button`.
- [x] Implement `ui/src/cards/ActivityPanel.tsx`: render tool calls newest-first with arguments/output in monospace scroll areas, running/error state and an abort button that toasts failures. Use shadcn `Card`, `Collapsible`, `Badge`, `Button` and `ScrollArea`.
- [x] Implement `ui/src/cards/ScriptsPanel.tsx`: render available scripts with descriptions and shared badges, hidden when empty, with a hide control. Use shadcn `Card`, `Collapsible`, `Badge` and `Button`.
- [x] Implement `ui/src/dialogs/PromptDialog.tsx`: load/edit the card prompt, toggle replace-vs-add through the existing card patch, and show the full system prompt read-only in a monospace `ScrollArea`; retain inline errors and refresh detail after both saves. Use shadcn `Dialog`, `Label`, `Textarea`, `Switch`, `Button`, `ScrollArea` and `Alert`.
- [x] Implement `ui/src/dialogs/ModelDialog.tsx`: load the card's models, search by full/name/id/provider, show the model-switch cost warning, and set the selected model then refresh detail. Use shadcn `Dialog`, `Command`, `Input`, `Button`, `ScrollArea`, `Badge` and `Alert`.
- [x] Run exactly `npm test -- src/chat` and `npm run build` from `ui` (using the required Node `PATH` prefix), paste their real output into `Result`, and record remaining/surprising work in `Handover`.

### Questions

- nothing

### Looks wrong

- The brief says the target files are stubs that preserve exported names/types/signatures, but only `ui/src/chat/convert.ts` is currently a stub. `ui/src/shell/`, `ui/src/cards/` and `ui/src/dialogs/` contain no target files, while `ui/src/App.tsx` is an implementation rather than a re-export stub, so there is no existing component API to preserve for those files.
- The generated inputs/textareas/selects use the same `--input` token for the border and a 30% dark background. The brief simultaneously asks that input be `#202122` and its border `#333536`; the plan therefore needs a separate input-border token/class override rather than only replacing `.dark`'s existing `--input`.
- The installed assistant-ui `ExternalStoreAdapter<ThreadMessageLike>` requires `convertMessage`; the brief's shorthand "`messages` plus callbacks" is incomplete. `AppendMessage` also does not provide a direct text field, so `onNew` must extract text parts from its `content`.

## Review of plan

Approved, 2026-12-19. On what looked wrong:

- **Component files do not exist yet:** correct, you create them. Only `chat/convert.ts` is a stub.
- **`--input` is both border and background in the generated components:** set `--input` to the border colour `#333536` and accept the background the components derive from it. Do not edit the generated components for this.
- **`convertMessage` and `AppendMessage`:** your reading of the installed types is right; use the identity function and join the text parts.

Notes to follow while coding:

- **Memoise** the thread messages on `view.items` so the runtime is not handed a new array on every render.
- **Where a card's numbers come from:** state and running from `views[card]`; action, cost and tokens from `detail.status[card]`, which the store keeps current. Fall back to `detail.status[card].state` while a view is still loading.
- **Assignments on the plan sub-card:** a lead shows `views[card].assignments`; a worker shows the entries of `detail.assignments` whose `worker` is that card.
- **Scripts** are loaded with `api.scripts` when a card is expanded.
- **Empty states:** no projects yet shows a short welcome with the new-project button; a project is never without a card, but handle it without crashing.
- **Git panel** opens from a button in the board's header, as a dialog.
- **Model popup:** listing models starts the card's agent on the server; say so in one line in the popup.
- **Removing a card and stopping an agent** ask for confirmation first.

## Result

```text
> ui@0.0.0 test
> vitest run src/chat

 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-aic/ui

 Test Files  1 passed (1)
      Tests  6 passed (6)
   Start at  12:31:50
   Duration  573ms (transform 61%, import 23%, tests 8%, worker 8%)
```

```text
> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3373 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                                                0.40 kB │ gzip:   0.26 kB
dist/assets/geist-cyrillic-ext-wght-normal-DjL33-gN.woff2      7.42 kB
dist/assets/geist-vietnamese-wght-normal-6IgcOCM7.woff2        8.00 kB
dist/assets/geist-cyrillic-wght-normal-BEAKL7Jp.woff2         15.08 kB
dist/assets/geist-latin-ext-wght-normal-DC-KSUi6.woff2        16.51 kB
dist/assets/geist-latin-wght-normal-BgDaEnEv.woff2            29.40 kB
dist/assets/index-C0hRzjst.css                               134.60 kB │ gzip:  20.99 kB
dist/assets/index-VJTCOYh0.js                              1,162.01 kB │ gzip: 347.72 kB

[plugin builtin:vite-reporter]
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions.codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 993ms
```

## Handover

Done: implemented the complete UI flow for steps 1 and 5 to 10: token/session startup, dark theme, project sidebar/dialogs/settings, fixed card/worker layout, card actions, assistant-ui external-store chat and conversion, plan/activity/scripts panels, prompt/model dialogs, and the git dialog. The external-store adapter uses identity `convertMessage`, memoised `ThreadMessageLike[]`, and tool-call parts with serialized args/result/error state. All errors stay in their dialog or use a sonner toast.

Left: none.

No files under `ui/src/components` were changed. `main.tsx`, `index.html`, package/config files, and tests were unchanged.

Surprise: the approved installed assistant-ui version requires a `convertMessage` callback for `ThreadMessageLike` stores and receives `AppendMessage.content`, not a plain text property.

Browser checks to try first:
1. Open the server URL with its token and confirm the token disappears from the address and survives a reload.
2. Create/open a project, then add, expand, start, message and stop/remove a card.
3. Check tool calls, plan/assignments and scripts in an expanded worker card.
4. Save project settings, prompt/model choices, and all git operations, including each disabled-state explanation.

## Follow-up 1 (lead agent, 2026-12-19)

Found by using the built page in a browser against the server running the fake Pi. Most of it works: the grouped sidebar, opening a project, live updates, sending from the chat, Markdown in replies, the plan and scripts sub-cards with assignments, the system-prompt popup, adding a card, and the git dialog's disabled buttons. These need fixing:

1. **Start and stop buttons.** A card whose state is `idle` still shows "Start". Show Start only when the state is `stopped` or `failed`. When it is `idle` or `running`, show "Stop agent" (which asks for confirmation); when it is `running`, also show "Stop run", which calls `api.abortCard` without asking.
2. **The plan before the first run.** The plan sub-card appears only after a `plan` event, so a card that has a plan file but has not run since the page loaded shows none. When a card is expanded and its view has no plan, load it once with `api.plan` and show it; a later `plan` event in the view wins.
3. **The remove dialog's wording is wrong.** It says the logged events will be removed. They are not: the card leaves the project and its files and chat stay on disk, so a card added later under the same name picks them up. Say that. The server now refuses (409) to remove a project's only card or a card that has workers; show that error like any other.
4. **Readability.** Several of your files hold whole components on a few very long lines (some over 230 characters). Reflow your own files so no line is longer than 120 characters and each JSX element with children starts on its own line. Behaviour must not change.
5. **Sidebar buttons are rebuilt** whenever the project list reloads (their page elements are replaced, not updated). Give the list items stable `key`s (the project ID, the group name) and do not define components inside other components.

Change only the files your brief lists. Check, as before: `npm test -- src/chat` and `npm run build`.

### Result of follow-up 1

```text
> ui@0.0.0 test
> vitest run src/chat


 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-aic/ui


 Test Files  1 passed (1)
      Tests  6 passed (6)
   Start at  12:48:02
   Duration  498ms (import 35%, transform 34%, worker 15%, tests 15%)
```

```text
> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3373 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                                                0.40 kB │ gzip:   0.26 kB
dist/assets/geist-cyrillic-ext-wght-normal-DjL33-gN.woff2      7.42 kB
dist/assets/geist-vietnamese-wght-normal-6IgcOCM7.woff2        8.00 kB
dist/assets/geist-cyrillic-wght-normal-BEAKL7Jp.woff2         15.08 kB
dist/assets/geist-latin-ext-wght-normal-DC-KSUi6.woff2        16.51 kB
dist/assets/geist-latin-wght-normal-BgDaEnEv.woff2            29.40 kB
dist/assets/index-C0hRzjst.css                               134.60 kB │ gzip:  20.99 kB
dist/assets/index-DlzNEY8y.js                              1,162.71 kB │ gzip: 347.91 kB

[plugin builtin:vite-reporter] 
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions/codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 961ms
```

## Follow-up 2 (lead agent, 2026-12-19)

A second look in the browser confirmed follow-up 1: the plan shows before a first run, and Git "Init" works. Three things about appearance remain:

1. **Scrollbars and native controls are light on the dark page.** Set `color-scheme: dark` for the dark theme in `ui/src/index.css` so the browser draws them dark.
2. **"Reconnecting…" flashes when the page first loads.** Show it only after the live stream has been connected once and has dropped, not before the first connection.
3. **The page scrolls sideways.** At ordinary window widths (1280 px and up) nothing should make the whole page wider than the window. The board area may scroll inside itself when a project has many cards; the sidebar and header stay put. An expanded card takes the width available, up to about 900 px.

Change only the files your brief lists. Check: `npm test -- src/chat` and `npm run build`.

### Result of follow-up 2

```text
> ui@0.0.0 test
> vitest run src/chat


 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-aic/ui


 Test Files  1 passed (1)
      Tests  6 passed (6)
   Start at  12:54:22
   Duration  432ms (import 38%, transform 34%, tests 15%, worker 11%)
```

```text
> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3373 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                                                0.40 kB │ gzip:   0.27 kB
dist/assets/geist-cyrillic-ext-wght-normal-DjL33-gN.woff2      7.42 kB
dist/assets/geist-vietnamese-wght-normal-6IgcOCM7.woff2        8.00 kB
dist/assets/geist-cyrillic-wght-normal-BEAKL7Jp.woff2         15.08 kB
dist/assets/geist-latin-ext-wght-normal-DC-KSUi6.woff2        16.51 kB
dist/assets/geist-latin-wght-normal-BgDaEnEv.woff2            29.40 kB
dist/assets/index-Chutuh5O.css                               134.78 kB │ gzip:  21.06 kB
dist/assets/index-D3jNAEnZ.js                              1,162.87 kB │ gzip: 347.97 kB

[plugin builtin:vite-reporter] 
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions/codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 888ms
```

## Follow-up 3 (lead agent, 2026-12-19)

The human asked for three additions to the page. The flow file has new steps 11, 12 and 13; read them. The API methods you need are being added to `ui/src/api/client.ts` by the other UI task right now (`serverInfo`, `setLan`, `setDevice`, `removeDevice`, `checkDevice`; `NewCard.device`); their signatures are already in the `Api` interface.

1. **Network access** — new file `ui/src/shell/ServerDialog.tsx`, opened by a "Network" button at the foot of the sidebar. One switch, the warning always visible, and with the switch on a list of the addresses from `api.serverInfo()` each shown as `<address>/?token=<token>` with a copy button. The token is the one this page uses (`sessionStorage` key `aic.token`). Switching on asks for confirmation; switching off does not. Use shadcn `Dialog`, `Switch`, `Alert`, `Button`, `Input` (read-only).
2. **Devices** — new file `ui/src/shell/DevicesDialog.tsx`, opened by a "Devices" button beside the project settings. "This machine" first, then `detail.project.devices`. Each row: name, host, system, a Test button (`api.checkDevice`; show the engine line on success, the error text otherwise, and a spinner while it runs) and, for other machines, Remove. A form adds a machine: name, SSH host, system (`Select`: Linux or Windows), optional engine command (space-separated, sent as a list; empty sends none). After any change call `refreshDetail()`. Include the one-line explanation from the flow file.
3. **Card settings** — new file `ui/src/dialogs/CardSettingsDialog.tsx`, opened by "Settings" in the card's menu: name, device (`Select`: This machine plus the project's devices), working folder, tools (comma-separated; empty sends `null`). Save with `api.updateCard`. When the device changes and the card's agent is running, say that the agent will be stopped. Add the device `Select` to the add-card form in `Board.tsx` as well, sending `device` only when it is not This machine. On a card whose device is not `local`, show the device's ID as a small badge.

Errors go where the human acted, as before. Keep lines under 120 characters. Change only the files your brief lists plus these three new ones. Check: `npm test -- src/chat` and `npm run build`. If the build fails only because `createApi` lacks the new methods, the other task is not finished: wait two minutes and try again, up to five times.

### Result of follow-up 3

```text
> ui@0.0.0 test
> vitest run


 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-aic/ui


 Test Files  4 passed (4)
      Tests  38 passed (38)
   Start at  13:30:16
   Duration  740ms (tests 38%, import 30%, transform 19%, worker 12%, environment 1%)
```

```text
> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3376 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                                                0.40 kB │ gzip:   0.26 kB
dist/assets/geist-cyrillic-ext-wght-normal-DjL33-gN.woff2      7.42 kB
dist/assets/geist-vietnamese-wght-normal-6IgcOCM7.woff2        8.00 kB
dist/assets/geist-cyrillic-wght-normal-BEAKL7Jp.woff2         15.08 kB
dist/assets/geist-latin-ext-wght-normal-DC-KSUi6.woff2        16.51 kB
dist/assets/geist-latin-wght-normal-BgDaEnEv.woff2            29.40 kB
dist/assets/index-BJ-1UbEG.css                               134.93 kB │ gzip:  21.10 kB
dist/assets/index-qFj-C2tq.js                              1,175.10 kB │ gzip: 350.82 kB

[plugin builtin:vite-reporter] 
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions/codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 1.52s
```

## Follow-up 4 (lead agent, 2026-12-19)

Found by using the three new dialogs in a browser. They work; these are wording faults.

1. `DevicesDialog.tsx`: the row for this machine reads "This device · Win32". "Win32" is the system of the browser, which is the wrong machine whenever the page is opened from somewhere else. Show "Where the core runs" and nothing about the system.
2. `DevicesDialog.tsx`: a name such as "my box" is refused with only "invalid device ID". Put a line under the Name field: "Letters, digits, - and _ only." Keep the Add button disabled while the name has any other character, so the request is not sent.
3. `ServerDialog.tsx`: the confirmation says "Other devices on the network will be able to use the page token and the agents." Change it to "Other devices on this network will be able to open the page with the access token and use the agents."

Check: `npm test` and `npm run build`.

### Result of follow-up 4

```text
> ui@0.0.0 test
> vitest run


 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-aic/ui


 Test Files  4 passed (4)
      Tests  38 passed (38)
   Start at  13:40:07
   Duration  845ms (tests 39%, import 29%, transform 21%, worker 11%, environment 1%)
```

```text
> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3376 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                                                0.40 kB │ gzip:   0.27 kB
dist/assets/geist-cyrillic-ext-wght-normal-DjL33-gN.woff2      7.42 kB
dist/assets/geist-vietnamese-wght-normal-6IgcOCM7.woff2        8.00 kB
dist/assets/geist-cyrillic-wght-normal-BEAKL7Jp.woff2         15.08 kB
dist/assets/geist-latin-ext-wght-normal-DC-KSUi6.woff2        16.51 kB
dist/assets/geist-latin-wght-normal-BgDaEnEv.woff2            29.40 kB
dist/assets/index-BJ-1UbEG.css                               134.93 kB │ gzip:  21.10 kB
dist/assets/index-cU85LMUP.js                              1,175.24 kB │ gzip: 350.87 kB

[plugin builtin:vite-reporter] 
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions/codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 1.39s
```

## Follow-up 5 (lead agent, 2026-12-19)

The human used the tool with a real model gateway: 479 models, several of which answer 404 or 405, and one that took 50 seconds to send its first word. The page showed nothing when a model call failed, nothing while it waited, and a model list that could not be used. Read steps 14 to 17 of the flow file; they are the specification. The data and logic are done by the other UI task and are tested: use them, do not re-derive them.

What you can import (all from `ui/src/state`):

- `events.ts`: `ChatItem` now has kind `error` and notices have `level` (`info` or `warning`); `CardView` has `waiting`, `run_started_ms`, `last_error`; `lastUserText(view)`.
- `elapsed.ts`: `formatElapsed(ms)`, `WAIT_WARNING_MS`.
- `models.ts`: `groupModels`, `filterModels`, `describeModel`, `modelLabel`, `findModel`.
- `modelPrefs.ts` through the store: `useApp.getState().modelPrefs` with `recent`, `noteUsed`, `favorites`, `toggleFavorite`, `failures`. The store itself records failures; you call `noteUsed(key)` when a model is chosen and saved.
- `CardStatus` (from the API) has `last_error` and `last_reply`.

**A. The chat (steps 14 and 15)** — `ui/src/chat/convert.ts`, `ui/src/chat/CardChat.tsx`, new `ui/src/chat/ChatRows.tsx`.

1. `toThreadMessages`: a notice becomes a system message with `metadata: { custom: { kind: 'notice', level } }`, a failure one with `metadata: { custom: { kind: 'error' } }`. `convert.test.ts` has a new test for this.
2. Draw a failure as a destructive `Alert` with the text exactly as given, and on the newest one two buttons: "Change model" and "Retry". Retry sends `lastUserText(view)` again with `api.sendMessage`; it is disabled while `view.running`, and absent when there is no earlier message. `CardChat` takes a new prop `onChangeModel: () => void`; `Card.tsx` passes one that opens its `ModelDialog`.
3. Draw a `warning` notice with a warning icon and colour, and an `info` notice as the quiet line it is today.
4. While `view.waiting`, show a row at the end of the thread: a muted pulse, `Waiting for the model… ` and `formatElapsed(now - view.run_started_ms)`, updated each second, and a "Stop" button that calls `api.abortCard`. Once the wait passes `WAIT_WARNING_MS` add `Still waiting. The model may be slow or stuck.` Clear the timer when the row goes away.
5. The generated thread decides how a system message looks. Prefer giving it your own component for system messages; if a change inside `ui/src/components/assistant-ui` cannot be avoided, keep it small and list it in the result. The waiting row may sit between the messages and the message box if it cannot be placed inside the thread.

**B. The card (step 16)** — `ui/src/cards/Card.tsx`.

1. Take the model out of the header. Show `modelLabel(card.model)` at the bottom right of the card: a second line of the footer, right-aligned, truncated from the left side of the available width with the full saved value in a tooltip, and a click opens the model picker (stop the click from expanding the card).
2. The collapsed card's line: `status.action`, else the last model error (`view.last_error ?? status.last_error`) in the destructive colour, else the first line of `status.last_reply`, else `Ready`.
3. When the state is `idle` and there is a last model error, show a small destructive badge `model error` beside the state badge.
4. Stop controls: in the footer, show "Stop run" (labelled, calls `abortCard`) only while the state is `running`, and Start only when `stopped` or `failed`. Remove the square "Stop agent" icon from the footer; add "Stop agent" to the card's menu, shown when the state is `idle` or `running`, keeping its confirmation.

**C. The model picker (step 17)** — `ui/src/dialogs/ModelDialog.tsx`.

1. Search box, a "Free only" switch, and a count: `37 of 479 models`. Filter with `filterModels`; group what is left with `groupModels`.
2. Sections in this order: Favourites and Recent (only when they have entries that are in the list), then one collapsible section per group, with the group's label and how many it holds. With a search typed, every group is open; without one, groups start closed except the one holding the card's current model.
3. A row: the entry's `name` once (not the full path twice), a badge with `upstream`, a `free` badge when `free`, a star button that toggles the favourite, and a tick on the selected row. A row whose key is in `modelPrefs.failures()` shows the failure text under the name in the destructive colour. The full key is the row's tooltip.
4. When `findModel(models, card.model)` is null and the card has a saved model, show a warning banner: `This card's model is no longer in the list: <the saved value>`. "Use model" is disabled until a row is chosen, and choosing always means a model from the list, so the old silent return cannot happen.
5. After a successful save call `modelPrefs.noteUsed(key)`.
6. With 479 rows the list must stay quick: do not render the rows of a closed group.

Errors go where the human acted, as before. Keep lines under 120 characters. Change only the files named here. Check: `npm test` (81 tests) and `npm run build`. If `npm test` fails only in `src/state` or `src/api`, the other UI task is not finished: wait two minutes and run again, up to five times.

### Result of follow-up 5

```text
> ui@0.0.0 test
> vitest run


 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-aic/ui


 Test Files  7 passed (7)
      Tests  81 passed (81)
   Start at  15:44:00
   Duration  1.16s (tests 31%, import 30%, transform 28%, worker 11%, environment 1%)
```

```text
> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3380 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                                                0.40 kB │ gzip:   0.27 kB
dist/assets/geist-cyrillic-ext-wght-normal-DjL33-gN.woff2      7.42 kB
dist/assets/geist-vietnamese-wght-normal-6IgcOCM7.woff2        8.00 kB
dist/assets/geist-cyrillic-wght-normal-BEAKL7Jp.woff2         15.08 kB
dist/assets/geist-latin-ext-wght-normal-DC-KSUi6.woff2        16.51 kB
dist/assets/geist-latin-wght-normal-BgDaEnEv.woff2            29.40 kB
dist/assets/index-BJFSWenv.css                               135.40 kB │ gzip:  21.17 kB
dist/assets/index-DKMwEZF7.js                              1,182.02 kB │ gzip: 353.39 kB

[plugin builtin:vite-reporter]
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions/codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 899ms
```

Changes under `ui/src/components/assistant-ui`:

- `ui/src/components/assistant-ui/elements/thread.aui.tsx`: added optional
  `SystemMessage` and `BeforeComposer` component slots and used them for system rows and
  the waiting-for-model row. Existing generated behaviour remains the default.

## Follow-up 6 (lead agent, 2026-12-19)

Found by using the page in a browser: it crashes the moment a failed model call or a notice is drawn. React stops with error 185, "Maximum update depth exceeded", and the whole page goes blank. The tests and the build do not catch it.

1. **The cause** is in `ui/src/chat/ChatRows.tsx`, `ChatSystemMessage`: `useAuiState((state) => ({ id: ..., content: ..., custom: ... }))`. The selector builds a new object on every call, so the store sees a change every time and renders again without end. Read each value with a selector of its own that returns the store's own value (`state.message.id`, `state.message.content`, `state.message.metadata.custom`), never a new object or array. `custom` may be undefined: guard for it.
2. Check every other selector you wrote in this follow-up for the same fault, for both `useAuiState` and `useApp`: a selector must not return `{...}`, `[...]`, the result of `.map`, `.filter`, or a call such as `failures()`. Read such values outside the selector, or memoise them.
3. `CardChat` now returns nothing when the card has no view yet, which hides the message box too, so a card with no events could never be sent its first message. Fall back to an empty view (`emptyCardView()` from `state/events`, made once, not on every render) and always draw the thread.
4. `ChatRowsProvider` builds its context value on every render, so every row redraws whenever anything in the card changes. Memoise the value on the fields it holds, and keep `retry` and `stop` stable with `useCallback`.

Then prove it in a real browser, because the tests cannot: you do not have one, so say so in the result and leave the browser check to the lead agent. Check: `npm test` (81 tests) and `npm run build`.

### Result of follow-up 6

```text
> ui@0.0.0 test
> vitest run


 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-aic/ui


 Test Files  7 passed (7)
      Tests  81 passed (81)
   Start at  15:51:04
   Duration  860ms (tests 36%, import 33%, transform 19%, worker 12%)
```

```text
> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3380 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                                                0.40 kB │ gzip:   0.26 kB
dist/assets/geist-cyrillic-ext-wght-normal-DjL33-gN.woff2      7.42 kB
dist/assets/geist-vietnamese-wght-normal-6IgcOCM7.woff2        8.00 kB
dist/assets/geist-cyrillic-wght-normal-BEAKL7Jp.woff2         15.08 kB
dist/assets/geist-latin-ext-wght-normal-DC-KSUi6.woff2        16.51 kB
dist/assets/geist-latin-wght-normal-BgDaEnEv.woff2            29.40 kB
dist/assets/index-BJFSWenv.css                               135.40 kB │ gzip:  21.17 kB
dist/assets/index-BRLJbEhR.js                              1,182.18 kB │ gzip: 353.44 kB

[plugin builtin:vite-reporter] 
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions/codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 907ms
```

Browser verification was not available in this session; the lead agent should confirm
that an error row and warning notice render without React error 185.