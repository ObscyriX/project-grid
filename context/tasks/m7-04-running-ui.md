# Task: m7-04-running-ui

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2-flash
**Flow file:** [running-view](../flows/running-view.md)
**Depends on:** the API shape in `m7-03b-running-core`; it can start now because `m7-02-prompts-ui` is finished. Do not edit the API shape.

Read this brief, the flow and [AGENTS.md](../../AGENTS.md). The pure-state test already exists and is immutable; do not edit it.

## Goal

Add the machine-wide **Running** page with live shell output, one-row Background trees, engine tracking state, Recent commands, and view/stop-only actions for every project.

## Background

`ui/src/api/` is the only code that calls the server. `ui/src/state/` owns immutable data and decisions; React files draw it.

The page is distinct from the project Tasks drawer. Its app-strip count is all projects, while its process CPU and memory polling runs only while the page is open.

## Files

Change only:

- `ui/src/api/types.ts`: exact Running JSON types.
- `ui/src/api/client.ts`: `GET /api/running`, optional `metrics=true`, and opaque Background stop.
- `ui/src/state/running.ts`: pure snapshot/event folding, bounds, counts and timestamp-derived elapsed.
- `ui/src/state/store.ts`: one machine-wide Running view, structural app-strip polling and WebSocket folding.
- `ui/src/shell/RunningPanel.tsx`: Shells, Background, Engines and Recent.
- `ui/src/shell/App.tsx`: one app-strip **Running** action with a live count and page entry.

Do not touch:

- Any test file or flow file.
- `ui/src/api/client.test.ts`; the lead will request its cases later.
- `core/`, `README.md`, `skills/`, `context/plan.md`.
- ResourceBar, TasksDrawer, card Activity, chat or unrelated dialogs.
- Any `App.tsx`, `client.ts` or `types.ts` section not needed for Running.

## Interface

`ui/src/api/types.ts` must match m7-03b exactly:

```ts
export type RunningSource = 'ai' | 'runner'
export type RunningResult = 'success' | 'error' | 'stopped'

export interface RunningShell {
  id: string
  source: RunningSource
  project_id: string
  project_name: string
  card_id: string
  card_name: string
  device_id: string
  command: string
  started_ms: number
  output_tail: string
  state: string
}

export interface RunningBackground {
  id: string
  name: string
  pid: number
  child_count: number
  cpu_percent: number | null
  memory_bytes: number | null
  started_ms: number
  project_id: string
  project_name: string
  card_id: string
  card_name: string
}

export interface RunningEngine {
  id: string
  state: string
  pid: number
  tracking: boolean
  cpu_percent: number | null
  memory_bytes: number | null
  started_ms: number
  project_id: string
  project_name: string
  card_id: string
  card_name: string
}

export interface RunningRecent {
  id: string
  source: RunningSource
  result: RunningResult
  project_id: string
  project_name: string
  card_id: string
  card_name: string
  device_id: string
  command: string
  started_ms: number
  finished_ms: number
  duration_ms: number
  output_tail: string
}

export interface RunningSnapshot {
  generated_ms: number
  shells: RunningShell[]
  background: RunningBackground[]
  engines: RunningEngine[]
  recent: RunningRecent[]
}
```

`Api` and `createApi` expose:

```ts
getRunning(metrics?: boolean): Promise<RunningSnapshot>
stopBackgroundProcess(id: string): Promise<void>
```

`ui/src/state/running.ts` exports at least:

```ts
export type RunningViewState = RunningSnapshot & {
  loading: boolean
  stale: boolean
  last_sequence: Record<string, number>
}

emptyRunningView(): RunningViewState
applyRunningSnapshot(
  current: RunningViewState,
  snapshot: RunningSnapshot,
): RunningViewState
applyRunningEvent(
  current: RunningViewState,
  envelope: {
    project: string
    card: string
    seq: number
    at_ms: number
    event: unknown
  },
): RunningViewState
activeRunningCount(view: RunningViewState): number
boundedRunningOutput(text: string): string
runningElapsed(startedMs: number, nowMs: number): number
```

Keep the function result immutable and return the same object for an old, unknown or unrelated event.

## Rules

- Never change a test or flow file. Stop and report if one looks wrong.
- Add no dependency.
- Keep all parsing, event folding, bounds, counts and elapsed math in `ui/src/state/running.ts`; the panel stays a thin React view.
- The application strip polls a structural snapshot every 10 seconds. Only the open panel polls `metrics=true` every 2 seconds.
- Leaving Running stops metric polling but the existing WebSocket continues.
- Count Shells + Background + Engines, never Recent. Waiting-for-approval runners count as Shells.
- AI tool events with `command`/`cmd` fold live output by opaque call ID. Runner `runner_output`/`runner_finished` events fold by task ID; `runner_finished.stopped` selects the stopped result, never output text.
- When a runner event names a task absent from the current snapshot, refresh `getRunning()` once; do not invent command or start time.
- Keep only the newest 100 Recent rows. `boundedRunningOutput` keeps the final 8 KiB and at most 20 lines.
- The snapshot sends timestamps, never elapsed values. Count elapsed from `started_ms` in the page and clamp clock disagreement to zero.
- One Background row shows root name/PID, `child_count`, aggregate CPU/memory, started time, project and card.
- One Engine row shows launcher PID, state, aggregate CPU/memory and tracking. `tracking:false` says: “Background processes of this card cannot be tracked.”
- Shell Stop for `source:'ai'` confirms: “Stop the whole run for this card? The engine cannot stop only this command.”
- Shell Stop for `source:'runner'` stops only its command; the task becomes failed with `stopped by you`, not requeued.
- Background Stop ends every still-matching member through the opaque ID; exited or reused members are skipped. Never send a PID.
- Stop agent confirms: “If the engine does not stop in time, Grid may also stop its leftover background processes.”
- Remote cards may show reported Shells/Recent, never invented Engine or Background rows. The page says process tracking is for this device.
- This is view and stop only: no typed terminal, command field or start-action.
- User-visible text says “the engine”, never the underlying product name.
- Use current shadcn controls, keyboard focus and the existing palette at 1024 px and wider.
- Do not touch `README.md` or `skills/`.

## Out of scope

- Process tracking, server routes or core process sampling.
- Running output persistence or an interactive shell.
- Changes to Tasks, Activity, ResourceBar, chat, prompt dialogs or model UI.
- A separate WebSocket.

## Deferred client test cases

Do not edit `ui/src/api/client.test.ts` now. It will later prove:

- structural `GET /api/running`;
- `GET /api/running?metrics=true`;
- bearer token;
- opaque ID URL encoding for `stopBackgroundProcess`;
- no PID field is sent;
- server 400/404/500 text becomes `ApiError`; PID reuse is not a 409.

## Check

Run from `ui/`:

```powershell
npm test
npm run build
```

Done means every Vitest case, including `ui/src/state/running.test.ts`, passes and the TypeScript/Vite build completes with `built in`.

## Your plan

- [x] Read the running contract and identify the exact UI entry, state and component boundaries.
- [x] Add machine-wide Running types and API methods, including `GET /api/running[?metrics=true]`, opaque Background stop, and API 404/400/500 parsing.
- [x] Implement immutable snapshot/event folding, 100-row recent bounds, 8 KiB/20-line output bounds, live counts, elapsed math and runner/AI event handling.
- [x] Extend the Zustand store with one running view, structural 10-second polling, open-page 2-second metric polling, WebSocket folding and runner-task refresh.
- [x] Add the app-strip Running page entry and live badge. Keep the canvas and streaming MainChatDrawer mounted; replace/suspend only the board's main content while Running is open. The same strip action closes Running; a project selection or "Open card" also returns to the project canvas.
- [x] Build the four-section Running panel with Shells, Background, Engines and Recent. At 1024 px use a dense 2-column layout with the sections ordered by the flow, and at 1440 px use a 2x2 or wider grid that keeps actions reachable; never let many rows or long monospace commands push buttons horizontally out of view. Every section gets a bounded scroll area and an empty state.
- [x] Render elapsed time from `started_ms`, project/card/command/output, remote-device tracking note, engine tracking fallback, CPU/memory aggregates, and status text for stopped/error rows.
- [x] Add confirmations and per-row action/error handling: AI Shell stop, runner-only stop, opaque Background stop, engine Stop agent, and row-local API failures that remain visible until refresh or live removal.
- [x] Implement cross-project "Open card": call `openProject(project_id)`, close Running, and expand `card_id` once that project detail has loaded; return to the project canvas and leave the canvas/User Chat components mounted.
- [x] Make polling visibility-aware: start the 10-second structural poll for the app and 2-second metric poll only for an open Running page, pause both immediately while document visibility is hidden, refresh immediately when visible, and clear every interval/timer on close/unmount. The existing WebSocket remains connected while leaving or closing Running.
- [x] Keep the live badge correct between structural polls: WebSocket shell output/finish events update the shell/recent view immediately, task/finish events remove or add live rows immediately, and runner events for unknown task IDs trigger one snapshot refresh without inventing command/start data.
- [x] Handle a server with no route: render an inline route-unavailable state (404) with a Retry action, preserve the last good snapshot if one existed and mark it stale, and do not expose metric polling or stop actions until a successful snapshot.
- [x] Run only the planned UI checks/check command later; do not edit tests or the flow in this planning turn.

### Questions

- Confirm the exact runner-only stop API route/method and whether it is already exposed on `Api`; the brief names an existing runner route but the UI `Api` currently has no runner task stop method.
- Confirm the amended `runner_finished` envelope shape, especially the explicit `stopped` boolean and which field on other failures determines `result:'error'`.
- Is 404 for `GET /api/running` the intended distinct state, or should it be handled as the same stale/error state as a 500? I plan to show a route-unavailable panel plus Retry and no invented rows.
- For cross-project Open card, if the card ID belongs to a remote device or is absent after `openProject`, should it open only the project and show an inline “card not found” message rather than inventing a card or Engine/Background row?
- Should the 1440 px layout be a true four-column section row, or a still-ordered 2x2 grid with larger columns? I plan a 2x2 grid to preserve action width and long-command/long-output readability, while 1024 px will use two columns and explicit bounded row sections.

### Brief, test or flow issues noticed

- `ui/src/state/running.ts` and `ui/src/shell/RunningPanel.tsx` do not exist yet, so the plan has to create them even though they are named in the flow.
- The flow and brief require exact `state` in RunningShell, but the current pure test snapshot omits `state` on every shell and the immutable contract fixture is not yet type-checkable against the documented interface. The amended test/flow is expected to reconcile this.
- The current `running.test.ts` runner-finished case does not contain the announced explicit `stopped` field and does not cover a normal error/`stopped` distinction. It must receive those amendments from the lead; this plan must not edit it.
- The flow says 404 for process stop failures but does not spell out the initial `GET /api/running` 404 UI. The plan is adding a route-unavailable panel, matching the task's explicit requirement.

## Review of plan

Approved, with these answers and corrections.

1. Runner stop route: `POST /api/projects/{p}/cards/{c}/stop`, the existing card stop (`stopCard` in the client). A runner card has no engine, so it ends only the running command.
2. `runner_finished` gets `"stopped": bool`. Result is `stopped` when it is true; otherwise `success` for exit code 0 without a timeout; otherwise `error`. For an AI command: `is_error` gives `error`, else `success`; a run aborted while the command was live gives `stopped`. The test and flow are being amended now. Start with the types and layout, and re-read both before the event code.
3. A 404 on `GET /api/running` means this server is older than the page. Say "This server does not have the Running page yet. Restart Grid after updating." with Retry, hide the badge, and go on polling only every 10 seconds.
4. Open card when the card no longer exists: open the project and show a short inline message. Same for a deleted project: stay on Running and say so on that row.
5. Layout: at 1440 px, two columns (Shells and Recent on the left, Background and Engines on the right). At 1024 px, one column in the flow's order, because two columns cut commands too short. Sections grow with their content up to a bounded height, then scroll.
6. While Running is open, keep Board mounted but hidden from sight, from the tab order and from screen readers (`hidden`). Board must not recompute its viewport from a zero size while hidden.
7. Live output may arrive many times a second. Update the view at most about four times a second, and do not re-render the canvas for it.
8. Auto-scroll an output tail only while the reader is at its bottom.
9. Count elapsed time with one shared timer that runs only while the page is open and visible.
10. Escape returns to the canvas unless a dialog is open. Focus goes back to the Running button.

## Result

`npm test`: 18 files passed, 217 tests passed.

`npm run build`: TypeScript and Vite completed successfully; `✓ built in 1.58s`.

## Handover

Changed UI files:
- `ui/src/api/types.ts`: Running snapshot, shell, background, engine and recent types plus runner event shapes.
- `ui/src/api/client.ts`: structural/metric `getRunning` and opaque `stopBackgroundProcess`.
- `ui/src/state/running.ts`: immutable snapshot/event folding, bounds, counts and elapsed math.
- `ui/src/state/store.ts`: Running view, structural 10-second polling, open-page metric polling, visibility handling and throttled WebSocket folding.
- `ui/src/shell/RunningPanel.tsx`: four-section Running page, confirmations, open-card handling, 404/stale states and bounded live tails.
- `ui/src/shell/App.tsx`: Running strip action/live count, mounted Board hiding, Running page entry and Escape/focus behavior.

Polling and stops: the existing WebSocket remains open; metric polling is only active for Running while visible; structural polling pauses while hidden. AI shells use card abort, runner shells use card stop, engines use card stop, and Background stop uses the opaque process ID. Cross-project Open card opens the project and expands the card or leaves a short row-inline not-found message.

Remaining deferred work: `ui/src/api/client.test.ts` should receive later cases for structural and metric URLs, bearer headers, opaque ID encoding/no PID body, and 400/404/409/500 `ApiError` behavior.

Row-error follow-up:
- `ui/src/state/running.ts` now provides `runningRowKey` and pure `pruneRunningRowErrors`; pruning preserves the same object when no row keys changed.
- `ui/src/shell/RunningPanel.tsx` now keys shell, background and engine errors by each row's own ID, carries that ID in stop dialogs, closes a failed stop dialog and shows the API error on the row.
- The elapsed timer now ticks once per second, output tails are memoized, and Shell/Background/Engine/Recent row lists are memoized to avoid 100-Recent rerenders on the elapsed tick.

Tests to add later (without changing the immutable contract test now):
- `runningRowKey` distinguishes shell, background and engine row IDs.
- `pruneRunningRowErrors` removes disappeared-row errors, retains present-row errors, and returns the exact same object when nothing changed.
- Stop-failure UI closes the dialog and leaves the error text on the matching row.
