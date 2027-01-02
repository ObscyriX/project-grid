# Task: m7-02-prompts-ui

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2-flash
**Flow file:** [prompts](../flows/prompts.md)
**Depends on:** m7-01-prompts-core (API response and route shape only)

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. The UI tests already exist and are the contract. Do not edit them or the flow.

## Goal

The page offers one prompt editor at machine and project scope. It clearly distinguishes defaults, edits and locked tool-dependent text, protects unsaved drafts, and the card prompt dialog no longer offers to replace the engine's prompt.

## Background

This is a React/TypeScript Vite UI. `ui/src/api/` is the only code that calls the server, `ui/src/state/` owns pure logic, and dialogs are thin React views. The prompt routes and JSON shape are implemented by m7-01.

## Files

Change only:

- `ui/src/api/types.ts`: prompt section, catalog and response types; remove `replace_system_prompt` from `Card` and `CardPatch`.
- `ui/src/api/client.ts`: global/project prompt GET, PUT and DELETE methods.
- `ui/src/state/prompts.ts`: pure badges, reset labels, default/lower-level view and unsaved-close decisions.
- `ui/src/dialogs/PromptsDialog.tsx`: one dialog for a global or one-project scope.
- `ui/src/dialogs/PromptDialog.tsx`: remove the replace switch, keep the own and full added prompt, and link to Project prompts.
- `ui/src/shell/App.tsx`: mount/open **Agent prompts** from machine Settings.
- `ui/src/cards/Board.tsx`: mount/open **Project prompts** from the Project menu.

You may change only files under `ui/src/` that are required by those entry points. If another file is needed, stop and report why before editing it.

Do not touch:

- Any test or flow file.
- `core/`, `README.md`, `skills/`, `context/plan.md`.
- Any task brief except this brief's Result/Handover.
- Card chat, model picking or unrelated UI.

## Interface

The server and client use:

```ts
export type PromptSectionKey =
  | 'ask_first'
  | 'memory'
  | 'notes'
  | 'scripts'
  | 'user_chat'
  | 'tools'
  | 'safety'
  | 'worker_limits'
  | 'handoff'
  | 'devices'
  | 'new_cards'
  | 'user_chat_actions'

export type PromptSource = 'default' | 'global' | 'project'

export interface PromptSection {
  key: PromptSectionKey
  title: string
  help: string
  editable: boolean
  placeholders: string[]
  default_text: string
  global_text: string | null
  project_text: string | null
  source: PromptSource
  text: string
}

export interface PromptCatalog {
  sections: PromptSection[]
}
```

`Api` and `createApi` expose:

```ts
globalPrompts(): Promise<PromptCatalog>
projectPrompts(project: string): Promise<PromptCatalog>
saveGlobalPrompt(key: PromptSectionKey, text: string): Promise<PromptSection>
resetGlobalPrompt(key: PromptSectionKey): Promise<PromptSection>
saveProjectPrompt(
  project: string,
  key: PromptSectionKey,
  text: string,
): Promise<PromptSection>
resetProjectPrompt(
  project: string,
  key: PromptSectionKey,
): Promise<PromptSection>
```

The pure module exports:

```ts
type PromptDialogScope = 'global' | 'project'

promptBadge(
  section: PromptSection,
  scope: PromptDialogScope,
): 'Default' | 'Edited' | 'Edited for this project' | 'Locked'

promptResetLabel(
  section: PromptSection,
  scope: PromptDialogScope,
): 'Reset to default' | 'Use the all-projects text'

promptViewText(section: PromptSection, scope: PromptDialogScope): string
hasUnsavedPromptChanges(saved: string, draft: string): boolean
shouldConfirmPromptClose(dirty: boolean): boolean
```

`PromptsDialog` takes:

```tsx
export function PromptsDialog(props: {
  open: boolean
  onOpenChange: (open: boolean) => void
  project?: string
}): JSX.Element
```

## Rules

- Never change a test or flow file. Stop and say so if one looks wrong.
- Add no dependency.
- Keep all decision logic in `ui/src/state/prompts.ts`; the dialog remains a thin React view.
- Each section shows title, one-line help and badge.
- Locked sections are visibly read-only but show representative text.
- Editable sections show an editor, **Save**, and **Reset to default** or **Use the all-projects text**.
- The lower-level/default view is readable. Blank text stays blank and means the section is off.
- Unknown placeholder braces and all other draft text are sent unchanged; the server returns validation errors.
- Ask before closing unsaved edits.
- State plainly that the engine's own prompt is always sent first and cannot be shown.
- Never name the underlying engine product in visible text.
- Machine Settings opens **Agent prompts** for all projects. Project menu opens **Project prompts** for one project.
- The card Prompt dialog keeps only the card prompt and read-only full Grid-added prompt, and links to **Project prompts**.
- Use existing theme tokens and shadcn/ui controls. Work at 1024 px and with keyboard focus.
- Do not touch `README.md` or `skills/`.

## Out of scope

- Core/server routes and prompt semantics.
- New browser storage, drag layouts, or unrelated Settings work.
- Editing locked prompt text or showing the engine's private built-in prompt.

## Check

Run from `ui/`:

```powershell
npm test
npm run build
```

Done means every Vitest case passes and the TypeScript/Vite build completes with `built in`.

## Your plan

- [x] Extend `ui/src/api/types.ts` and `ui/src/api/client.ts` with prompt section/catalog types and all global/project GET, PUT, DELETE methods; remove `replace_system_prompt` from `Card` and `CardPatch`, and remove no prompt/API behavior outside the listed UI entry points.
- [x] Implement the pure prompt helpers in `ui/src/state/prompts.ts`, including exact badge/reset/view/unsaved/close decisions while preserving blank text and unknown braces unchanged.
- [x] Replace the switch-based card prompt behavior in `ui/src/dialogs/PromptDialog.tsx`: keep the card `prompt.md` editor and read-only Grid-added/full prompt, remove replace controls and PATCH payloads, state that the engine's prompt is always first and cannot be shown, and add a **Project prompts** action.
- [x] Add `ui/src/dialogs/PromptsDialog.tsx` as the one-scope editor with this layout:
  - At 1024 px, use a fixed/scrollable section rail about 224 px wide and one editor pane in the remaining dialog width (dialog about 992 px maximum, capped at the viewport), with a header, 12-section scroll area, and sticky footer.
  - At 1440 px, use a wider 260-280 px section rail and a larger editor pane, with a maximum dialog width around 1200 px and a viewport-bounded height around 80-85vh.
  - In both sizes, the section rail/list scrolls independently; title/help/badge stay visible in the editor header; the editor, lower-level/default preview, Save, reset, and validation state remain inside the current pane.
  - Render all 12 server-returned sections in assembly order, visible badges, read-only locked representative text, and a readable blank-off/default/lower-level view. This will use only existing theme tokens and shadcn controls with keyboard focus and independent pane scrolling.
- [x] Keep unsaved edits protected in both navigation and close paths:
  - Maintain one saved text and draft text per section, and mark a section dirty from `hasUnsavedPromptChanges(saved, draft)`.
  - On section selection, if another/active draft is dirty, call `shouldConfirmPromptClose(true)` as the shared discard confirmation decision; cancelling stays on the current section and retains its draft, while confirming discards that draft and switches.
  - On outside/Escape/close-button/Cancel close, check all section drafts rather than only the selected section; cancelling close keeps the dialog and all drafts, while confirming closes and discards in-memory drafts.
  - Disable close/re-navigation while a save or reset is in flight, and ensure successful save/reset replaces the saved/draft pair and refreshes the catalog.
- [x] Put save/reset/load/API errors directly in the active section pane next to that section's controls/editor (keyed by section key), not only in a dialog-wide footer; load/catalog errors are shown at the dialog top and retriable. Preserve server `ApiError.message`, including missing placeholders, 8,000-character/locked-key errors, and disk/JSON failures.
- [x] Wire `ui/src/shell/App.tsx` to mount/open **Agent prompts** in machine Settings, and `ui/src/cards/Board.tsx` to mount/open **Project prompts** in the Project menu for `detail.project.id`.
- [x] Prevent stacked prompt dialogs: make the card dialog's **Project prompts** link close only the card Prompt dialog, leave the big card view open underneath, and open the project-scoped `PromptsDialog`; do not render/open a second prompt dialog while the card dialog is active. Ensure machine/project entry points each hold only their own single `PromptsDialog` open state.
- [x] Leave tests and flow files unchanged. Add no dependencies. Validation attempted: prompt contracts pass 38/38; full `npm test` and `npm run build` are blocked only by the parallel `running.test.ts` suite, with real output pasted under **Result**.

## Questions

- The brief does not say whether switching away from an unsaved section should first ask or should retain the draft invisibly and ask only on dialog close. I plan to ask on switch, preserve the draft if the user cancels, and discard it only if the user confirms switch; this uses the existing pure close decision for the confirmation branch.
- The card Prompt dialog can be opened from both a normal card menu and the expanded card modal. The plan is to close the card modal plus the card Prompt dialog before opening Project prompts; please correct this if Project prompts is intended to remain over the expanded card view.

## Brief or flow issues

- No test or flow contradiction is visible: the prompt cases require all listed route shapes and pure decisions, and the flow explicitly says to keep 12 assembly-order sections and never expose the engine's private prompt.

## Review of plan

Approved, with these answers and corrections.

1. Switching section never asks and never discards. Each section keeps its own draft, and the section list marks a section with an unsaved draft (text, not colour alone). Ask only when the dialog closes, and name how many sections have unsaved edits.
2. Project prompts opened from a card closes only the card's Prompt dialog. The big card view stays open underneath, and focus returns to it afterwards. If the card prompt itself has unsaved text, ask before closing it.
3. `ui/src/cards/Card.tsx` mounts PromptDialog, so it may be changed for this wiring only.
4. Keep the section list in the server's order, but show "Locked" sections with their badge so it is clear at a glance which ones can be edited.
5. A blank draft shows a plain hint before saving: "This section will be switched off."
6. After a save, say what happens to running cards: "Running cards use the new text after their current run."

## Result

Full Vitest run:

```text
RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-grid/ui

FAIL src/state/running.test.ts [ src/state/running.test.ts ]
Error: Cannot find module './running' imported from C:/Users/shuklava/Desktop/prWorkspace/project-grid/ui/src/state/running.test.ts

Test Files  1 failed | 17 passed (18)
Tests       210 passed (210)
Duration    1.84s
```

Vite build:

```text
vite v8.4.4 building client environment for production...
3403 modules transformed
✓ built in 1.08s
```

The build used `npx vite build --outDir .vite-build-check --emptyOutDir`; the isolated output was removed after the check. The only full-suite failure is the parallel `running.test.ts` suite because `./running` is missing. No task test or flow file was changed.

## Handover

Changed UI files:
- `ui/src/api/types.ts`
- `ui/src/api/client.ts`
- `ui/src/state/prompts.ts`
- `ui/src/dialogs/PromptsDialog.tsx`
- `ui/src/dialogs/PromptDialog.tsx`
- `ui/src/shell/App.tsx`
- `ui/src/cards/Board.tsx`

Entry points wired:
- Machine Settings -> **Agent prompts**.
- Project menu -> **Project prompts**.
- Card Prompt dialog -> **Project prompts**, closing only the card prompt dialog and leaving the big card view open.

Surprises/remaining issue:
- `ui/src/state/running.test.ts` is part of the parallel task and still imports missing `RunningSnapshot` and `./running`; it was not touched. Full `npm test` reports 210 passing prompt/unrelated tests plus that one failed suite. `npx vite build --outDir .vite-build-check --emptyOutDir` passes and reports `built in 1.08s`; the isolated output was removed.

Lead check, 2027-01-01 19:40: the coordination test that contradicted itself was corrected by its author and 25 of 25 pass. All other core tests pass (store 27, pi 86, server 102, cli 14, agent 2), 217 UI tests pass and the page builds. Used by hand in a browser at 1024x700 and 1440x900 against the stand-in engine: drafts, refused placeholder, save, project override, reset, card prompt and restart. Not checked against the real engine.
