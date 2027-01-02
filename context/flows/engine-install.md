# Flow: engine-install

**Purpose:** Let the human download, check, remove and re-install the agent engine as a portable copy kept inside Grid's own data folder.
**Starts at:** The "Download engine" button in the page.
**Ends with:** A verified portable engine under `<root>/engine/`, or a clear status and error without changing an existing working copy.
**Model:** mai-code-2

No install is started by server startup, a route read, a card start or a script. `<root>` is `AIC_HOME`, or `.aic` in the user's home folder.

## Steps

1. **Open machine-wide engine settings** — `ui/src/shell/EngineInstallDialog.tsx` (`EngineInstallDialog`)
   - In: the human opens the page's machine-wide settings entry defined by [ui](./ui.md), then chooses "Agent engine".
   - Does: opens the install dialog and asks for the current status. It shows one of not downloaded, downloading, ready, outdated or failed, plus the installed version and Node.js check. It never names the engine package.
   - Out: a "Download engine", "Remove engine" or "Re-install engine" action as the status allows.
   - Fails: a request failure appears in the dialog; no download is started.

2. **Read the page shapes** — `ui/src/api/client.ts` (`engineStatus`, `installEngine`, `removeEngine`), `ui/src/api/types.ts` (`EngineStatus`, `NodeStatus`)
   - In: `GET /api/engine`, `POST /api/engine/install`, or `DELETE /api/engine`.
   - Does: uses only the engine-neutral JSON shapes in [server-api](./server-api.md). After an install starts, polls the status until it is ready or failed.
   - Out: typed status values for step 1.
   - Fails: an HTTP error is shown without placing a token, command or package detail in page storage.

3. **Build the pure engine view** — `ui/src/state/engine.ts` (`engineView`, `engineNodeMessage`, `engineActions`, `engineErrorText`, `shouldPollEngine`)
   - In: an `EngineStatus`, plus any request error.
   - Does: turns the API shape into a status label, a Node.js message, the Download, Remove and Re-install choices, whether polling continues, and safe error text. It never imports React and contains the dialog's logic, not its drawing.
   - Out: one engine-neutral view model. The dialog is a thin view over it and contains no package or install rules.
   - Fails: incomplete or failed status still produces a safe label, an actionable Node or engine message, and `shouldPollEngine: false`; produced labels and messages never name the concrete package.

4. **Expose engine administration** — `core/agent/src/lib.rs` (`EngineStatus`, `EngineInstallResult`, `EngineAdministration`)
   - In: calls from the server, and an engine-neutral store root.
   - Does: adds a small administration interface beside `Engine` for status, install and remove. The server chooses the registered implementation but never reads package names, package files, versions, provider IDs, environment variables or the package command.
   - Out: a future, status or removal result that contains no secret.
   - Fails: `AgentError::Rejected` for a busy or unsupported action; `AgentError::Other` for a failed check.

5. **Serve engine status and actions** — `core/server/src/http.rs` (`engine_status`, `install_engine`, `remove_engine`), `core/server/src/runtime.rs` (`Runtime::engine_status`, `Runtime::install_engine`, `Runtime::remove_engine`)
   - In: the three routes in [server-api](./server-api.md).
   - Does: reads status, starts one install job, or asks the engine package to remove its portable runtime. A second install while one is running is refused with 409. Removal is refused while an install or a local card's engine is running.
   - Out: status JSON from the interface, 202 after an install is accepted, or 204 after removal.
   - Fails: 409 for an action that is already running or cannot run now; 500 with safe, engine-neutral text for an internal failure.

6. **Check Node.js** — `core/pi/src/install.rs` (`PiPortableEngine::status`, `check_node`)
   - In: the store root and a Node.js command found on the PATH.
   - Does: runs `node --version`, parses the version, and accepts 22.19 or newer. It never downloads Node.js. The status route reports the found version, the minimum and a plain message.
   - Out: a `NodeStatus` suitable for the page.
   - Fails: missing, unparseable or too-old Node.js gives `ok: false` and wording that tells the human to install or update Node.js. Install is not started.

7. **Install a pinned portable copy** — `core/pi/src/install.rs` (`PiPortableEngine::install`, `PORTABLE_ENGINE_VERSION`), `core/pi/src/lib.rs` (exports)
   - In: the human's accepted `POST`, the root and a replaceable install command.
   - Does: runs `npm install --ignore-scripts --prefix <root>/engine/.installing @earendil-works/pi-coding-agent@1.12.0`; it does not use `-g`. The child environment sets `NODE_OPTIONS` to contain `--use-system-ca`, so Node can use the operating system's certificate store while certificate checks stay on. It does not set `strict-ssl=false` or `NODE_TLS_REJECT_UNAUTHORIZED`.
   - Does: `PORTABLE_ENGINE_VERSION` is the exact constant `1.12.0`, verified from the npm registry. `engines.node` is `>=22.19.0`, and the installed package's `bin` entry is `"pi": "dist/bundle/cli.js"`. The command runner is injected, so tests use a stand-in and never a network. The completed `.installing` folder replaces `runtime`.
   - Out: a portable package below `<root>/engine/runtime`, its package metadata and status `ready`.
   - Fails: no Node, network failure, package-command error or no space/disk error becomes `failed`. A previous ready copy is not damaged. A certificate failure is shown to the human in npm's own words, including `UNABLE_TO_GET_ISSUER_CERT_LOCALLY` when that is npm's error. In other error text, only the package and engine names are replaced by "the engine"; the rest is kept so the human can act on it. The full raw text goes to the debug log. Certificate checks are never switched off.

8. **Prove the installed copy** — `core/pi/src/install.rs` (`verify_install`, `portable_entry`)
   - In: a completed package directory.
   - Does: checks that the installed package version matches `PORTABLE_ENGINE_VERSION`, reads the `bin` entry from the installed package.json and resolves the named file below `<root>/engine/runtime/node_modules/<package>` to an absolute path. It runs `node <absolute entry file> --version`, never the `node_modules/.bin` shell or `.cmd` shim. Only a matching, answering entry file becomes ready.
   - Out: the pinned installed version and a ready status.
   - Fails: wrong version, missing or unsafe bin metadata, a missing entry file or a version command that fails gives a failed status and keeps the last ready copy.

9. **Remove or re-install** — `core/pi/src/install.rs` (`remove`), `ui/src/shell/EngineInstallDialog.tsx`
   - In: the human's removal or re-install choice.
   - Does: removal deletes only `<root>/engine/runtime`; `<root>/engine/agent` and its sign-ins remain. Re-install runs step 7 at the pinned version. The page says that removal affects local cards and does not install or remove anything on another device.
   - Out: status `missing` after removal, or `ready` after a successful re-install.
   - Fails: 409 while blocked by step 5; a file-system error is reported and does not remove `agent`.

10. **Wire the command and wording** — `core/server/src/main.rs` (`server`, `check`, `print_help`), `run.bat`, `run-debug.bat`, `build.bat`
   - Does: server startup reads the status but does not install. `--engine-install-command CMD...` replaces the install command for tests. `check` follows the same command resolution as normal startup. Help and script messages say "agent engine" or "engine", never the package's name.
   - Out: the same server start behaviour with an optional test stand-in.
   - Fails: a bad `--engine-install-command` is a usage error; scripts name the missing build, Node.js or agent engine plainly.

11. **Resolve and use the copy** — `core/agent/src/lib.rs` (`EngineLaunchResolver`), `core/pi/src/engine.rs` (`PiEngine::resolve_launch`)
   - In: the explicit server command, card device, local store root and engine state.
   - Does: follows [pi-engine](./pi-engine.md), step 1. A human `--engine-command` wins; otherwise a ready portable copy wins locally; otherwise the command on PATH wins. For the portable copy it again reads the installed package.json `bin` entry and resolves `node` plus the absolute entry file, avoiding a `.cmd`/shell shim and its Windows quoting problem. The portable copy gets `PI_CODING_AGENT_DIR=<root>/engine/agent`. Remote cards always use the command configured on, or the PATH of, that remote device.
   - Out: an engine-neutral program, arguments and variables for `AgentSpec`.
   - Fails: no command starts with an engine-neutral error; the page can still open and show install status.

## Tests

- `core/pi/tests/install.rs`, with stand-ins for Node.js and the install command: no work on status; missing, malformed and old Node.js; version `1.12.0`, exact package command and `--ignore-scripts`; `NODE_OPTIONS` containing `--use-system-ca`; certificate checks still on; prefix and staging paths; network, certificate, command and disk failures; package and bin metadata; `node` plus the absolute `bin` file instead of `.bin`; wrong or absent version; package-name replacement that keeps the rest of stderr; raw stderr in the debug log; a previous copy kept on failure; removal leaves `engine/agent`; and no network access.
- `core/server/tests/http.rs`: the status, 202 install, 409 on a second install, polling, removal and local-card removal refusal; the stand-in command is used; responses contain no package name or secrets.
- `ui/src/api/client.test.ts`: request and response shapes for all three engine routes, including 202 and 204.
- `ui/src/state/engine.test.ts`: missing, installing, ready, outdated and failed labels; Node.js missing, old and valid messages; Download, Remove and Re-install choices; polling through install and stopping on a terminal state; request error text; and that no produced label or message names the package.
- **By hand in a browser:** the lead agent checks the dialog's layout and focus with screenshots against the stand-in engine.

## Decisions

- 2027-01-01 [must] Nothing is downloaded at server startup or automatically. Only an accepted `POST /api/engine/install` may download the portable engine, because the human asked for an explicit page action.
- 2027-01-01 [active] Grid downloads the pinned portable package with `--ignore-scripts` and a local `--prefix`. A global install and a version range are forbidden.
- 2027-01-01 [active] Node.js 22.19 or newer is a human-installed prerequisite. Grid checks it and does not download a portable Node.js.
- 2027-01-01 [must] The install command runs with `NODE_OPTIONS` containing `--use-system-ca`, so Node can trust certificates from the operating system store. Certificate checks remain on; options that disable them are forbidden. On the human's machine the plain install failed with `UNABLE_TO_GET_ISSUER_CERT_LOCALLY`, while the same command with `--use-system-ca` succeeded on Node v26.
- 2027-01-01 [active] The portable engine starts as `node <absolute file from the installed package.json bin entry>`, never through the `node_modules/.bin` shim. This avoids starting through `cmd` on Windows, which is why the old PATH workaround used `cmd /c`.
- 2027-01-01 [active] Pinning the top-level package pins only that package. Its dependencies are resolved when npm installs. The engine's own installer pins dependencies, but it is a script piped into a shell; Grid does not run it because doing so would add a shell-pipe trust and quoting path outside this flow.
- 2027-01-01 [active] A human `--engine-command` wins, then a ready portable copy for local cards, then the command on PATH, so existing setups keep working.
- 2027-01-01 [active] The portable engine keeps its own agent directory at `<root>/engine/agent`. The page configures custom gateways there instead of copying the user's ordinary `models.json`, because the human chose isolated settings with Grid-managed sign-in.
- 2027-01-01 [active] Removing the portable runtime keeps `<root>/engine/agent`, so a re-install does not discard provider sign-ins.
- 2027-01-01 [must] Package and provider-specific knowledge stays in `core/pi`; the server and UI use engine-neutral shapes.
- 2027-01-01 [must] User-visible wording calls it the "engine" or "agent engine", never the package's name.

## Open questions

- The Pi 22.19 Node.js minimum is verified, but it is not verified from Pi's docs that every release at or above 22.19 knows `--use-system-ca`. The human's Node v26 did.
