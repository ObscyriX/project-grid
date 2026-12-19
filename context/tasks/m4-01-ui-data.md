# Task: m4-01-ui-data

**Status:** done
**Model:** mai-code-2-flash
**Flow file:** [ui](../flows/ui.md)
**Depends on:** nothing

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

Implement the UI's data layer, steps 2 to 4 of the flow file: the API client, the pure functions that fold a card's logged events into what the page shows, the grouping of projects, and the zustand store that keeps everything in step with the server.

## Background

The project is a web app that runs AI agent sessions as cards: each card is one agent with its own chat, and a lead card can hand tasks to worker cards. A Rust server (`core/server`) offers an HTTP and WebSocket API, described in `context/flows/server-api.md`, and serves this UI's build output. The UI is in `ui/`: React 19, TypeScript 7, Vite 8, Tailwind 4, shadcn/ui components in `ui/src/components/ui`, the assistant-ui chat thread in `ui/src/components/assistant-ui`, and zustand for state. The JSON shapes are in `ui/src/api/types.ts`.

Node.js is installed but is not on this shell's PATH. Start every command with:

```
$env:Path = 'C:\Program Files\nodejs;' + $env:Path; Set-Location C:\Users\shuklava\Desktop\prWorkspace\project-aic\ui
```

## Files

Create or change only these. They exist already as stubs that throw `not implemented`:

- `ui/src/api/client.ts`: `createApi` (keep `ApiError`, `Api` and the option types as they are).
- `ui/src/state/events.ts`: `emptyCardView`, `applyEvent`, `applyEvents`.
- `ui/src/state/groups.ts`: `groupProjects`.
- `ui/src/state/store.ts`: the `useApp` store.

Do not touch:

- `ui/src/api/types.ts`: the shapes the server sends. If one looks wrong against `context/flows/server-api.md`, say so in your plan.
- Everything under `ui/src/components`, `ui/src/chat`, `ui/src/cards`, `ui/src/shell`, `ui/src/dialogs`, and `App.tsx`, `main.tsx`, `index.css`: the other UI task.
- `ui/package.json`, `ui/vite.config.ts`, the `tsconfig` files, `ui/components.json`. If you need a package that is not installed, name it in your plan; do not install it yourself.
- Any `*.test.ts` file. The tests are the lead agent's. You may read them: they show exactly what is checked.
- Anything outside `ui/`.

## Interface

The stub files hold it: exported names, types and signatures. Keep them as they are, because the tests and the other UI task are compiled against them. Anything not exported is yours to choose.

## Rules

- `state/` imports no React component and nothing from `chat/`, `cards/`, `shell/` or `dialogs/`. `api/` imports nothing but its own types.
- `applyEvent` is pure. It never changes the view it is given (the tests freeze it), and it returns the very same view when the event's number is not above the view's.
- Chat item IDs are unique within a card and do not change when an item is updated; build them from the number of the event that created the item.
- An aborted run closes a streaming reply, marks running tool calls as `error` and adds one notice. An agent exit closes a streaming reply and marks running tool calls as `error`.
- The client sends the token as `Authorization: Bearer <token>` on every call and in the WebSocket's `?token=` query. It URL-encodes every path part and query value. With `base` of `''` it uses the page's own address.
- A 202 or 204 answer, or an empty body, resolves without trying to parse JSON.
- The store: `init` loads the project list, opens the project remembered in `localStorage` under `aic.lastProject` when it still exists (else the first), and connects the live stream. A live event for a card of the open project is folded into that card's view; for a card the store does not know yet it reloads the project detail. After `state`, `run_settled`, `exited` and `assignment` events it reloads the detail and the project list, at most once every 300 ms, so states, actions and costs stay current. When the stream reconnects after a drop it loads each card's events since its view's last number.
- A failed load sets `error` to the message and leaves the rest as it was; a later success clears it.
- Guard every use of `window`, `localStorage` and `location` so the modules can be imported in the tests, which run in Node.
- TypeScript is strict here, with `erasableSyntaxOnly` and `verbatimModuleSyntax`: no enums, no constructor parameter properties, and `import type` for types.
- Do not run a formatter or linter that rewrites files outside this brief.
- Another task is editing other files under `ui/src` at the same time. A type error in a file that is not yours is not yours to fix: wait a minute and try again.

## Out of scope

- Any visible component. Markdown. Styling.

## Check

```
npm test -- src/state src/api
npx tsc -b
```

Done means every command above succeeds.

## Your plan

- [x] Implement `ui/src/api/client.ts` request helper: resolve an empty base to the guarded page address, derive HTTP/WS schemes, encode path parts and query values, send bearer/content-type headers, parse JSON only for normal bodies, skip 202/204/empty responses, and convert server/transport failures into `ApiError` with the server error text or a useful status-based fallback.
- [x] Implement the health, recommended-limits, folder-listing, project, project-import, and project-update method groups in `createApi`, including all route methods and request bodies from `server-api.md`.
- [x] Implement the card, status, event-log, card-file, prompt, plan, scripts, and model method groups in `createApi`, including URL-encoded project/card/file parts and JSON bodies.
- [x] Implement the git method group in `createApi`, including commit hash extraction and git status actions.
- [x] Implement `connect` in `createApi` with the bearer token in the WebSocket query, JSON envelope callbacks, malformed-message skipping, two-second reconnects after close/error drops, connection-status callbacks, and a close function that disables all future reconnects.
- [x] Implement `emptyCardView` and initialize `applyEvent`'s duplicate guard so only events above `view.seq` change the view and the original object stays untouched.
- [x] Implement `applyEvent` for `run_started`, `state`, `detail` semantics, and `usage`: update running/state/detail and add token/cost totals without mutating nested input.
- [x] Implement `applyEvent` chat creation for `user_message`, `text_delta`, `assistant_message`, `thinking_delta`, tool start/output/finish, notices, aborted settlement, and agent exit; keep per-card item IDs tied to creation seq, streaming replies replaceable, running tools closable, and ghost tool events harmless.
- [x] Implement `applyEvent` for `plan`, `assignment`, and `run_settled`, including latest plan timestamp, assignment updates sorted by ID, normal settlement, and the single aborted-run notice with running tools/errors closed.
- [x] Implement `applyEvents` as a pure sequential fold over the supplied log.
- [x] Implement `groupProjects` with named groups sorted by name case-insensitively, ungrouped and empty groups normalized to `null` and placed last, and projects sorted case-insensitively by name within each group.
- [x] Implement the `useApp` store's initialization and loads: retain the API, guard browser storage/window access, load projects, restore `aic.lastProject` only if present or fall back to the first project, open it, and connect the live stream.
- [x] Implement `openProject` and `refreshDetail` to load detail and every card's events from `since=0` or current state as appropriate, build card views, remember the open project, preserve views during detail-only reloads, and update `ready/error` plus browser-local project memory on success/failure.
- [x] Implement `handleEvent` so open-project card events fold into known views, unknown cards trigger a detail reload, and events for another project mark/refresh the project list without folding unrelated cards.
- [x] Implement WebSocket reconnect catch-up: distinguish a drop from the initial connection and, after reconnection, load each open card's events since that card view's `seq`, fold them once, and avoid duplicate live events.
- [x] Implement store reload throttling for `state`, `run_settled`, `exited`, and `assignment` events, plus unknown-card reloads, so detail/project-list refreshes occur at most once every 300 ms and failures preserve prior state while later successes clear the error.

## Questions

- nothing

## Looks wrong

- nothing

## Review of plan

Approved, 2026-12-19. Notes to follow while coding:

- **Events that arrive while a card's log is loading must not be lost.** Keep live events for a card whose view is still loading in a small buffer and fold them in after the loaded ones. Duplicates are harmless, because `applyEvent` ignores a number it has seen.
- **Load the cards' logs in parallel** when a project is opened.
- **A project with exactly one card opens with that card expanded,** so a single-card project works as an ordinary chat. Otherwise nothing is expanded.
- **An event for a project that is not open** only schedules the throttled reload of the project list.
- **`refreshDetail` with no project open** reloads the project list only.
- **Opening a project that no longer exists** (a stale `aic.lastProject`) falls back to the first project instead of setting `error`.

## Result

```text
$ npm test -- src/state src/api

> ui@0.0.0 test
> vitest run src/state src/api

 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-aic/ui

 Test Files  3 passed (3)
      Tests  30 passed (30)
   Start at  12:28:48
   Duration  663ms (transform 27%, tests 90%, import 312ms)

$ npx tsc -b
(no output; exit 0)
```

## Handover

- Done: implemented the API client and WebSocket reconnects, pure event folding and project grouping, and the zustand store actions. The API/state tests pass, and `npx tsc -b` passes after the concurrent chat conversion build settled.
- Store behavior: `init` loads project summaries, restores `aic.lastProject` or selects the first project, loads that project and its cards in parallel, expands a one-card project, and starts the live stream.
- Store behavior: live events fold into known open-project views, unknown cards are buffered/reloaded, events for other projects only schedule project refreshes, and reconnect status triggers catch-up from each card's current `seq`.
- Store behavior: `openProject`/`refreshDetail` guard failures, preserve existing data on load errors, and clear the error on later success; state/run_settled/exited/assignment changes use a 300 ms reload throttle.
- Left: none for this data-layer task. The UI component task continues separately.
- Surprised: the concurrent chat conversion error disappeared on the retry after the other agent's edits settled; no files outside the brief were changed.

## Follow-up 1 (lead agent, 2026-12-19)

The server gains two things, and the client needs a method for each route. `ui/src/api/types.ts` has two new shapes (`ServerInfo`, `DeviceCheck`), the `Api` interface in `ui/src/api/client.ts` has five new methods (`serverInfo`, `setLan`, `setDevice`, `removeDevice`, `checkDevice`) and `NewCard` has an optional `device`. `ui/src/api/client.test.ts` has two new tests. `createApi` does not type-check until it has the five methods.

| Method | Route |
|---|---|
| `serverInfo()` | `GET /api/server` |
| `setLan(lan)` | `PUT /api/server` with `{"lan": lan}` |
| `setDevice(project, id, body)` | `PUT /api/projects/{p}/devices/{id}` with the body |
| `removeDevice(project, id)` | `DELETE /api/projects/{p}/devices/{id}` |
| `checkDevice(project, id)` | `POST /api/projects/{p}/devices/{id}/check`, no body |

Change only `ui/src/api/client.ts`. Check: `npm test -- src/api src/state` and `npx tsc -b` (errors in files that are not yours, while the other UI task adds its dialogs, are not yours to fix).

### Result of follow-up 1

```text
$ npm test -- src/api src/state

> ui@0.0.0 test
> vitest run src/api src/state

 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-aic/ui


 Test Files  3 passed (3)
      Tests  32 passed (32)
   Start at  13:28:30
   Duration  623ms (transform 45%, tests 27%, import 250ms)

$ npx tsc -b
(no output; exit 0)
```

## Follow-up 2 (lead agent, 2026-12-19)

The human used the tool with a real model gateway (479 models, some of them refusing with 404) and asked for the page to show failures, waiting, and a usable model list. This follow-up is the data and logic for that; the other UI task draws it. Read steps 14 to 17 of the flow file. The shapes are already in place and the tests are written; do not change either.

**1. `ui/src/state/events.ts`** (tests: the four new `describe` blocks at the end of `events.test.ts`, and its first test). `ChatItem` has a new kind `error` and notices have a `level`; `CardView` has `run_started_ms`, `waiting` and `last_error`. Make `applyEvent` keep them:

- `run_started`: `running` true, `run_started_ms` the event's `at_ms`, `waiting` true, `last_error` null.
- `text_delta`, `thinking_delta`, `assistant_message`, `tool_started`: `waiting` false. (`thinking_delta` still adds nothing to the chat.)
- `model_error`: adds `{kind: 'error', id: 'error-<seq>', at_ms, text}`, sets `last_error` to the text, `waiting` false, and closes a reply that was still streaming.
- `notice`: level `warning`. The "Run aborted" line the page adds itself: level `info`. A notice does not end `waiting`.
- `run_settled` and `exited`: `running` false, `waiting` false, `run_started_ms` null. `last_error` stays.
- `lastUserText(view)`: the text of the newest `user` item, or null.

**2. `ui/src/state/elapsed.ts`**: `formatElapsed` (test: `elapsed.test.ts`). Under a minute `12s`; under an hour `1m 05s`; from an hour `1h 02m`. Negative or not a number gives `0s`.

**3. `ui/src/state/models.ts`** (test: `models.test.ts`). The doc comments on each function and the tests say what each returns. The rule for a model's group: split the ID at `/`; three or more parts, the group is the first two joined by `/` and the name is the rest; two parts, the group is the first and the name the second; one part, the group is the provider and the name is the ID. `upstream` is the last part of the group. `modelLabel` takes a card's saved value, `provider/id`: the provider is what comes before the first `/`; when what follows has no `/` the label is that alone, else `<group> · <name>` (the dot is U+00B7 with a space each side). A value with no `/` at all is shown as it is.

**4. `ui/src/state/modelPrefs.ts`**: `createModelPrefs` (test: `modelPrefs.test.ts`). One JSON value under the key `MODEL_PREFS_KEY`: `{"recent": [...], "favorites": [...], "failures": {key: {text, at_ms}}}`. Read it once when created and keep it in memory; write the whole value after each change. Reading or writing may throw (private windows, full storage): catch it and carry on from memory. Anything saved that is not the expected shape counts as empty, part by part.

**5. `ui/src/state/store.ts`** (no new test; keep the existing ones passing):

- Add `modelPrefs: ModelPrefs` to the store, made once with `window.localStorage` (guard for it being unavailable, as the store already does for its other keys).
- When a live event (not one replayed from history when a project is opened) is `model_error`, call `modelPrefs.noteFailed(<the card's saved model>, text, at_ms)`, when the card has a model. When a live event is `assistant_message`, call `modelPrefs.clearFailed(<the card's saved model>)`.

**6. `ui/src/api/client.ts`**: the fallback address `ws://127.0.0.1:8787` becomes `ws://127.0.0.1:8790`, and the same for any other `8787` in that file. The server's default port has changed.

Change only these six files. Check: `npm test -- src/api src/state` (it prints the count; every test must pass) and `npx tsc -b`.

### Result of follow-up 2

```text
$ npm test -- src/api src/state

> ui@0.0.0 test
> vitest run src/api src/state

 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-aic/ui

 Test Files  6 passed (6)
      Tests  74 passed (74)
   Start at  15:41:38
   Duration  986ms (transform 45%, tests 70%, import 102ms)

$ npx tsc -b
(no output; exit 0)
```