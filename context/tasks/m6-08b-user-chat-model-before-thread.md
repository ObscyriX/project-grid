# Task: select User Chat model before first thread

**Status:** done
**Model:** mai-code-2
**Flow file:** [project-chats](../flows/project-chats.md)
**Depends on:** m6-06-ui-data, m6-08-ui-user-chat

## Goal

Allow the User Chat model picker to be used before the first thread exists. Selecting a model creates the first implicit thread and saves the model to it. Sending the first message without selecting a model still creates the thread normally.

## Files

Change:

- `ui/src/state/projectChat.ts`: add `canSelectChatModel` if needed for pure disable/availability logic.
- `ui/src/state/projectChat.test.ts`: test that model selection is available with no thread and blocked only by loading/sending.
- `ui/src/shell/ProjectChatPanel.tsx`: remove the `!activeChat` model-picker disable and create an implicit thread inside `changeModel` before calling the model route.

Do not touch:

- API route/client definitions.
- Server, card chat, or task state.
- Any provider or credential implementation.

## Rules

- Model selection does not create or send a message.
- The implicit thread title is `Chat <number>` using the same convention as `createNewChat`.
- The thread is added to the thread list immediately and becomes `activeChat`.
- A model saved with no thread is not silently lost.
- Loading or sending disables model selection; a missing thread alone does not.
- Existing active-thread model selection behavior remains unchanged.

## Tests

- `ui/src/state/projectChat.test.ts`: model picker availability and no-thread behavior.
- Browser: open User Chat in a project with no threads, open the model picker, select a model, and confirm a thread appears and retains the model.

## Check

```powershell
Set-Location ui
npm test -- --run src/state/projectChat.test.ts src/state/events.test.ts src/chat/convert.test.ts
npm run build
```

## Your plan

- [x] Confirm the implementation scope stays inside `ui/src/state/projectChat.ts`,
  `ui/src/state/projectChat.test.ts`, and `ui/src/shell/ProjectChatPanel.tsx`; do
  not alter API routes/client types, server code, provider code, card chat, or task
  state.
- [x] Define the model-picker availability rule in the pure User Chat state layer.
  The rule must allow selection when `activeChat` is absent and block selection
  while User Chat is loading or sending. Reuse an existing availability helper if
  one already expresses this rule; otherwise add `canSelectChatModel`.
- [x] Add focused pure-state tests for all availability boundaries: available with
  no thread, available with an idle active thread, blocked by loading, and blocked
  by sending. Keep existing send tests unchanged unless a shared helper signature
  requires a mechanical update.
- [x] Trace the current first-thread creation convention in `ProjectChatPanel.tsx`,
  especially `createNewChat`, and reuse its `Chat <number>` title and list/active
  selection behavior rather than duplicating a different naming rule.
- [x] Change `changeModel` so it first reuses `activeChat` when one exists.
  When there is no active thread, create one, add the returned chat to the visible
  thread list immediately, and make it active before attempting to save the chosen
  model.
- [x] Ensure selecting a model does not append or send a message. A later first
  send must use the already-created active thread and proceed through the existing
  send path without creating a second thread.
- [x] Preserve the existing API order for the no-thread case: create the implicit
  thread, then call the existing thread model route with the selected model. Use
  the persisted response, and do not overwrite newer active-thread state during
  the async operation.
- [x] Preserve the active-thread case exactly: selecting a model must still use the
  existing model-save call and update the selected thread only after a successful
  save, while retaining the existing inline failure behavior.
- [x] Remove the missing-thread-only disable condition from the rendered picker;
  keep loading/sending disable conditions and confirm keyboard/pointer access to
  the picker with no thread.
- [x] Add or retain an inline failure path for implicit-thread model saves. If
  creation succeeds but saving the model fails, the newly created thread must
  remain visible/active and the previous saved model (normally absent) must not be
  claimed as changed.
- [x] Run the brief's exact focused test command from `ui/`, then run
  `npm run build`. Record the real output below during the Result phase rather than
  treating a planned command as completed work.
- [ ] Manually verify the no-thread browser flow: open User Chat in a project with
  no threads, open the picker, select a model, observe one empty `Chat <number>`
  thread immediately, reload/revisit, and confirm the saved model remains selected.
  Also verify sending a first message without selecting a model still creates one
  thread normally.

### Questions and ambiguities

- Does “loading” mean only the model list/thread-loading state, or every loading
  state exposed by `ProjectChatPanel.tsx`? The checklist will mirror the current
  picker disable semantics and preserve all existing loading blocks; only the
  `!activeChat` block is to be removed.
- If implicit thread creation succeeds but the model PATCH fails, should the
  failure remain the visible selected picker value locally, or should the picker
  revert to the persisted value? The task's “does not silently lose” rule implies
  the thread must remain, but the flow says a failed save must not change the saved
  selection. Existing active-thread failure behavior should decide the local
  display.
- “A model saved with no thread is not silently lost” is slightly imprecise because
  this implementation has to create a thread before the route can save the model.
  Confirm that the required observable is that one persisted thread owns the
  selected model, not temporary storage of a detached global model.
- Should the availability helper take `(activeChat, loading, sending)` only, or
  should it intentionally accept no thread parameter because missing thread no
  longer affects availability? This will be chosen to match existing state types
  and avoid adding a misleading parameter.
- The task requests a browser check but gives only a CLI check command. The browser
  verification is therefore recorded as a separate manual acceptance check and is
  not represented as an automated test unless existing UI browser tooling already
  covers this interaction.
- The approved plan intentionally gives the availability helper no thread
  parameter. The task is now implemented and the brief's status records `done`;
  only the separate browser acceptance check remains manual.

## Review of plan

Approved on 2027-01-02.

## Result

```text
> ui@0.0.0 test
> vitest run --run src/state/projectChat.test.ts src/state/events.test.ts src/chat/convert.test.ts

 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-grid/ui

 Test Files  3 passed (3)
      Tests  64 passed (64)
   Start at  00:49:54
   Duration  425ms (transform 47%, import 25%, tests 17%, worker 10%)
```

```text
> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3409 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                                              1.43 kB │ gzip:   0.59 kB
dist/assets/geist-cyrillic-ext-wght-normal-DjL33-gN.woff2    7.42 kB
dist/assets/geist-vietnamese-wght-normal-6IgcOCM7.woff2      8.00 kB
dist/assets/geist-cyrillic-wght-normal-BEAKL7Jp.woff2        15.08 kB
dist/assets/geist-latin-ext-wght-normal-DC-KSUi6.woff2       16.51 kB
dist/assets/geist-latin-wght-normal-BgDaEnEv.woff2          29.40 kB
dist/assets/vendor-assistant-CcdakA0V.css                    0.96 kB │ gzip:   0.33 kB
dist/assets/index-BAdDnzIi.css                             143.65 kB │ gzip:  22.55 kB
dist/assets/rolldown-runtime-DqrI3NbM.js                     0.83 kB │ gzip:   0.46 kB
dist/assets/vendor-icons-p8eUqARJ.js                        29.12 kB │ gzip:   9.71 kB
dist/assets/vendor-radix-CTRjCRf1.js                        63.17 kB │ gzip:  17.98 kB
dist/assets/vendor-react-DOv9nMt0.js                       217.84 kB │ gzip:  67.89 kB
dist/assets/index-ff-JFAX1.js                              465.98 kB │ gzip: 126.97 kB
dist/assets/vendor-assistant-kcLjxfJP.js                   601.38 kB │ gzip: 181.14 kB

[plugin builtin:vite-reporter]
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions/codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 787ms
```

## Handover

Done:
- Added pure `canSelectChatModel(loading, sending)` availability logic and focused
  tests proving selection is available in the idle state and blocked while loading
  or sending.
- `ProjectChatPanel.tsx` now lets the picker open without an active thread. A
  selection creates an immediate `Chat <number>` thread, makes it active, then
  persists the model through the existing thread route without sending a message.
- Existing active-thread saves still use the same route and inline failure path;
  asynchronous model responses no longer replace a newer active thread.

Left:
- The requested browser acceptance check remains manual: select a model in an
  empty User Chat, reload to confirm the saved model, and verify a first text send
  still creates only one thread.

Surprised by:
- No thread argument is needed by the pure availability rule: thread absence is
  intentionally not a blocker, so `canSelectChatModel` models only loading and
  sending.
