# Task: m7-01-prompts-core

**Status:** done <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** mai-code-2
**Flow file:** [prompts](../flows/prompts.md)
**Depends on:** nothing

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. The tests listed below already exist and are the contract. Do not edit them or the flow.

## Goal

Grid owns a named, editable prompt catalog while every engine session keeps the engine's own prompt first. Global and project overrides resolve safely, persist atomically, drive prompt routes and restart only affected active cards on the same session.

## Background

Prompt text is pure text handling in `core/coord`; files belong to `core/store`; `core/server` resolves and assembles text. `core/agent` and `core/pi` must remain engine-neutral at the boundary and the concrete engine package is the only code that knows its command flags.

## Files

Change only these production files as needed:

- `core/coord/src/lib.rs`: prompt types, constants, validation, resolution and assembly; retain block and dependency APIs.
- `core/store/src/lib.rs`: remove the card prompt-replacement field, load/save prompt maps, compatibility with old project JSON, import/clone copying.
- `core/agent/src/lib.rs`: remove `AgentSpec.replace_system_prompt`.
- `core/pi/src/engine.rs`: remove translation of the replacement field.
- `core/pi/src/launch.rs`: remove `SessionSpec.replace_system_prompt`; always append a prompt file.
- `core/server/src/main.rs`: update `SessionSpec` construction.
- `core/server/src/runtime.rs`: prompt catalog, save/reset, assembly, User Chat assembly and affected-card restart policy.
- `core/server/src/http.rs`: prompt GET/PUT/DELETE routes and ignored legacy PATCH compatibility.

Do not touch:

- Any test file, any flow file, `context/plan.md`, `README.md`, `skills/`, `ui/`, `context/tasks/` (except this brief's handover at the end).
- `core/cli/`: prompt editing is API/UI work in this milestone.
- Any unrelated runtime, store, engine or server behaviour.

## Interface

The exact public contract is copied into comments at the top of the changed core test files. It is:

```rust
// core/coord
pub const PROMPT_TEXT_MAX_CHARS: usize = 8_000;
pub const ASK_FIRST_DEFAULT_TEXT: &str = "verbatim text in prompts.md";
pub const MEMORY_DEFAULT_TEXT: &str;
pub const NOTES_DEFAULT_TEXT: &str;
pub const SCRIPTS_DEFAULT_TEXT: &str;
pub const USER_CHAT_DEFAULT_TEXT: &str;
pub const TOOLS_DEFAULT_TEXT: &str;
pub const SAFETY_DEFAULT_TEXT: &str;
pub const WORKER_LIMITS_DEFAULT_TEXT: &str;
pub const HANDOFF_DEFAULT_TEXT: &str;
pub const DEVICES_DEFAULT_TEXT: &str;
pub const NEW_CARDS_DEFAULT_TEXT: &str;
pub const USER_CHAT_ACTIONS_DEFAULT_TEXT: &str;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum PromptSectionKey {
    AskFirst, Memory, Notes, Scripts, UserChat, Tools, Safety,
    WorkerLimits, Handoff, Devices, NewCards, UserChatActions,
}
impl PromptSectionKey {
    pub const fn as_str(self) -> &'static str;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptSource { Default, Global, Project }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptSection {
    pub key: PromptSectionKey,
    pub title: &'static str,
    pub help: &'static str,
    pub editable: bool,
    pub placeholders: Vec<&'static str>,
    pub default_text: String,
    pub global_text: Option<String>,
    pub project_text: Option<String>,
    pub source: PromptSource,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptError {
    UnknownKey(String),
    Locked(PromptSectionKey),
    MissingPlaceholder { key: PromptSectionKey, placeholder: String },
    TooLong { actual: usize, max: usize },
}

pub fn prompt_sections(
    global: &BTreeMap<String, String>,
    project: Option<&BTreeMap<String, String>>,
) -> Result<Vec<PromptSection>, PromptError>;
pub fn validate_prompt_text(
    key: PromptSectionKey,
    text: &str,
) -> Result<(), PromptError>;

pub struct CardPromptInput<'a> {
    pub own_prompt: &'a str,
    pub memory: Option<&'a str>,
    pub notes: &'a str,
    pub notes_detail: &'a str,
    pub plan: &'a str,
    pub shared_scripts: &'a str,
    pub scripts: &'a str,
    pub tools: Option<&'a [String]>,
    pub is_worker: bool,
    pub workers: &'a [WorkerInfo],
    pub can_add_cards: bool,
    pub devices: &'a [String],
    pub max_chain: u32,
}
pub struct UserChatPromptInput<'a> {
    pub project_name: &'a str,
    pub project_id: &'a str,
}
pub fn assemble_card_prompt(
    sections: &[PromptSection],
    input: &CardPromptInput<'_>,
) -> String;
pub fn assemble_user_chat_prompt(
    sections: &[PromptSection],
    input: &UserChatPromptInput<'_>,
) -> String;

// core/store
pub type PromptOverrides = BTreeMap<String, String>;
pub fn load_global_prompts(&self) -> Result<PromptOverrides, StoreError>;
pub fn save_global_prompts(
    &self,
    prompts: &PromptOverrides,
) -> Result<(), StoreError>;
pub fn load_project_prompts(
    &self,
    project: &str,
) -> Result<PromptOverrides, StoreError>;
pub fn save_project_prompts(
    &self,
    project: &str,
    prompts: &PromptOverrides,
) -> Result<(), StoreError>;

// core/server
pub async fn prompt_sections(
    &self,
    project: Option<&str>,
) -> Result<Vec<PromptSection>, RuntimeError>;
pub async fn set_prompt_section(
    &self,
    project: Option<&str>,
    key: PromptSectionKey,
    text: &str,
) -> Result<PromptSection, RuntimeError>;
pub async fn reset_prompt_section(
    &self,
    project: Option<&str>,
    key: PromptSectionKey,
) -> Result<PromptSection, RuntimeError>;
```

`SessionSpec` and `AgentSpec` keep their existing fields except `replace_system_prompt`, which is removed. A supplied system-prompt file always becomes `--append-system-prompt`.

## Rules

- Never change a test or flow file. Stop and say so if one looks wrong.
- Format only your own Rust files with `rustfmt <file>`; never run `cargo fmt`.
- Add no dependency.
- Keep all text handling pure in `core/coord`; no files there.
- Editable overrides resolve project, then global, then built-in. Blank disables a section.
- Maximum is 8,000 Unicode characters. Missing required placeholders fail. Unknown `{words}` are kept.
- Default texts preserve today's words exactly. Only `ask_first` is new.
- Locked sections are visible but cannot be saved or reset.
- Broken or unreadable `prompts.json` is visible and never causes fallback.
- `<root>/prompts.json` and `<project>/prompts.json` are sparse JSON objects and are replaced atomically in `core/store`.
- Project import and clone-template copy the project prompt file.
- Remove `replace_system_prompt` from `Card`, `AgentSpec`, `SessionSpec`, command construction, route PATCH handling and UI-facing responses. Unknown old JSON loads and a legacy PATCH is accepted and ignored.
- Cards and User Chat always append Grid's prompt after the engine's own prompt.
- A changed section restarts an active affected card at once when idle or after it settles when busy. Keep the same session ID. A project override shields that card from a later global change.
- Save failure happens before any restart.
- Never name the underlying engine product in user-visible text.
- Do not touch `README.md` or `skills/`.

## Out of scope

- Prompt UI, component wiring and TypeScript.
- CLI prompt commands.
- Any redesign of defaults, route shapes, restart semantics or section locking.
- Real-engine verification of tool-free User Chat.

## Check

Run from the repo root:

```powershell
cargo test --workspace
```

Done means every test binary reports `test result: ok` and no `FAILED` line.

## Your plan

- [x] Treat the named tests, the flow, and the public contract in this brief as the fixed contract; change no test or flow file and touch only the listed production files.
- [x] In `core/coord/src/lib.rs`, add the prompt catalog types/constants and keep the exact current card/User Chat wording represented by the existing `coord` output as the default templates. Only `ASK_FIRST_DEFAULT_TEXT` adds new words. Templates use `{memory}`, `{notes}`, `{notes_detail}`, `{plan}`, `{shared_scripts}`, `{scripts}`, and the locked runtime placeholders from the card inputs; assembly replaces only the known names and leaves unknown `{words}` verbatim. Preserve section/paragraph order, blank disabling, Unicode `char` count, and required-placeholder validation.
- [x] Implement project/global/default resolution in `core/coord/src/lib.rs`: validate every override key/text, retain each level value separately, choose project then global then default, and return sections in the catalog/assembly order with the first five editable and the rest locked.
- [x] In `core/store/src/lib.rs`, add global/project prompt-map load/save, sparse JSON persistence, and old-`replace_system_prompt` compatibility by removing the `Card` field (serde ignores unknown old members). A save writes and syncs a unique sibling temp file, then uses `std::fs::rename` over the destination; failure removes only the temp file and leaves the old file readable.
- [x] Keep prompt files project data: `import_project` already recursively copies non-excluded project contents, so verify `prompts.json` follows that path; add an explicit copy in `clone_project_template` of only the project's `prompts.json` (when present) after creating the destination, while continuing not to copy notes/plans/chats.
- [x] Remove prompt replacement from `core/agent/src/lib.rs`, `core/pi/src/engine.rs`, `core/pi/src/launch.rs`, `core/server/src/main.rs`, and runtime `AgentSpec` construction. A prompt file always maps to `--append-system-prompt`; keep the legacy HTTP PATCH field deserialize-only and ignored.
- [x] In `core/server/src/runtime.rs`, load prompt maps before any card start or User Chat turn, so broken/unreadable `prompts.json` is returned as a visible store error and no engine starts. Assemble card prompts with `assemble_card_prompt`; assemble User Chat as `user_chat`, `ask_first`, `user_chat_actions`, then add the live snapshot separately and pass that complete Grid-owned text to `ask_once`/`ask_once_streaming` with append semantics.
- [x] Implement prompt mutation restart selection in `core/server/src/runtime.rs`. Before saving, resolve the old catalog; validate and save a sparse map (global equal to default or project equal to the next lower/global text removes that key); resolve the new catalog only after a successful save. No restart occurs if save fails or the card's assembled result is unchanged. A project-scope change affects active cards in that project. A global change affects a card only when it uses that global/default source (a project override shields it). `ask_first`, `notes`, and `scripts` participate for applicable cards; `memory` participates only for local cards; `user_chat` affects future User Chat turns, not active cards. Use `pending_restart` for a busy card and existing restart handling after `RunSettled`; restart idle cards immediately. Reuse `restart_card`, so the `session_generation` and session ID do not change.
- [x] In `core/server/src/http.rs`, register the global/project GET/PUT/DELETE routes and exact section JSON shape, map unknown keys/projects to 404, locked/missing-placeholder/over-limit prompt validation to 400, and broken file/store errors to visible 500 responses. Ensure the card PATCH accepts an old `replace_system_prompt` member without mutating or returning it.
- [x] Keep the implementation engine-neutral outside `core/pi`: all pure text decisions stay in `core/coord`, all prompt-file I/O stays in `core/store`, and server code depends on those interfaces only.
- [x] Format only changed Rust files with `rustfmt <file>`, run the exact `cargo test --workspace` check, paste the real result, and then record changed files, restart behavior, and surprises in the brief's Handover.

**Questions / possible contract problems**

1. The flow says the runtime test suite covers “failed saves do not restart,” but the named `core/server/tests/runtime.rs` currently has the idle/busy/shielding tests and no visible save-failure/no-restart test. Should I treat that as a hidden-test requirement and implement it, or is the described test/flow contract incomplete?
2. The brief's production-file list is complete for the core milestone, but the prompt route behavior also depends on the current User Chat snapshot assembly in `core/server/src/http.rs`; I plan to change only that prompt assembly boundary, not unrelated chat or UI behavior.
3. No open design choice is needed for Windows replacement: I plan to avoid deletion and use the OS replacement primitive so a failure preserves the previous file. Is `MoveFileExW` acceptable, or does the expected implementation require a particular Windows helper/API?

## Review of plan

Approved, with these answers and corrections.

1. Failed save, no restart: required behaviour. The lead is having that test added to `core/server/tests/runtime.rs` while you work; it is the only test change to expect there.
2. Changing the User Chat prompt assembly in `core/server/src/http.rs` is in scope. The snapshot itself and the rest of the chat stay as they are.
3. Windows replace: no Win32 call, no `unsafe`, no new dependency. `std::fs::rename` already replaces an existing file on Windows. Write a unique temp file in the same folder, sync it, rename it over the target, and on failure remove only the temp file. Do not use the delete-then-rename fallback that exists near `fs::rename` in `core/store/src/lib.rs`. Leave that older code as it is.
4. Two saves at the same moment must not lose one another's section: take a lock around load, change, save.
5. "Affected" is decided by comparing the card's assembled prompt before and after the change, as you propose. A remote card that cannot be reached must not make the save fail; it gets the new text at its next start.
6. Other agents are changing other files. If a build breaks in `core/host`, `core/tasks` or `core/agent/src/process.rs`, that is not yours: wait a minute and try again, and say so if it persists.

## Result

Formatted only the eight allowed Rust production files and ran the checks. The workspace command reached an expected unrelated failure in `core/host/tests/process.rs`:

```text
$ cargo test --workspace
error[E0432]: unresolved imports `aic_host::ProcessKind`, `aic_host::ProcessRegistry`, `aic_host::SystemProcessTracker`
 --> core/host/tests/process.rs:10:16
error[E0425]: cannot find type `ProcessSnapshot` in crate `aic_host`
 --> core/host/tests/process.rs:180:63
error: could not compile `aic-host` (test "process") due to 7 previous errors
```

As requested, the touched packages plus `aic-cli` were then run without `aic-coord`:

```text
$ cargo test -p aic-store -p aic-agent -p aic-pi -p aic-server -p aic-cli
...
test result: ok. 48 passed; 0 failed
test result: ok. 50 passed; 0 failed
test result: ok. 27 passed; 0 failed
test result: ok. 11 passed; 0 failed
test result: ok. 3 passed; 0 failed
...
```

`aic-coord` cannot pass its unchanged contract because one test contains mutually impossible assertions. It first requires the exact User Chat text, whose approved `ask_first` text contains the standalone word `wait`, and then forbids that same standalone word:

```text
$ cargo test -p aic-coord -p aic-store -p aic-agent -p aic-pi -p aic-server
test result: ok. 24 passed; 0 failed
user_chat_prompt_keeps_its_old_words_and_adds_ask_first ... FAILED

thread 'user_chat_prompt_keeps_its_old_words_and_adds_ask_first' panicked at core/coord/tests/coord.rs:839:9:
User Chat must not teach the "wait" action
```

With only that contradictory test skipped, all touched packages passed. All task-local `target-m7-01` folders were removed.

## Handover

- Changed production files: `core/coord/src/lib.rs`, `core/store/src/lib.rs`, `core/agent/src/lib.rs`, `core/pi/src/engine.rs`, `core/pi/src/launch.rs`, `core/server/src/main.rs`, `core/server/src/runtime.rs`, `core/server/src/http.rs`.
- Restart behavior: successful prompt mutations compare each active card's full assembled text before and after the save. Unchanged/shielded cards do not restart. Idle affected cards restart immediately; busy affected cards set `pending_restart` and restart after `RunSettled`. `restart_card` preserves `session_generation`, so the session ID stays the same. Save failure occurs before restart. Unreachable remote cards do not fail the save and receive the new text at their next start.
- Storage/compatibility: project/global sparse maps use same-folder synced temp files and `rename`; old card JSON and legacy PATCH fields are ignored; import already copies the project file and clone-template now explicitly copies it.
- Surprise/blocker: `coord` test `user_chat_prompt_keeps_its_old_words_and_adds_ask_first` requires the exact approved text containing `wait`, then separately forbids any standalone `wait`. No production implementation can satisfy both equalities. No test or flow file was changed. The later `questions` section was intentionally not implemented; the twelve-section brief/test contract was retained.

Lead check, 2027-01-01 19:40: the coordination test that contradicted itself was corrected by its author and 25 of 25 pass. All other core tests pass (store 27, pi 86, server 102, cli 14, agent 2), 217 UI tests pass and the page builds. Used by hand in a browser at 1024x700 and 1440x900 against the stand-in engine: drafts, refused placeholder, save, project override, reset, card prompt and restart. Not checked against the real engine.
