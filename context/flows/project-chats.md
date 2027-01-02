# Flow: project-chats

**Purpose:** Give each open project a clear, professional **User Chat** for inspecting the project's cards and creating a worker card when the human asks.
**Starts at:** Opening the right-side **User Chat**, sending its first message, or using a project-chat HTTP route or `aic chat`.
**Ends with:** A bounded turn ends in a persisted user-visible result, and the thread remains available under the project folder.
**Model:** mai-code-2

## Boundary

- **Project chats = control plane:** threads live under `<project>/chats/` and remain separate from canvas cards and their task sessions.
- User Chat may read the supplied project snapshot and create a worker card through a server-owned action.
- User Chat cannot run shell or file tools, change a card, stop a card, reset a card, or edit repository code. The prompt does not promise those actions.
- **`Main` and worker cards = execution plane:** only they run the project's work and edit code.

## Steps

1. **Define an honest chat contract** — `core/coord/src/lib.rs` (`assemble_user_chat_prompt`), `core/server/src/runtime.rs` (`user_chat_prompt`)
   - In: the project name and ID, plus the resolved `user_chat`, `ask_first` and locked `user_chat_actions` sections.
   - Does: uses [prompts](./prompts.md), steps 1, 2 and 5, to describe the read-only snapshot and the one action the server carries out: a valid `aic-new-card` block.
   - The locked actions section has no stop, reset, media, wait or direct-repository promise. It carries the current permission and `aic-new-card` syntax.
   - Out: Grid's appended User Chat prompt in this order: `user_chat`, `ask_first`, `user_chat_actions`.
   - Fails: never after prompt resolution; broken prompt files and validation errors are visible before the turn starts.

2. **Build bounded project context** — `core/server/src/http.rs` (`build_project_context_snapshot`)
   - In: an existing project.
   - Does: includes every card's ID, name, parent, model, state and last error, plus the useful parts of its prompt and plan and shared memory.
   - Does: shortens long prompt, plan and memory fields and marks each shortened field. The complete JSON snapshot is at most 48 KiB.
   - Out: a snapshot that keeps card identities and failures even when detail is shortened.
   - Fails: an unknown project returns the normal 404.

3. **Prepare one bounded turn** — `core/server/src/http.rs` (`prepare_project_chat_turn`)
   - In: a project-chat ID, trimmed non-empty `text`, and optional `retry`.
   - Without `retry`, saves the human message. With `retry: true`, does not save one and selects the thread's last human message.
   - A retry requires matching trimmed text and a last turn ending in that human message or an assistant message with `failed`, `timed_out`, or `stopped`.
   - Then chooses the thread model or the lead card's model, and chooses the thread thinking level.
   - Does: adds the bounded snapshot and at most the last 12 messages, capped at 24 KiB. The full saved thread is never resent.
   - Out: a request for the chosen engine with no tools in the `AgentSpec`.
   - Fails: an empty message is rejected before it is saved. A missing thread or project returns 404.
   - A bad retry is 409 with a plain reason: nothing to retry or `text` does not match. Nothing is saved.

4. **Store and read one thread** — `core/store/src/lib.rs` (`ProjectChat`, `ProjectChatMessage`, `list_project_chats`, and all `*_project_chat*` functions)
   - Each project stores `<project>/chats/<id>.json` as `{id, title, model?, thinking?, created_ms, updated_ms, messages: [{role, text, thinking?, outcome?, at_ms}]}`.
   - `outcome?` belongs to an assistant result and is `completed`, `failed`, `timed_out`, or `stopped`.
   - The functions are `list_project_chats`, `create_project_chat`, `load_project_chat`, append with or without thinking, rename, set model, set thinking, and delete.
   - A list returns `{id, title, model?, thinking?, created_ms, updated_ms, message_count}` newest first.
   - One thread's changes are serialised and its JSON is replaced atomically, so concurrent writes cannot silently overwrite one another.
   - Out: a complete thread, a lightweight summary, or success after delete.
   - Fails: bad IDs and values are 400; missing threads are 404; disk failures are 500. A failed save leaves the last good file.

5. **Start a tool-free engine session** — `core/server/src/runtime.rs` (`ask_once`, `ask_once_streaming`, `abort_project_chat`, `active_chats`)
   - In: the chosen model and thinking level, the project-specific prompt, and the bounded conversation.
   - Does: starts a fresh assistant session in the project's working folder with `AgentSpec.tools` set to an empty list. Grid's prompt is appended with `--append-system-prompt`; the engine's own prompt remains first.
   - This `AgentSpec` contract means **no tools at all**; the translation to the engine's own command-line option is owned by [pi-engine](./pi-engine.md).
   - Out: streamed thinking/text deltas, then a reply with outcome `completed`, `failed`, `timed_out`, or `stopped`.
   - Fails: the fixed three-minute deadline, engine start/send failure, model error and abort all settle the turn and stop the process.

6. **Carry out only the supported action** — `core/server/src/http.rs` (`finalize_project_chat_reply`)
   - In: the finished engine reply.
   - Does: parses `aic-new-card` blocks. A valid block creates a worker beneath `Main` and writes its prompt.
   - Does: removes accepted action blocks from the displayed reply and leaves a short result with the exact created card names.
   - Out: a saved assistant message with `outcome: completed` and a refreshed project for the UI.
   - Fails: malformed blocks and store failures become a saved assistant message with `outcome: failed`; nothing is claimed as created.

7. **Expose thread routes** — `core/server/src/http.rs` (`list_project_chats`, `create_project_chat`, `get_project_chat`, `rename_project_chat`, `delete_project_chat`, `get_project_chat_context`)
   - `GET /api/projects/{p}/chats` returns the newest-first `ProjectChatSummary[]`.
   - `POST /api/projects/{p}/chats` takes `{"title"?: string}` and returns a new `ProjectChat`.
   - `GET /api/projects/{p}/chats/{t}` returns `ProjectChat`; `?limit=N`, `?after_ms=T`, and `?include_thinking=false` bound its messages.
   - `PATCH /api/projects/{p}/chats/{t}` takes `{"title"?: string, "model"?: string|null, "thinking"?: string|null}` and returns `ProjectChat`.
   - `DELETE /api/projects/{p}/chats/{t}` removes the thread and returns 204.
   - `GET /api/projects/{p}/chats/{t}/context` returns `{"system_prompt": string, "snapshot": object}` after checking that the thread exists.
   - Fails: unknown project/thread is 404; invalid JSON, title or thinking level is 400; disk errors are 500.

8. **Expose message and abort routes** — `core/server/src/http.rs` (`send_project_chat_message`, `send_project_chat_message_stream`, `abort_project_chat`)
   - `POST /api/projects/{p}/chats/{t}/messages` takes `{"text": string, "retry"?: true}` and returns the updated `ProjectChat`.
   - It uses the thread model/thinking values, falling back to the lead card's model, and saves thinking plus the terminal `outcome`.
   - A run failure or timeout saves an assistant message and returns `{"error": string, "outcome": "failed"|"timed_out", "chat"?: ProjectChat}`.
   - `POST /api/projects/{p}/chats/{t}/messages/stream` accepts the same `{"text": string, "retry"?: true}` and streams SSE.
   - With `retry: true`, neither route appends a human message; it reruns the last human text only when it matches and the last turn has no completed reply.
   - The new assistant result is appended after the earlier failed, timed-out or stopped result, which stays as history.
   - Each stream record is an `event: <name>` line followed by a `data:` line holding JSON. The JSON also carries `"type": "<name>"` with the same name.
   - Names are `thinking_delta` and `text_delta`, then `done` with `{"chat", "outcome": "completed"|"stopped"}`, or `error` with `{"error", "outcome": "failed"|"timed_out", "chat"?: ...}`.
   - The page reads the name from `event:` when present and otherwise from `type`; older clients and `aic chat` continue to read `type`.
   - `POST /api/projects/{p}/chats/{t}/abort` returns `{"aborted": boolean}`. A true abort is saved as a stopped assistant result.
   - Fails: retry with no human message, after a completed turn, or with different `text` is 409 and saves nothing. Other errors keep the normal shape; failed streams never send `done`.

9. **Use the project-chat API from the UI** — `ui/src/api/client.ts`, `ui/src/api/types.ts`
   - In: thread operations, tail queries, send or stop requests, and SSE records. The streamed send accepts an option such as `{retry?: boolean}`.
   - The client adds `"retry": true` to the message body only when that option is asked for; normal sends omit it.
   - Does: asks for the newest messages in pages of 50 and parses the assistant `outcome`.
   - Out: typed thread, summary, context, terminal-outcome and stream values.
   - Fails: fetch, JSON, network and SSE errors become typed visible errors. An incomplete stream is not treated as a completed reply.

10. **Keep User Chat logic pure** — `ui/src/state/projectChat.ts` (`canStartSend`, `reduceStream`, `mergeOlderMessages`, `retryText`, `EMPTY_STATE_COPY`, `QUICK_PROMPTS`)
   - `canStartSend(draft, sending, composing)` allows a send only for non-empty text while no send or IME composition is in progress.
   - `reduceStream(view, record)` folds `thinking_delta`, `text_delta`, `done`, and `error` into one turn view. A terminal-less stream end becomes an error.
   - `mergeOlderMessages(shown, older)` prepends a newly loaded older 50-message page without duplicates or reordering.
   - `retryText(failedTurn)` returns the text sent for Retry without adding the failed human message a second time.
   - `EMPTY_STATE_COPY` and `QUICK_PROMPTS` promise only supported snapshot questions and card creation; they never name the underlying engine.
   - Out: pure values and transitions used by `ProjectChatPanel.tsx`, with no React imports.
   - Fails: no side effects. Invalid records become a visible error state.

11. **Render messages with the shared chat renderer** — `ui/src/chat/ProjectChatThread.tsx`, `ui/src/chat/CardChat.tsx`
    - In: User Chat messages, thinking, streaming deltas and terminal state.
    - Does: renders through assistant-ui, with safe Markdown, readable code blocks, wrapped long lines and bounded scroll areas.
    - Does: each message has a copy button, kept visible for keyboard focus as well as pointer hover.
    - Out: one professional message experience shared with card chat instead of a second hand-written renderer.
    - Fails: malformed content is plain text. The renderer never names the underlying engine.

12. **Show and manage User Chat threads** — `ui/src/shell/ProjectChatPanel.tsx`, `ui/src/state/projectChat.ts`, `ui/src/shell/MainChatDrawer.tsx`
    - Header tabs are **User Chat** and **Tasks**. The User Chat header has a thread selector, rename, **+ New chat**, and confirmed delete.
    - The newest 50 saved messages render first; **Show earlier messages** loads 50 more by the tail route.
    - The view uses the pure empty-state copy and quick prompts from `ui/src/state/projectChat.ts`.
    - It says that User Chat can inspect card status, errors and plans, and create a worker card. The chips are **Show status of all cards**, **Why did a card fail?**, and **List plans**.
    - `ProjectChatPanel.tsx` is a thin React view: calls the API and renders state, but keeps its send, stream, paging and retry rules in `ui/src/state/projectChat.ts`.
    - Failed thread loads and actions appear inline, not only in a toast. A new empty thread is visible in the list after automatic creation.
    - `Main` remains accessible by clicking its card on the canvas.

13. **Keep the model picker and thinking controls** — `ui/src/shell/ProjectChatPanel.tsx`, `ui/src/state/models.ts`, `ui/src/state/modelPrefs.ts`
    - The searchable composer picker filters provider, model ID and display name, with grouped models and full `provider/id` tooltips.
    - The model list loads only when the human opens the picker or presses Retry, is cached until project or lead-card ID changes, and may start the card's agent; mount, refresh and tab changes load nothing.
    - **Recent** holds the last 8 used models, followed by **Favourites**. Star buttons toggle favourites.
    - **Free only**, `upstream` and `free` badges, failure notes, loading, and retry remain. A choice is recorded with `modelPrefs.noteUsed(key)`.
    - Recents, favourites and failed models share the card picker through browser storage under `aic.models`.
    - Thinking has enable/disable and level controls, saved on the active thread with `setProjectChatThinking`.
    - A failed model choice or save is shown inline without changing the saved selection.

14. **Send and stream a User Chat turn** — `ui/src/shell/ProjectChatPanel.tsx`, `ui/src/state/projectChat.ts`
    - The composer sends once on Enter, keeps Shift+Enter for a new line, and uses `canStartSend` to block IME composition and a second send.
    - The list auto-scrolls while following the bottom. It shows timestamps and persisted collapsible thinking.
    - Live streaming shows thinking/reply text, elapsed time, response speed (`tok/s`) and one **Stop** control.
    - The finished assistant message keeps its speed and elapsed time. A terminal failure, timeout or stopped result is inline.
    - A failed send uses `retryText` for the text and **Retry** sends the streamed request with `{retry: true}`, without appending that human message twice.
    - Fails: a network or server failure leaves a visible inline explanation and a recoverable draft.

15. **Stop a turn without losing its result** — `ui/src/shell/ProjectChatPanel.tsx`, `ui/src/api/client.ts`
    - In: **Stop** during the active turn.
    - Does: calls the abort route and keeps reading until the server returns or saves the stopped thread.
    - Says **No run to stop** when `aborted` is false. It does not claim success before the server answers.
    - Out: one stopped result in the thread and one clear Stop control.
    - Fails: an abort failure is inline; the draft is not duplicated as another user message.

16. **Keep a reply alive while the panel is hidden** — `ui/src/shell/MainChatDrawer.tsx`, `ui/src/shell/ProjectChatPanel.tsx`
    - In: collapse, tab change, or resize while a reply is streaming.
    - Does: keeps `ProjectChatPanel` mounted and consumes the stream. The server continues and persists if the browser disconnects.
    - Open state, active tab and width are kept in `aic.mainDrawerOpen`, `aic.mainDrawerTab`, and `aic.mainDrawerWidth`.
    - Out: reopening User Chat shows the saved completed, failed, timed-out or stopped reply without a duplicate turn.
    - Fails: a network disconnect is shown when the panel next opens; reload reads the saved terminal state.

17. **Control the same threads from the command line** — `core/cli/src/main.rs` (`command_chat`)
    - In: `aic chat list|new|read|send|rename|model-set|thinking-set|stop|context|delete`.
    - Does: calls the same HTTP routes. `send` prints the saved assistant result, including outcome and clear failure or timeout text.
    - Out: a terminal summary or JSON matching the HTTP value.
    - Fails: the normal CLI error keeps the server's message. The CLI has no actions beyond the HTTP flow.

## Tests

- `core/coord/tests/coord.rs`: the editable `user_chat`, `ask_first` and locked `user_chat_actions` sections assemble in that order; the prompt lists snapshot reads and card creation only; it never promises stop, reset, media, wait, file access or shell access.
- `core/store/tests/store.rs`: create/list/load/append/rename/model/thinking/delete persist with the `outcome`; concurrent writes keep accepted messages; failed replacement leaves the old file.
- `core/server/tests/runtime.rs`: the `AgentSpec` carries an empty tool list, no replacement choice and the appended prompt; the no-tools contract means no tools; abort settles once, timeout is saved, and the process stops.
- `core/server/tests/http.rs`: all collection, thread, context, message, stream and abort routes; exact query bodies and responses; bounds; create failures; and every terminal outcome.
- `core/server/tests/http.rs`: retry after a failed turn saves no second human message; retry with nothing to retry or with different text is 409 and saves nothing.
- `ui/src/api/client.test.ts`: route paths and bodies, including `"retry": true` only when asked, tail pages, all SSE events and outcomes, and short or malformed streams.
- `ui/src/state/models.test.ts` and `ui/src/state/modelPrefs.test.ts`: search, grouping, labels, badges, recents, favourites, and failure notes shared through `aic.models`.
- `ui/src/state/projectChat.test.ts`: send cases prove empty text, an active send and IME composition block a second Enter; normal text starts one send.
- `ui/src/state/projectChat.test.ts`: stream cases prove deltas accumulate, every terminal event settles once, and a stream ending without one becomes an error.
- `ui/src/state/projectChat.test.ts`: paging proves older 50-message pages merge once and preserve order; Retry proves the same text is sent without a second failed human message.
- `ui/src/state/projectChat.test.ts`: wording proves the empty copy and quick prompts promise only supported actions and never name the underlying engine.
- `npm run build` and `npm test` in `ui/`: the UI type-checks, builds and passes the focused User Chat tests.
- By hand in a browser: the lead agent checks Markdown and code rendering, keyboard focus visibility, copy controls, and the layout in the narrow panel with screenshots against the stand-in engine.

## Decisions

- 2027-01-02 [must] The User Chat model picker is available before an active thread exists. Selecting a model when no thread exists creates the implicit chat and saves the model to that thread; sending first text remains valid and creates the same thread if no model was selected.
- 2027-01-02 [active] Pi `ECONNRESET` provider-connection failures are surfaced as the model's provider error text and retried by Pi; they are not rewritten as an app/SSE transport failure.
- 2026-12-20 [active] Replace docked `Main` chat on the right with a project-scoped multi-thread assistant chat (VS Code style) so `aic` is self-contained while staying controllable by external agents via the `aic` CLI.
- 2026-12-20 [must] Project chat threads live in `<project>/chats/*.json` and are strictly separate from canvas worker cards and `Main`'s task session.
- 2026-12-21 [active] The right-side Project Chat model selector shares `aic.models` (`modelPrefs`) with the card model picker so recently selected and favourited models stay in sync across both. Model selection sits in the composer footer to keep the narrow header readable.
- 2027-01-01 [must] User Chat is read-only except for the server-owned create-card action. We remove the stop, reset, media and wait promises rather than giving the text model tools, because the old prompt advertised actions that no server route interpreted and a prompt alone cannot make repository access safe. The human chose this behaviour; stop and reset remain available from the cards themselves and from the `aic` command.
- 2027-01-01 [active] Saved threads are complete and persistent, while model context is bounded. The human can read old history in pages, but old messages are not silently deleted to fit a model call.
- 2027-01-01 [active] Each SSE record sends the same name in `event:` and in JSON `type`, so the page and command line keep working while each side is updated.
- 2027-01-01 [active] Retry uses an explicit flag rather than guessing from repeated text. This keeps one human message for each attempt the human actually typed.
- 2027-01-01 [must] User Chat uses the same append-only prompt policy as cards. See [prompts](./prompts.md).

## Open questions

- Not verified against the real engine: how does the engine's own prompt behave when Grid's no-tools User Chat prompt is appended after it? The `AgentSpec` unit contract and engine-option translation also need a real-engine check.
