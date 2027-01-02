# Task: m6-08-ui-user-chat

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [project-chats](../flows/project-chats.md) (steps 11 to 16)
**Depends on:** m6-06-ui-data

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

The right-hand User Chat panel is correct and professional: messages render through the same chat renderer as the card chat (Markdown, code blocks, wrapped long lines), a second Enter cannot start a second run, failures and stops appear in the thread instead of vanishing after a toast, Stop waits for the server's saved result, and the empty state promises only what the chat can do.

## Background

The panel is `ui/src/shell/ProjectChatPanel.tsx` (about 1160 lines), shown by `ui/src/shell/MainChatDrawer.tsx`. Today it draws messages with its own `<pre>` blocks and keeps its logic inline. Task m6-06 moved that logic into `ui/src/state/projectChat.ts` (`canStartSend`, `reduceStream`, `mergeOlderMessages`, `retryText`, `EMPTY_STATE_COPY`, `QUICK_PROMPTS`) and extended the client (`projectChat(project, chat, size?)`, a stream that returns `{chat, outcome, aborted}` and whose errors carry `outcome` and an optional `chat`). The card chat, `ui/src/chat/CardChat.tsx`, shows how assistant-ui is fed from a store through its external-store runtime. Only files in `ui/src/chat/` may import assistant-ui.

## Files

Create or change only these:

- `ui/src/chat/ProjectChatThread.tsx` (new): renders a User Chat thread's messages, thinking, streaming text and terminal states through assistant-ui.
- `ui/src/shell/ProjectChatPanel.tsx`: becomes a thin view over `ui/src/state/projectChat.ts` and `ProjectChatThread`.

Do not touch:

- `ui/src/chat/CardChat.tsx`, `ui/src/chat/ChatRows.tsx`, `ui/src/shell/MainChatDrawer.tsx`: task m6-09 or m6-10 owns them. Read them; reuse what they export; do not edit them.
- `ui/src/state/*`, `ui/src/api/*`, any test file, any flow file, anything under `core/`.

## Interface

`MainChatDrawer.tsx` mounts the panel today and must keep working without a change: keep `ProjectChatPanel`'s export name and props exactly as they are.

## Rules

- All send, stream, paging and retry decisions come from `ui/src/state/projectChat.ts`. Do not re-implement them in the component.
- Enter sends once; Shift+Enter makes a new line; nothing is sent while a send or text composition (IME) is in progress.
- A failed, timed-out or stopped turn is shown in the thread with its reason. Retry after a failure does not add the human message a second time.
- Stop calls the abort route and keeps reading until the saved result arrives; it says "No run to stop" when the server reports nothing active. It never reports success before the server answers.
- Loading and action errors are shown inside the panel, not only as a toast. A thread created by the first message appears in the thread list.
- Keep what the flow keeps: the model picker with search, Recent, Favourites and Free only; the thinking controls; the latest-50 rule with "Show earlier messages"; copy; live speed and elapsed time; the `localStorage` keys.
- The panel works down to about 360 px wide, in a light and a dark palette: theme tokens only, no fixed colours. Icon-only buttons have accessible names and tooltips; copy and message actions are reachable by keyboard.
- No text names the underlying engine product.

## Out of scope

- The drawer's frame, tabs, width and rail (m6-09).
- The server side of the chat (m6-03). The client already reads both the old and the new stream format, so the panel must work against the server as it is today and after m6-03.

## Check

Run from the repo root:

```
cd ui
npm test
npm run build
```

Done means vitest reports every test passed and the build ends with `built in`. The lead agent then checks the panel by eye with screenshots against the stand-in engine.

## Your plan

- [x] Create `ProjectChatThread.tsx` around an assistant-ui external-store runtime. Convert every saved `ProjectChatMessage` into a `ThreadMessageLike`: `user` stays a user text part; `assistant` gets a text part plus a reasoning part for `thinking`; `at_ms` and the optional `outcome` go into custom metadata. Persisted `outcome: completed` is normal, while `failed`, `timed_out` and `stopped` add an inline terminal system row whose metadata carries the reason/action state. Messages with no `outcome` remain ordinary messages for the server as it exists today.
- [x] Convert the current `reduceStream` view into one synthetic running assistant message: fold `stream.thinking` into a reasoning part, `stream.text` into a text part, and mark the message as running; when it is terminal, remove the synthetic running row and retain the corresponding saved thread message or render the reducer's `error` as an inline retryable terminal row. Put elapsed time/speed and the single Stop action in the live row. Reuse assistant-ui, the generated `Thread` renderer (including Markdown, code blocks and reasoning), and the generated message/reasoning primitives where custom terminal/action rows are needed, rather than editing `CardChat.tsx`, `ChatRows.tsx` or generated files.
- [x] Keep the project-specific conversion in `ProjectChatThread.tsx`; no export is needed from `CardChat.tsx`. `convert.ts` currently exports only `toThreadMessages` for card `ChatItem[]`, so it is not reusable for `ProjectChatMessage[]`; no change/export from it is needed. I would only require a generated renderer's internal `UserMessage` export if the lead rejects the proposed custom user action wrapper; the generated `Thread` itself does not currently export that.
- [x] Slim `ProjectChatPanel.tsx`: keep the model picker (`PickerModelRow`/`ChatModelPicker`), its search/Recent/Favourites/Free-only/error behavior and `aic.models` preferences; keep the thinking switch/level controls and their save behavior; keep the thread selector plus rename, + New chat and confirmed delete header. Keep the existing composer, model/thinking footer, metrics helpers and mounted-panel lifetime. Replace the hand-written message `<pre>` renderer, message copy/thinking state, live stream block, scroll refs/effects and empty-state/quick-prompt rendering with `ProjectChatThread`; therefore the panel loses code instead of growing.
- [x] Route load, create, rename, delete, model and thinking errors into panel-inline state rather than toast-only feedback. Load the newest 50 with `api.projectChat(projectId, chatId, 50)`; implement Show earlier by requesting a progressively larger tail (100, 150, ...), then call `mergeOlderMessages(shown, chat.messages)` so the page prepends once without duplicates. Keep a newly created first-message thread in `threads` immediately.
- [x] Implement Send once as: guard with `canStartSend(draft, sending, composing)`, enter sending state, clear a recoverable draft, create/select a thread if needed, append an optimistic user only for the live view, call `sendProjectChatMessageStream`, and map each delta callback through `reduceStream(current, {event:'thinking_delta'|'text_delta', text})`. On the returned chat, call `reduceStream(current, {event:'done', outcome: result.outcome})`, save/refresh the thread and list, preserve speed/elapsed metadata for the saved assistant, and clear only the live view. IME composition is tracked separately; Enter is ignored while composing and Shift+Enter remains a newline.
- [x] Implement a failure as: catch the stream error, keep the original draft in retryable state, call `reduceStream(current, record.event === 'error' with the `ApiError` outcome/error)` for a server terminal error or `reduceStream(current, null)` for an end/network-without-terminal; use `ApiError.chat` when supplied, otherwise reload the tail to expose anything the server persisted. Keep the inline failed/timed-out/stopped reason in the thread and never rely only on a toast.
- [x] Implement Retry as: take the failed turn and call `retryText({text, messages})`, then enter the same guarded Send sequence with the live-view flag set not to append the failed human message a second time. A retry therefore has no local duplicate; the returned saved chat becomes the source of truth. The implementation cannot invent a new retry rule outside `state/projectChat.ts`.
- [x] Implement Stop as: disable another send through `canStartSend`; call `abortProjectChat` without aborting/canceling the stream reader and without clearing the live view. If `{aborted:false}`, show **No run to stop** inline and continue reading; if true, continue reading until the stream resolves with a saved stopped chat, then call `reduceStream(current, {event:'done', outcome})`; only then persist the stopped result and clear sending. Abort-route failures stay inline while the stream remains active. There is no optimistic "Stopped" success toast.
- [x] Preserve compatibility in both directions: today's SSE parser accepts payload `type` without `event:` and infers `completed`/`stopped` when `outcome` is absent, while old saved messages without `outcome` render normally. The same flow accepts future `event:` records and explicit `completed`/`failed`/`timed_out`/`stopped`, showing the terminal outcome and saved chat. The thread never assumes a missing outcome means failure.
- [x] Keep `export function ProjectChatPanel()` and its zero-prop call exactly as today, so `MainChatDrawer.tsx` remains unchanged and the panel stays mounted while hidden.
- [x] After approval only, implement exactly these two files, leave all tests, state/API files, flow files, `MainChatDrawer.tsx`, `CardChat.tsx`, `ChatRows.tsx`, generated UI and `core/` untouched, then run the brief's `cd ui; npm test; npm run build` checks and paste the real output.

### Questions / inconsistencies found

- The generated `Thread` exposes `AssistantMessage` and `SystemMessage` overrides but no `UserMessage` override, and its user row has Edit rather than Copy. The flow requires a copy action on every message. Should the generated file gain a UserMessage override/export, or may `ProjectChatThread.tsx` render its own assistant-ui message rows with the generated `MarkdownText`/reasoning pieces to add copy to both roles? I plan to use the latter without editing generated files unless corrected.
- The brief says Retry "sends through the server's retry path without appending that user message twice", but `ui/src/api/client.ts` has no retry method/route; the only send method is `sendProjectChatMessageStream`, which POSTs `{text}` exactly. I can prevent a second optimistic UI user row and use `retryText`, but I cannot guarantee the server will not persist another user row. If persisted de-duplication is required, the approved server/client contract needs to name that path.

## Review of plan

Approved. Answers to the two questions:

1. Retry. The path was not defined; the flow now defines it (project-chats steps 3, 8, 9 and 14, and a 2027-01-01 decision). Both message routes take an optional `"retry": true`. With it the server appends no new human message and reruns the thread's last human message; it answers 409 when there is nothing to retry or the text differs. The client contract is:
   `sendProjectChatMessageStream(project, chatId, text, handlers: { onThinkingDelta?, onTextDelta?, retry?: boolean }, signal?)`
   Retry uses `retryText(...)`, then the same guarded send with `retry: true` in the handlers object and no second human row locally. Today's server ignores the flag and saves a second human message until m6-03; that is accepted and needs no panel workaround. A retry 409 is shown inline and the thread tail is reloaded.

2. Copy on every message. `ProjectChatThread.tsx` renders its own assistant-ui message rows built from the generated Markdown and reasoning pieces, so human and assistant messages each get a Copy action. Do not edit generated files under `ui/src/components/assistant-ui/`.

While a send is in progress the composer remains editable, but Enter does nothing through `canStartSend`, and the Send button remains unavailable with the reason in its accessible name.

## Result

```text
> ui@0.0.0 test
> vitest run

RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-grid/ui

Test Files  16 passed (16)
     Tests  204 passed (204)
  Start at  17:31:30
  Duration  1.13s (transform 36%, import 32%, tests 20%, worker 10%)

> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3396 modules transformed.
rendering chunks...
computing gzip size...
✓ built in 884ms
```

Targeted lint also passed with no output:

```text
npx oxlint src/chat/ProjectChatThread.tsx src/shell/ProjectChatPanel.tsx
```

The build retained its pre-existing Vite chunk-size warning for
`vendor-assistant` (larger than 500 kB after minification).

## Handover

Done:

- Added `ui/src/chat/ProjectChatThread.tsx`: external-store assistant-ui rows for saved user/assistant messages, persisted and live reasoning, terminal outcomes, copy, Retry and Stop, with generated Markdown/reasoning components.
- Reworked `ui/src/shell/ProjectChatPanel.tsx` into a 797-line coordinator around `ui/src/state/projectChat.ts`; it keeps the model picker, thread controls and thinking controls but delegates rendering to `ProjectChatThread`.
- Added latest-50 paging, inline load/action/terminal errors, guarded Enter/IME behavior, retry-flag sending, non-canceling Stop, and live/persisted speed and elapsed display.
- Kept `ProjectChatPanel`'s export and zero-prop interface unchanged; `MainChatDrawer.tsx` was not changed.
- `ProjectChatPanel.tsx`: 1163 lines before, 797 lines after.

Left:

- Browser/screenshot review by the lead agent.
- The shell-polish task still owns the drawer frame, tabs, width and rail.

Surprised:

- The generated `Thread` data-slot names need escaped Tailwind arbitrary selectors; an initial unescaped form built with CSS warnings, while the corrected form built cleanly apart from Vite's existing chunk-size warning.
- The data layer now supplies the approved `retry?: boolean` stream-handler contract, so no blocked API wait or workaround was needed.

Shell-polish notes:

- `ProjectChatThread` deliberately hides the generated assistant-ui composer/footer because `ProjectChatPanel` owns the User Chat composer and its model/thinking controls.
- One Stop control is rendered in the live assistant row; the composer remains editable while sending and its disabled Send button exposes the reason in its accessible name/title.
- The panel remains mounted when the drawer is hidden, so the active stream is still consumed.
