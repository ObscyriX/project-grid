# Task: m7-04b-running-chat-row

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2-flash
**Flow file:** [running-view](../flows/running-view.md)
**Depends on:** `m7-04-running-ui` (Running panel and state)

Read this brief, the flow and [AGENTS.md](../../AGENTS.md).

## Goal

Running distinguishes a User Chat engine from a stored card engine. Its row can stop the active chat turn through the chat abort API, never opens a card, and keeps a useful synthetic identity.

## Background

The server serializes User Chat engines with `card_id: "chat:<chat-id>"` and `card_name: "User Chat"`. `ui/src/state/running.ts` owns pure row decisions; `RunningPanel.tsx` only draws them.

## Files

Change only:

- `ui/src/state/running.ts`: pure row-kind, label and action helpers.
- `ui/src/state/running.test.ts`: the named pure-function cases below.
- `ui/src/shell/RunningPanel.tsx`: use chat abort for User Chat rows and omit Open card.

Do not touch:

- Other UI files, API types, `client.ts`, flows, core code, `README.md`, or `skills/`.
- Any other test.

## Interface

User Chat has no tools, so it never has a Shell row. Its row is in **Engines**. Export from `ui/src/state/running.ts`:

```ts
export type RunningEngineAction =
  | { kind: 'card'; project: string; card: string }
  | { kind: 'chat'; project: string; chat: string }

export function runningEngineAction(
  engine: Pick<RunningEngine, 'project_id' | 'card_id'>,
): RunningEngineAction
```

A `card_id` that begins with `chat:` gives `chat` with the rest of the ID as it is. Every other row gives `card`. The label is the `card_name` the server sends (`User Chat`).

## Rules

- Never change a flow or an unrelated test. Stop if the API lacks an abort route.
- Stop agent on a User Chat row calls `api.abortProjectChat(project, chat)` and never `stopCard`. Its confirmation says that the reply being written stops and stays in the chat. When the answer is `aborted: false`, say on the row that no reply is running.
- User Chat rows have no Open card button or card navigation.
- Stop remains view-and-stop only; the panel does not start, resume or type into a chat.
- Preserve opaque IDs containing punctuation after `chat:`; use the whole suffix unchanged.
- Pure tests cover: a stored card gives `card`; `chat:c1` gives `chat` with `c1`; punctuation and further colons after `chat:` are kept; a card whose ID only contains `chat` somewhere else stays a card.
- Add no dependency. User-visible text says "the engine", never the concrete product name.

## Out of scope

- Server or event-shape changes.
- Runner rows.
- Editing the existing chat drawer.

## Check

Run from `ui/`:

```powershell
npm test
npm run build
```

## Your plan

- [x] Read `ui/src/state/running.ts`, `RunningPanel.tsx`, `running.test.ts`, and the existing `abortProjectChat` client API; identify the exact Engine-row stop/Open-card branches without changing code.
- [x] Export `RunningEngineAction` and `runningEngineAction(engine)` from `ui/src/state/running.ts`. Preserve `chat:` opaque suffixes unchanged, including punctuation and further colons; classify only a leading `chat:` as chat and every other card ID as card.
- [x] In `ui/src/state/running.test.ts`, add only the named pure-function cases: stored card -> `card`; `chat:c1` -> `chat` with `c1`; punctuation and further colons remain unchanged; an ID containing `chat` elsewhere remains `card`. Do not change or restate existing cases.
- [x] Update `RunningPanel.tsx` to call `runningEngineAction` for each Engine row. Card engines keep `stopCard`, their existing confirmation, and Open card. User Chat engines use `abortProjectChat(project, chat)`, omit Open card and keep no card navigation.
- [x] Extend the Engine stop dialog state with the chat variant or equivalent, carrying `rowId` so the existing pure row-error key is retained. Confirm that stopping the chat stops the reply being written and leaves it in User Chat.
- [x] Handle `abortProjectChat` success: if `aborted === true`, clear that row's prior error and refresh metrics. If `aborted === false`, close the dialog and show “No reply is running.” on that Engine row; do not call `stopCard`.
- [x] For API errors, close the stop dialog and leave the error on the matching Engine row using `runningRowKey('engine', engine.id)`; preserve the existing prune behavior.
- [x] Verify the layout remains unchanged for stored cards and runner/remote data: a Runner card Engine row, if one is represented, follows the normal card stop/Open-card path; remote cards should not invent a local Engine row and need no chat classification. A User Chat Engine row is synthetic and stays in Engines with no Open card.
- [x] Run `npm test` and `npm run build` from `ui/`, paste the real output in Result, and set the brief status to `done` only if both pass.

### Questions

- Is the row's confirmation title allowed to name “User Chat,” or should it say only “Stop the reply” with the engine-neutral confirmation text? The brief requires chat/engine behavior, not a fixed title.
- Should `aborted: false` replace an existing stop error or coexist with it? I plan to replace the row's stop error with “No reply is running.” for that row.
- If a chat engine appears with `tracking:false`, should the existing tracking warning remain; and should CPU/memory/launcher PID still render? The panel should keep the existing row fields because the brief does not remove them.

### Brief, flow or test issues

- No API issue is visible: `Api` already exports `abortProjectChat(project, chatId)` and the client implements `POST /api/projects/{project}/chats/{chat}/abort`, so the chat abort route is available.
- Engines currently always render an Open card button in `RunningPanel.tsx`. That button must remain for stored card engines and be omitted only for `chat:<chat-id>` engines.
- The pure helper belongs in `ui/src/state/running.ts` because the task explicitly assigns row decisions there; no API or flow change is needed.
- The existing pure test file must gain named cases only in a new describe block or test list; no existing snapshot or event expectations should be changed.
- Runner cards and remote cards require no special chat behavior: runner rows are separate Shell/stop-card behavior, and remote cards should not gain invented Engine rows.

## Review of plan

Approved.

1. Keep "Open card" and "Stop agent" for stored cards exactly as they are.
2. In place of Open card, a User Chat row offers nothing. Do not open the chat drawer from here.
3. A chat that ended between the click and the answer gives `aborted: false`. Show "No reply is running." on the row and refresh; the row goes away by itself with the next snapshot.
4. Keep the message keyed by the row's own ID, like the other row errors.

## Result

`npm test`:
```text
Test Files  18 passed (18)
Tests       223 passed (223)
Start at    20:37:08
Duration    1.50s
```

`npm run build`:
```text
tsc -b && vite build
3405 modules transformed.
✓ built in 1.36s
```

## Handover

- Changed `ui/src/state/running.ts` to export `RunningEngineAction` and `runningEngineAction`, with a leading `chat:` prefix producing a chat action and preserving the complete suffix.
- Added the four named pure helper cases to `ui/src/state/running.test.ts`; existing cases were not changed.
- Changed `ui/src/shell/RunningPanel.tsx`: stored card Engines keep Open card and `stopCard`; `chat:<id>` Engines omit Open card and call `abortProjectChat(project, chat)` instead of `stopCard`.
- Chat stop confirmation says the reply being written stops and stays in User Chat. `aborted: false` shows “No reply is running.” keyed by the Engine row ID; API failures close the dialog and stay on the row.
