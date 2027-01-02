# Task: m6-09-ui-shell-theme

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [ui](../flows/ui.md) (the header rules, steps 1, 5, 6 toolbar part, 10, 11, 12, 19, 20, 21, 22, 23, 24, 27, 28)
**Depends on:** m6-07-ui-dialogs, m6-08-ui-user-chat

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

The frame of the page looks and behaves like an office tool: one product name (Grid), a project toolbar that fits at 1024 px with the right panel open, a machine-wide Settings menu kept apart from the open project's settings, canvas controls that never cover a card, a readable status bar, and a Light / Dark / System theme. Nothing the page can do today is lost; things move, get clear labels and get proper states.

## Background

Screenshots of the page before this task are described in the ui flow's review notes: the brand reads "aic" in the sidebar and "Grid" in the top bar; eight equal toolbar buttons overflow and cut off "Add card" when the right panel is open; the canvas controls overlap the first card; the sidebar footer mixes project and machine settings; the page is dark only. Earlier tasks already built the pieces this one wires in: `EngineInstallDialog` and `ProviderLoginDialog` (`ui/src/shell/`, props `{ open: boolean; onOpenChange: (open: boolean) => void }`), `ui/src/state/theme.ts` (`resolveTheme`, `loadThemeChoice`, `saveThemeChoice`) and `ui/src/state/devices.ts` (`deviceCheckView`).

## Files

Create or change only these:

- `ui/src/shell/App.tsx`, `Sidebar.tsx`, `MainChatDrawer.tsx`, `TasksDrawer.tsx`, `ResourceBar.tsx`, `ServerDialog.tsx`, `DevicesDialog.tsx`, `SettingsDialog.tsx`, `ProjectDialog.tsx`, `GitPanel.tsx`, `ApprovalsBell.tsx`.
- `ui/src/cards/Board.tsx`: the project toolbar, the Project menu, the canvas control strip and the welcome text. Not how cards are laid out or drawn.
- `ui/src/index.css`, `ui/index.html`, `ui/src/main.tsx`: the two palettes as CSS variables, no forced dark class, the theme applied before first paint.
- `ui/src/components/ui/sonner.tsx`: toasts follow the chosen theme without `next-themes`.
- `ui/package.json`, `ui/package-lock.json`: remove `next-themes` only (`npm uninstall next-themes`, with `NODE_OPTIONS=--use-system-ca` set because of the company proxy). Add no package.

Do not touch:

- `ui/src/cards/Card.tsx`, `CardModal.tsx`, the panels, `MediaViewerCard.tsx`, `ui/src/chat/*`, `ui/src/dialogs/*`: task m6-10.
- `ui/src/shell/ProjectChatPanel.tsx`, `EngineInstallDialog.tsx`, `ProviderLoginDialog.tsx`, `ui/src/state/*`, `ui/src/api/*`, generated files under `ui/src/components/`, except `sonner.tsx`.
- Any test file, any flow file, anything under `core/`.

## Interface

- `ProjectChatPanel` takes no props and must stay mounted while the drawer is collapsed or on the Tasks tab, so a reply in progress is not lost.
- The `localStorage` keys stay: `aic.mainDrawerOpen`, `aic.mainDrawerTab`, `aic.mainDrawerWidth`, `aic.viewports`, `aic.models`, `aic.showThinking`; the theme uses `aic.theme` through `ui/src/state/theme.ts`.
- `Board.tsx` keeps its export and props, so `App.tsx` and the card components keep working.

## Rules

- Every function the page has today stays reachable. List in your plan where each toolbar button and sidebar-footer entry goes.
- Theme tokens only (`bg-background`, `text-foreground`, `border-border` and so on); no fixed colour in a component. Both palettes meet WCAG AA for text, badges and focus rings.
- No text names the underlying engine product. The page says Grid; storage keys and command names keep `aic`.
- Destructive actions are styled as such, ask for confirmation, name what is affected and say what is kept.
- Every icon-only control has an accessible name and a tooltip; status is never shown by colour alone; the resize handle works by keyboard.
- Work in stages and keep the build green after each: (1) theme and palettes, (2) application strip, Settings menu and sidebar, (3) project toolbar, Project menu and canvas strip, (4) dialogs' wording and states, status bar and drawer frame.
- Do not run a formatter over files outside this list.

## Out of scope

- The faces of cards, the big card view, the card chat, the model and prompt dialogs (m6-10).
- The inside of the User Chat panel.

## Check

Run from the repo root:

```
cd ui
npm test
npm run build
```

Done means vitest reports every test passed and the build ends with `built in`. The lead agent then checks every screen by eye with screenshots at 1440x900 and 1024x700 in both themes.

## Your plan

### Stage 1 — theme and palettes

- [x] In `ui/src/index.css`, keep the Light palette in `:root` and the existing dark values in `.dark`, ensuring both define the same token names: `--background`, `--foreground`, `--card`, `--card-foreground`, `--popover`, `--popover-foreground`, `--primary`, `--primary-foreground`, `--secondary`, `--secondary-foreground`, `--muted`, `--muted-foreground`, `--accent`, `--accent-foreground`, `--destructive`, `--border`, `--input`, `--ring`, `--link`, `--chart-1` through `--chart-5`, `--sidebar`, `--sidebar-foreground`, `--sidebar-primary`, `--sidebar-primary-foreground`, `--sidebar-accent`, `--sidebar-accent-foreground`, `--sidebar-border`, and `--sidebar-ring`.
- [x] In `ui/index.html`, remove the forced `<html class="dark">`. Add a small synchronous pre-paint script in the head that safely reads `aic.theme`, defaults missing/invalid/unreadable values to `system`, resolves System with `matchMedia('(prefers-color-scheme: dark)')`, and adds exactly the resolved `light` or `dark` class before the module runs. The script will only choose the initial class; React owns later changes.
- [x] In `ui/src/shell/App.tsx`, initialize a browser-only appearance choice from `loadThemeChoice`; derive the resolved theme with `resolveTheme`; save choices with `saveThemeChoice`; apply the resolved `light`/`dark` class in an effect; and while `system` is selected, subscribe to the operating system `change` event and resubscribe when the choice changes. Pass the resolved `light | dark` theme to `Toaster`.
- [x] In `ui/src/components/ui/sonner.tsx`, remove `next-themes` entirely, accept the resolved `theme` prop, and retain the token-based Sonner surfaces. In `ui/package.json` and `ui/package-lock.json`, remove only `next-themes` with the specified `npm uninstall` command and `NODE_OPTIONS=--use-system-ca`.

### Stage 2 — application strip, Settings menu, and sidebar

- [x] In `App.tsx`, turn the top strip into the machine/application strip: readable connection state, the `Approvals` button, and a labelled `Settings` menu. Do not repeat the project title or a product row here; the sidebar alone carries `Grid`.
- [x] Keep `projectDialog`, `networkOpen`, and `gitOpen` in `App.tsx`. Add App-owned `engineOpen` and `providerOpen` state, mount `EngineInstallDialog` and `ProviderLoginDialog`, and open them from the Settings menu. The menu items are `Appearance` (with `Light`, `Dark`, `System` choices), `Agent engine`, `Provider sign-in`, and `Network access`. Appearance updates the App theme state.
- [x] In `Sidebar.tsx`, change the visible `aic` brand to `Grid`, remove the project/machine footer and its callbacks, and keep New project and project switching. At 1024 px or below, initialize to the icon rail (while allowing expansion), with tooltips and accessible names for every rail action. Project settings/devices/network no longer originate here.
- [x] In `ApprovalsBell.tsx`, keep the existing tray and place only its labelled trigger in the application strip. Add a useful tooltip even though the button keeps an accessible name; status remains conveyed by text/count as well as badge colour.

Control placement:

| Control(s) | New place | Label / style |
| --- | --- | --- |
| Memory | Project menu, normal actions | `Memory` / menu item (secondary semantics) |
| Clone | Project menu, normal actions | `Clone` / menu item (secondary semantics) |
| Media | Board project toolbar; narrow overflow | `Media` / secondary |
| Refresh | Board project toolbar; narrow overflow | `Refresh` / secondary |
| Reset status | Separated `Reset` group in Project menu | `Reset status` / menu item with neutral, secondary styling |
| Reset chats | Separated `Reset` group in Project menu | `Reset chats` / destructive menu item |
| Git | Board project toolbar; narrow overflow | `Git` / secondary |
| Add card | Board project toolbar, always visible | `Add card` / primary |
| Zoom percentage | Reserved canvas control strip, status readout | e.g. `100%` / secondary, non-action status |
| Auto-arrange | Reserved canvas control strip; narrow canvas menu | `Auto-arrange` / secondary |
| Fit cards | Reserved canvas control strip; narrow canvas menu | `Fit cards` / secondary |
| Reset view | Reserved canvas control strip; narrow canvas menu | `Reset view` / secondary |
| Devices (old footer) | Project menu, project-scoped section | `Project devices` / menu item |
| Project settings (old footer) | Project menu, project-scoped section | `Project settings` / menu item |
| Network (old footer) | Application Settings menu | `Network access` / menu item |
| Approvals | Application strip | `Approvals` / secondary/ghost trigger |
| Agent engine (new) | Application Settings menu | `Agent engine` / menu item |
| Provider sign-in (new) | Application Settings menu | `Provider sign-in` / menu item |
| Appearance (new) | Application Settings submenu | `Appearance` with `Light`, `Dark`, `System` menu items |

- [x] Dialog state routing: today `settingsDialog`, `devicesOpen`, `networkOpen`, `projectDialog`, and `gitOpen` are all owned by `App.tsx`; `Sidebar.tsx` calls the first three and `Board.tsx` calls Git. Afterward, `networkOpen`, `projectDialog`, `gitOpen`, `engineOpen`, and `providerOpen` stay in `App.tsx`; because `Board.tsx` must keep its existing props, `SettingsDialog` and `DevicesDialog` move into `Board.tsx` with local `projectSettingsOpen` and `projectDevicesOpen` state and are triggered by Project menu items. The new machine dialogs keep their existing `{ open, onOpenChange }` interface. No dialog is moved into `Sidebar.tsx`, and no file outside the brief's list is touched.

### Stage 3 — project toolbar, Project menu, and canvas strip

- [x] In `Board.tsx`, keep the `Board` export and `{ onNewProject, onGit }` props. Group `Memory`, `Clone`, `Project settings`, and `Project devices` in a labelled `Project` menu, followed by a visually separated `Reset` group containing neutral `Reset status` and destructive `Reset chats`. Keep the existing logic/dialogs for memory, clone, and destructive confirmation.
- [x] Leave `Media`, `Refresh`, and `Git` as matching secondary toolbar actions and `Add card` as the only primary action. Keep the title visible and make disabled actions/tooltips describe why they are unavailable.
- [x] At 1024 px with the right panel open, the sidebar starts as a rail and the drawer stays at 360 px or less. In that constrained width, keep `Project` and `Add card` visible; collapse `Media`, `Refresh`, then `Git` in that exact menu order into one labelled `More project actions` menu. The existing `Project` menu remains independently reachable.
- [x] Replace the absolutely-positioned canvas buttons with a reserved horizontal strip above the canvas surface, so no card can sit underneath it. Keep the zoom percentage visible; at 1024 px with the right panel open, move `Auto-arrange`, `Fit cards`, then `Reset view` into a labelled `Canvas controls` menu in that order. On wider screens show the same order as buttons. `Fit cards` continues to call the viewport fitting path; do not treat it as layout mutation.
- [x] Preserve the existing fixed parent/worker drawing and viewport persistence. Change the no-project heading from `Welcome to aic` to `Welcome to Grid`.

### Stage 4 — dialogs, status bar, and drawer frame

- [x] Reword `DevicesDialog` without adding a new source of truth: use `deviceCheckView`/its readable label and detail instead of the current colour-only three-dot interpretation; keep Test/Edit/Remove labelled; make removal confirmation name the affected device while showing a visible reason when a card uses it; change local-device detail to `The Grid server runs here`; and use an implementation-neutral command placeholder.
- [x] Tighten the in-scope dialog states: preserve last good values on read/write failure, show each Git action's unavailable reason in visible help or a tooltip, keep existing reset confirmation scope/retained-data wording, and preserve Project/Server/Git loading, error, and disabled behaviour. Keep `Approvals`, Network warning/copy, Project, Settings, and Git controls keyboard-reachable with tooltips for icon-only controls.
- [x] In `ResourceBar.tsx`, switch from monospace/terminal presentation to the page font and explicit labels/tooltips. At narrow widths retain connection/activity and session cost in the bar, move CPU/RAM/disk/network readings into an expanded view, and mark a failed poll as stale while preserving the last successful reading.
- [x] In `MainChatDrawer.tsx`, retain the three exact local-storage keys, keep `ProjectChatPanel` mounted, add keyboard operation to the resize separator with announced bounds/current width, and clamp stored/default width to at most about 360 px at 1024 px. Keep the collapsed User Chat/Tasks actions labelled and keep the Tasks count visible.
- [x] In `TasksDrawer.tsx`, retain the task/plan/assignment content and update only frame-level density, focus/empty-state wording, or token styling needed for the revised drawer and theme. Keep the no-extra-API and existing task-count contracts.
- [x] Exact user-visible product/engine-name copy changes: `aic` in the sidebar becomes `Grid`; `Welcome to aic` becomes `Welcome to Grid`; the Devices SSH sample line `# aic connects with BatchMode=yes, so login must never ask:` becomes `# Grid connects with BatchMode=yes, so login must never ask:`; `Where the core runs` becomes `The Grid server runs here`; and the placeholder `node /home/dev/pi/dist/cli.js` becomes `Leave empty to use the agent engine on PATH`. Other internal `aic` keys and `.aic` command/path values stay unchanged, while generic `engine` / `agent engine` wording is retained as the approved neutral wording.
- [x] Run exactly `cd ui`, `npm test`, then `npm run build`; paste the real output into `## Result`.
- [x] Record completion, any remaining manual screenshot work, and surprises in `## Handover`.

### Questions

- [x] Should `Auto-arrange` remain a functional no-op/layout-confirmation for this task because the flow simultaneously says the fixed layout is always computed and forbids draggable/saved positions? The existing button currently calls the `Fit cards` operation, which disagrees with step 19's requirement that the two have different jobs.

### Looks wrong or inconsistent

- The brief says the `Board.tsx` props stay unchanged, so Project settings and Project devices state must move from `App.tsx` into `Board.tsx`; adding new Board callbacks would contradict that interface.
- The current sidebar has no live knowledge of the drawer's open state, and the drawer owns its open state under the required storage keys. I will make the narrow initial rail deterministic in `Sidebar.tsx` rather than duplicate or relocate that drawer state.
- `ui/src/shell/DevicesDialog.tsx` already has the contract state helper available in read-only `ui/src/state/devices.ts`, but duplicates its own dots/labels/version parsing. That is a flow/code disagreement to correct only inside `DevicesDialog.tsx`.
- The current palette has no Light `--link` value while the base layer consumes it; the plan above gives both palettes the same complete token set.

## Review of plan

Approved. Answer to the question and two notes.

1. Auto-arrange. Do not invent behaviour and do not remove the control. Cards are always laid out from the parent relation, so there is nothing to re-arrange today and the button already runs the same code as Fit cards. Keep `Auto-arrange` calling what it calls today, and give it an honest tooltip: "Cards are arranged automatically. This fits them in view." The disagreement between ui step 19 (two different jobs) and the code is reported to the human by the lead agent; it is not yours to settle.

2. Moving the Project settings and Project devices dialogs' open state into `Board.tsx` is right, since Board's props must not change.

3. `Welcome to Grid`, `The Grid server runs here`, and the other four strings are approved as listed. Check the page title in `ui/index.html` too.

## Result

Real output (the per-asset gzip table is omitted):

```text
> ui@0.0.0 test
> vitest run

 RUN  v5.1.2 C:/Users/shuklava/Desktop/prWorkspace/project-grid/ui

 Test Files  16 passed (16)
      Tests  204 passed (204)
   Start at  17:48:29
   Duration  1.15s (transform 39%, import 30%, tests 19%, worker 12%, environment 1%)

> ui@0.0.0 build
> tsc -b && vite build

vite v8.4.4 building client environment for production...
transforming...
✓ 3401 modules transformed.
rendering chunks...
[plugin builtin:vite-reporter]
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application.
✓ built in 763ms
```

`npx oxlint` on all changed TypeScript files completed with no findings.

## Handover

- Done: Light/Dark/System appearance, pre-paint selection, live System updates, and theme-aware toasts; the application Settings menu and project Project menu are wired; the sidebar footer is removed; project/device dialog ownership moved; canvas controls no longer overlay cards; 1024 px overflows are ordered menus; device status/removal, status bar, and keyboard drawer resizing were updated; product/engine copy was normalized; `next-themes` was removed.
- Left: the lead agent must run the manual screenshot and keyboard checks at 1440×900 and 1024×700 in Light and Dark, including the System/live operating-system change. No automated UI screenshot assertions were added.
- Surprised: `Auto-arrange` truly was just an alias for `Fit cards`; it remains that way as approved, with an explicit explanatory tooltip. The Board viewport synchronization effect could be removed because its render-time fallback already loads the correct per-project saved view.

Visual control handover:
- Application strip: `Approvals` remains in the header; labelled `Settings` opens `Appearance` (`Light`, `Dark`, `System`), `Agent engine`, `Provider sign-in`, and `Network access`.
- Sidebar: `Grid` is the only brand; `New project`, collapse/expand, and project rows remain; the old `Devices`, `Project settings`, and `Network` footer entries are gone.
- Project toolbar: `Project` opens `Memory`, `Clone`, `Project settings`, `Project devices`, then the separated `Reset status` and destructive `Reset chats`.
- Project toolbar direct actions: secondary `Media`, `Refresh`, and `Git`; primary `Add card`. At 1024 px, the More menu contains `Media`, `Refresh`, `Git` in that order.
- Canvas strip: zoom percentage, secondary `Auto-arrange`, `Fit cards`, and `Reset view`. At 1024 px, the Canvas controls menu contains those three actions in that order; the strip is reserved above the canvas.
- Dialogs: Project settings and Project devices open from the Project menu; Git opens from the toolbar; Agent engine, Provider sign-in, and Network access open from machine Settings.
- Right panel: `User Chat` and `Tasks` remain in the docked tabs/rail, with a keyboard and pointer resize handle. The panel is capped at 360 px at 1024 px.
- Status bar: connection/activity and session cost stay visible; at 1024 px CPU, RAM, disk and network readings move behind `Show resource details`; stale polling keeps the last reading.
