# Task: m6-10-ui-cards-chat

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [ui](../flows/ui.md) (steps 6 card part, 7, 8, 9, 13, 14, 15, 16, 17, 18, 24 big-card part, 25, 26)
**Depends on:** m6-09-ui-shell-theme

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

The cards and everything opened from a card look and behave like an office tool: a card's face is readable at a glance, the big card view uses its space, the card chat has one attach control and labelled reasoning controls, the side panels share one look, the model and prompt dialogs have proper loading, empty and error states, and destructive actions confirm. Nothing a card can do today is lost.

## Background

Task m6-09 already did the frame: the product name, the Settings and Project menus, the toolbar, the canvas strip, the status bar, and a Light / Dark / System theme driven by CSS variables in `ui/src/index.css`. This task brings the cards up to the same standard. The ui flow's review notes list what was wrong: tiny state pills, a long error cut with an ellipsis, icon-only buttons with no names, two attach controls in the card chat, an unlabelled reasoning switch, wide empty margins in the big view, four cramped context tabs with a button that looks disabled, a large empty model list, and a Media Viewer card titled with a raw temp path.

## Files

Create or change only these:

- `ui/src/cards/Card.tsx`, `CardModal.tsx`, `PlanPanel.tsx`, `ActivityPanel.tsx`, `ScriptsPanel.tsx`, `ContextPanel.tsx`, `MediaViewerCard.tsx`.
- `ui/src/chat/CardChat.tsx`, `ChatRows.tsx`.
- `ui/src/dialogs/PromptDialog.tsx`, `ModelDialog.tsx`, `CardSettingsDialog.tsx`, `FolderPickerDialog.tsx`.

Do not touch:

- `ui/src/cards/Board.tsx`, everything in `ui/src/shell/`, `ui/src/index.css`, `ui/index.html`: done in m6-09. If a colour token you need is missing, stop and say which.
- `ui/src/chat/ProjectChatThread.tsx`, `ui/src/chat/convert.ts`, `ui/src/state/*`, `ui/src/api/*`, generated files under `ui/src/components/`.
- `ui/src/cards/ResourceCard.tsx`: nothing imports it; leave it as it is.
- Any test file, any flow file, anything under `core/`.

## Interface

Every component keeps its export name and props, so `Board.tsx`, `App.tsx` and the drawers keep working unchanged. `ui/src/state/format.ts` already has the token, speed and model-name formatters; use them.

## Rules

- Every function a card has today stays reachable. List in your plan where each card control and each big-view control goes.
- Theme tokens only; no fixed colour. Both themes must read well: check each file for hard-coded dark colours.
- No text names the underlying engine product. A notice from the engine is shown as the server sends it; the page does not rewrite it. Provider error text stays word for word.
- One stop control at a time; one attach control; reasoning is one labelled group.
- Destructive actions (Remove card, Stop agent, New session, delete a media file) are styled as such, ask first, name what is affected and say what is kept.
- Every icon-only control has an accessible name and a tooltip; state and errors are never shown by colour alone; a long error can be read in full.
- Raw absolute paths are not used as a title; show a short label and keep the full path in a tooltip or a copyable field.
- Work in stages and keep the build green after each: (1) the card face, (2) the big card view and its panels, (3) the card chat and its rows, (4) the dialogs and the media viewer.
- Do not run a formatter over files outside this list.

## Out of scope

- The frame, the toolbar, the menus, the theme (m6-09). The User Chat panel (m6-08).
- New features: no new panels, no new actions.

## Check

Run from the repo root:

```
cd ui
npm test
npm run build
```

Done means vitest reports every test passed and the build ends with `built in`. The lead agent then checks each screen by eye with screenshots at 1440x900 and 1024x700 in both themes.

## Your plan

### Stage 1 — Card face

- [x] Rework `ui/src/cards/Card.tsx` as the compact, stable-order card face: name/created-by marker first; state and device next; live activity, last model error, last reply, or `Ready` next; plan/worker summary next; tokens and speed; model/route and reasoning in the footer.
- [x] Keep state and device textual, same-sized badges. Display `This machine` for the local device and retain the full device/model values in tooltips.
- [x] Preserve the full error text for the big view while making the compact error a readable, wrapped two-line summary with no unexplained ellipsis; never let colour be the only state/error signal.
- [x] Make every compact-card function remain reachable under the control placement in the table below, with tooltips and accessible names on icon-only controls.

### Stage 2 — Big card view and panels

- [x] Rework `ui/src/cards/CardModal.tsx` so the 1440 px view uses the existing ~90vh modal with a readable left chat column and a consistent 340 px accordion stack on the right; at 1024 px stack the chat (about 48vh) above the full-width panels rather than compressing both columns.
- [x] Keep the compact and big headers to name, textual state/device, model/route, reasoning, tokens/speed and secondary actions; do not repeat technical values as the main heading.
- [x] Put the one run stop in `CardChat`; leave `New session`, Start, the labelled Actions menu and close controls in the modal header. Make New session always confirm, use a destructive confirmation, name the card, and say notes, plan and scripts stay.
- [x] In `PlanPanel.tsx`, keep the shared accordion treatment, textual/icon states, updated time and expandable task/assignment text; preserve plans and show load failures inline.
- [x] In `ActivityPanel.tsx`, keep newest-first lazy details, bounded wrapped command/output, copy controls and active output. Centralise Stop run in the chat so the big view never has duplicate stop controls.
- [x] In `ScriptsPanel.tsx` and `ContextPanel.tsx`, use the same accordion header height/icon/chevron/badge style; keep failures inline. Keep Context tabs as Notes, Detail, Plan and Shared memory, using a wrapping/grid treatment at narrow widths, with useful per-tab loading, empty and error/Retry states.

### Stage 3 — Card chat and rows

- [x] Rework `CardChat.tsx` around one attachment entry, one labelled **Reasoning** group (enable switch, level select, and labelled **Show reasoning** control), and one visible **Stop run** control while a run is active.
- [x] Preserve the assistant-ui external-store runtime and the worker-card lock: the **Enable direct chat** block and its existing warning remain the only way to unlock a worker composer, and unlocking still happens per card.
- [x] Keep attached-file chips removable and message sending unchanged; hide assistant-ui's duplicate cancel control and the waiting row's duplicate stop button.
- [x] In `ChatRows.tsx`, preserve provider error text word for word and the newest error's Change model/Retry actions; preserve server-sent notices as given, with warning icon/text rather than colour alone, and keep the timed waiting warning.

### Stage 4 — Dialogs and media viewer

- [x] Rework `PromptDialog.tsx` to show explicit loading, load-error/Retry and save states; clearly label the append-versus-replace choice, explain what the switch changes, and keep the full prompt read-only and readable.
- [x] Rework `ModelDialog.tsx` for four distinct states: loading, successful empty/no search results, load error/Retry, and saved-model-not-in-list. The saved value will be a copyable bounded field; a reload starts fresh; Save remains disabled unless a valid model or effort changed.
- [x] Give `ModelDialog.tsx` a content-height-bounded list rather than a permanently large empty area, and retain search, free-only, favourites, recent, current marker, upstream/free badges, and failure text.
- [x] Rework `CardSettingsDialog.tsx` and `FolderPickerDialog.tsx` for consistent field/help styling and inline loading, empty and error/Retry presentation without changing their exports or props.
- [x] Rework `MediaViewerCard.tsx` to use a friendly folder/file label first, keep any absolute path in a labelled field/tooltip/copyable detail, preserve all preview/play/list/open/previous/next functions, show folder and preview failures without hiding the list, and confirm deletion with a destructive, scope-specific dialog that says other files stay.
- [x] Build each stage green, and then run the brief's check commands from `ui/`: `npm test` followed by `npm run build`; paste the real output into the Result section.

#### Control placement

| Current control | Location after the change | Visible label | Presentation |
| --- | --- | --- | --- |
| Whole compact card / Open | Compact footer | Open | Visible icon button with `Open` tooltip/accessible name; clicking the face still opens it |
| Start | Compact footer; big-view header for a stopped/failed card | Start | Visible secondary action |
| Stop run | Compact footer while stopped is not applicable; big view's chat header while running | Stop run | Visible; there is exactly one in the current big view |
| Device picker | Compact header and big-view header | `This machine` or device name | Visible text-sized control with Switch device tooltip |
| Model/reasoning footer link | Compact footer and big-view metadata row | Model label plus reasoning | Visible button/link style |
| Compact Actions trigger | Compact footer | Actions | Visible icon-only, tooltip and accessible name |
| Big-view Actions trigger | Big-view header | Actions | Visible icon-only, tooltip and accessible name |
| System prompt | Actions menu in compact and big views | System prompt | Visible menu item |
| Model | Actions menu in compact and big views | Model | Visible menu item; the metadata link also reaches it |
| Settings | Actions menu in compact and big views | Settings | Visible menu item |
| Stop agent | Separated destructive group in Actions in compact and big views | Stop agent | Visible destructive menu item; confirmation names card and says chat/files stay |
| Remove | Separated destructive group in Actions in compact and big views | Remove card | Visible destructive menu item; confirmation names card and says files/chat stay |
| New session | Big-view header only | New session | Visible secondary action; destructive confirmation always appears |
| Dialog close/Escape | Big view and all dialogs | Close | Icon/keyboard close |
| Plan/Scripts/Activity/Context accordion triggers | Big-view right stack (full-width stack at 1024 px) | Section name and count/badge | Visible accordion buttons |
| Plan task/assignment expansion | Inside Plan | Task text | Visible text button with chevron |
| Activity row details and copy | Inside Activity when opened | Expand, Copy, Command/Arguments, Output | Visible labelled controls; rows stay lazy |
| Activity running-tool Stop buttons | Big view | Stop run | Removed from rows; same action stays at the central chat Stop run |
| Context tabs and promote field | Inside Context | Notes, Detail, Plan, Shared memory, Save to context | Visible controls |
| Error-row actions | Card chat | Change model, Retry | Visible only on newest provider error; Retry disabled while running |
| Composer send | Card chat | Send | Existing assistant-ui visible labelled control |
| Attachment input/chips | Card chat composer toolbar | Attach file; attachment name/remove | One visible Attach file entry; remove chips remain labelled |
| Waiting-row stop | Card chat | Stop run | Row no longer has its own stop; it uses the one chat-header control |
| Worker lock | Card chat | Enable direct chat | Visible only while locked, with the existing warning |
| Model-dialog controls | Model dialog | Search models, Free only, favourite, group expand, Cancel, Save | Existing visible controls |
| Prompt/settings/folder controls | Their dialogs | Existing field actions, Cancel, Save/Select | Visible, non-destructive |
| Media folder controls | Media compact card/dialog | Browse folder, Load folder, Go/Select folder, Open, Prev/Next | Visible labelled or tooltip/accessibly named controls |
| Media delete | Expanded media viewer | Delete `<file>` | Destructive control, with an explicit confirmation naming the file and saying other files stay |

#### Card face order and chat detail

- Name/created-by marker, then state and device with text and icons where useful.
- Summary next: live activity/tool summary while running; otherwise last model error; otherwise first line of last reply; otherwise `Ready`.
- Plan progress and worker counts next.
- Tokens, live/last speed, Start/Stop/Open/Actions, then route-preserving model label plus reasoning last. A long error wraps to at most two lines on the compact face and is shown in full in the big-view error row.
- The chat has exactly one **Attach file** control and one **Reasoning** field group: an enable switch, the Default/Off/Minimal/Low/Medium/High/Extra high/Max level select, and a visible **Show reasoning** control. It has one **Stop run** control, and the worker **Enable direct chat** lock remains unchanged.

#### Hard-coded colour inventory and replacements

| File and class | Replacement token |
| --- | --- |
| `PlanPanel.tsx`: `text-emerald-500`, `text-amber-500` | `text-chart-2`, `text-chart-3` |
| `ActivityPanel.tsx`: `text-emerald-400` (success/diff additions) | `text-chart-2` |
| `ActivityPanel.tsx`: `text-rose-400` (removals/errors) | `text-destructive` |
| `ChatRows.tsx`: `border-amber-500/50`, `text-amber-300`, `text-amber-400` | `border-chart-3/50`, `text-chart-3` |
| `ModelDialog.tsx`: `text-amber-400` | `text-chart-3` (retain `fill-current`) |
| `MediaViewerCard.tsx`: `bg-black/40` | `bg-muted/40` |
| `MediaViewerCard.tsx`: video `bg-black` | `bg-background` |
| `MediaViewerCard.tsx`: PDF/HTML `bg-white` | `bg-background` |

All other existing colours in the listed files already use theme tokens; `primary`, `destructive`, `muted`, `border`, `background`, `foreground`, `card`, and chart tokens provide both palettes.

#### User-visible strings to change

- Lowercase raw card states and `model error` become sentence-case `Idle`, `Stopped`, `Running`, `Failed`, and `Model error`; the local badge/options become `This machine` instead of `local`/`local (This machine)`.
- `Card actions` becomes the labelled menu name `Actions`; `Remove` becomes `Remove card`; destructive confirmation titles name the card: `Stop agent for “<name>”?`, `Remove card “<name>”?`, and `Start a new session for “<name>”?`.
- Chat `Thinking` becomes `Reasoning`; `Enable thinking` becomes `Enable reasoning`; `Thinking level` becomes `Reasoning level`; `Hide/Show thinking in chat` becomes `Hide/Show reasoning`; all duplicated `Stop` actions become the single `Stop run`.
- Context's outer `Context & Shared Memory` becomes `Context`; its dynamic empty copy becomes tab-specific (`No notes saved yet.`, etc.), and read failures get `Could not load <tab>` plus `Retry`.
- Prompt choice becomes `Replace the base prompt`, with help: `Off appends this card's prompt to the base prompt; on replaces it.` The read-only block becomes `Full prompt sent to the engine`.
- Model states get `Loading available models…`, `Could not load available models` with `Retry`, `No available models were returned.` plus the count/provider-sign-in direction, `No models match these filters.`, and `Saved model unavailable` with `The saved model is not in the current list.`; the raw model ID remains secondary and copyable.
- Media's generic `Media Viewer` becomes a short folder/file label (falling back to `Media`); `No media, HTML, or text files found.`/`No media files in this folder.` become `No supported files in this folder.`; deletion confirmation says `Delete “<file>”?` and states that only that file is removed. Preview/folder failures get a nearby `Retry`.
- Folder-picker and dialog fallback failures keep the server error when present and add specific fallbacks such as `Could not open this folder` rather than generic or silent states.

#### Questions / things that look wrong

- The flow requires the successful model-empty state to *link* to machine Settings for provider sign-in, but `ModelDialog`'s fixed props provide no navigation callback and this task forbids touching `shell/`. I will make the direction explicit in the dialog unless the lead provides an existing in-scope event/route contract for opening Settings.
- The flow introduction claims `ChatRows.tsx` currently makes engine notices neutral, but the implementation renders notice text as received and does not rewrite it. That implementation matches the brief and the 2027-01-01 decision, so I will not add product-name translation.
- The flow's Activity requirement says one Stop action while the panel is closed, but the task rule says one Stop control at a time. I will preserve the function at the central chat **Stop run** and remove per-row/panel duplicates; no function is lost.
- No colour token appears missing for the planned work. No questions remain about the four-stage implementation otherwise.

## Review of plan

Approved. Answers to the three questions:

1. Model dialog, empty list. `ModelDialog` keeps its props, so it gets no callback into Settings. The empty state says in words where to go: "No models are available. Open Settings, then Provider sign-in, to add a provider or gateway." plus a Retry button that reloads the list. No link and no new prop.

2. Notices. There is no conflict to resolve in the page: the server already sends engine notices in neutral words (done in an earlier task), so `ChatRows.tsx` shows a notice's text exactly as it arrives and rewrites nothing. The older note in the flow describes what the page showed before that server change.

3. Stop. Inside the big card view there is ONE control that stops a run: "Stop run" in the card chat while a run is in progress. The Activity panel shows which tools are running and their output so far, and does not repeat a Stop button; the function stays reachable through the chat's Stop run. The flow's two sentences disagree on this and the lead agent reports it to the human; follow this answer.

Also: keep the "Enable direct chat" lock on worker cards and its warning as they are today.

## Result

```text
> ui@0.0.0 test
> vitest run

 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-grid/ui

 Test Files  16 passed (16)
      Tests  204 passed (204)
   Start at  18:06:23
   Duration  1.38s (transform 34%, import 34%, tests 21%, worker 10%)

> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3401 modules transformed.
rendering chunks...
computing gzip size...

[plugin builtin:vite-reporter] 
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions.codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 1.02s
```

`npx oxlint` on all 13 changed UI source files exited 0 with no output.

## Handover

Done:

- Compact cards use a stable face order, sentence-case textual state/device, wrapped error summaries, token/speed formatters, token-only colours, and accessible Start/Open/Actions controls.
- The big view is two columns at 1440 px and stacked at 1024 px. Panels share accordions; Plan, Activity, Scripts and Context have useful inline loading/error/Retry states.
- Card chat has one Attach file entry, one labelled Reasoning group, one Stop run, unchanged worker-chat lock/warning, and unchanged provider/notice text.
- Prompt, model, card settings and folder dialogs have explicit loading/error/empty/help treatment. Model missing/empty states are copyable or retryable without a new prop.
- The media viewer uses friendly labels, keeps paths in labelled fields, preserves the file list after preview/folder failures, and confirms file deletion.
- Every hard-coded colour in the task files was replaced with a light/dark token.

Left:

- The lead agent still needs the requested by-eye screenshots at 1440x900 and 1024x700 in both palettes, plus keyboard/menu/dialog checks. No implementation issue remains known.

Surprised:

- assistant-ui supplies its own attachment and cancel controls, so the card chat needed explicit class hiding to enforce the one-control rule.
- The final Stop decision intentionally leaves Activity without a Stop duplicate; all abort access is through Card chat.

Control handover for visual checks:

- Compact card face: name/created marker -> state + device -> activity/error/reply/Ready -> plan/workers -> tokens/speed + Start/Open/Actions -> model/route + reasoning.
- Compact footer: Start appears when stopped/failed; Stop run appears while running; Open opens the big view; Actions opens System prompt, Model, Settings, then destructive Stop agent and Remove card.
- Compact/big device picker: header, labelled `This machine` or device name; it still changes the card device.
- Big header: name/state/device/model/reasoning/tokens/speed, New session (always confirmed, destructive), Start when available, labelled Actions, and dialog close/Escape.
- Actions menu in both views: System prompt, Model, Settings; separated destructive Stop agent and Remove card. Both confirmations name the card and say what stays.
- Big chat: one Stop run in the run banner; one Attach file in the lower toolbar; one Reasoning group with Enable, level and Show/Hide reasoning; error-row Change model/Retry; worker lock and warning unchanged until Enable direct chat.
- Big side stack: Plan, Activity, Scripts and Context accordions. Plan text expands in place; Activity exposes active output, details and copy but no Stop duplicate; Scripts show Shared status; Context tabs are Notes/Detail/Plan/Shared memory with Save to context.
- Prompt dialog: Card prompt, Replace the base prompt explanation, read-only full prompt, loading/error Retry, Cancel/Save.
- Model dialog: Search, Free only, favourites/groups, current marker, effort, loading/empty/error Retry/saved-model copy banner, Cancel/Save.
- Card settings: Name, Device, Working folder, Tools, Reasoning effort, running-device warning, Cancel/Save.
- Folder picker: Parent, path, Go, filter, folder rows, current path, Cancel/Select folder, loading/empty/error Retry.
- Media compact/viewer: Browse, Load folder, file list, Open, Previous/Next, delete; raw path stays in the labelled folder field. Delete confirmation names the file and says other files stay.
