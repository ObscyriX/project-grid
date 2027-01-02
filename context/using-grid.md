# Using Grid well

These are short, practical habits. They follow the current code and flows, not an ideal future design.

## Use one card or a team

Use one card for one connected task. Use a lead with workers only when the task has separable parts that can be done independently.

The lead rules teach `aic-assign`, and the runtime starts several assignments from one reply at the same time. If work is tightly ordered, more cards add messages and hand-offs without adding useful parallelism. Keep the first task small and clear, then add a worker only for a real specialist or reusable role.

## Keep parallel work apart

Give parallel workers non-overlapping files or separate worktrees. Do not assign two workers the same file.

This is a [must] rule in `lead_rules_with_devices`. The runtime does not merge concurrent edits or protect one worker from another.

## Start fresh, keep the hand-over

Start a fresh session for an unrelated task. A fresh assignment clears the worker's chat history, but keeps its notes, detailed notes, plan and scripts.

Write each brief as if the worker has not seen the earlier conversation. Say what to do, where to work, what output to make and what to report.

Ask the card to keep `notes.md` current, `notes-detail.md` useful, and `plan.md` as one current checklist. Put durable project decisions in shared memory. These files survive a new session and let a later model continue from facts instead of guessing.

Use `session: continue` only for a quick follow-up to the task that worker has just finished. It is not a way to avoid growing context for unrelated work.

## Use User Chat for control, cards for work

Use User Chat to inspect card status, errors and plans, or to ask for a worker card. Give code and file work to a card.

The project prompt gives User Chat a read-only, bounded snapshot and no shell or file tools. It cannot edit repository code, change a card, stop a run, reset a card or wait for workers. The only server-carried action is the supported new-card block.

If you need the final result through another agent, use the `aic` commands rather than asking User Chat to impersonate a card run.

## Treat approval as abort, not a gate

Do not assume an approval request stops a tool before it begins. `core/server/src/runtime.rs` receives `ToolStarted` first, then requests an approval in a background task.

If the human rejects a request, the current run is aborted. Inspect the affected result before retrying. Approval mode starts in automatic mode for a server process, and a change to the mode is not kept across a server restart.

## Watch tokens and hand-offs

Watch the token and cost numbers on a card and in `aic status`. A slow task can still be progressing, but it is not a reason to send the same message again.

By default, a lead may make 20 assignments between human messages. Keep a hand-off chain intentionally short, and use a human message to restart the count only when the task really has a new phase.

The loop guard also aborts a run after eight identical tool calls in a row. If a model repeats a failed command, change the method or the brief.

## Wait for the whole project

For a lead and workers, send to the lead with `aic send --wait`, then run `aic wait <project>`. Do not poll `aic cards` every few seconds.

The first wait finishes when the lead's current reply settles. The project wait finishes when no card reports `running`. A timeout does not stop the work.

## Debug from the first fault

Reproduce a fault with `--debug-dir`, then start in `errors.jsonl`. Search `all.jsonl` and the card's engine file by project, card or event.

The access token is hidden from the log, but agent inputs, outputs and commands are not. Keep debug folders private and remove them when the investigation is finished.

## Drive Grid from another agent

Give the other agent [the aic skill](../skills/aic/SKILL.md). It contains every current command, JSON shape and exit code.

Use IDs from JSON rather than display names. Prefer `--json` and check the exit code. Let the skill's `aic wait` sequence collect a lead and all workers. Do not give an external agent the server token in a prompt when it can read `server.json` itself.

The command line can add cards, change their prompts and models, stop or reset runs, manage media and operate User Chat. It cannot create a project or start the server.

## Keep secrets and the network safe

Protect the address token exactly like a password. Anyone who has it can send commands through agents that have the server user's permissions.

Keep provider and gateway tokens in the engine's private settings, not in project files, prompts, notes, Git or debug folders.

Network access uses unencrypted HTTP. Anyone watching the network may read the token and chats. Use SSH port forwarding for a device or network you do not fully trust.

## Choose the engine copy deliberately

An installed, configured engine keeps working as before. A portable engine uses the separate folder `<root>/engine/agent`; it does not see the installed engine's provider or gateway settings.

Once the portable runtime is ready, local-card resolution is: a human `--engine-command`, the portable copy, then the engine on PATH. Therefore, do not download the portable copy while you rely on the PATH engine's existing configuration unless you also copy or recreate the engine's own settings under `engine/agent`.

Provider sign-in from **Settings** is not available yet. Providers and gateways are still configured in the engine itself.

## What has not been proven

Treat these as open limits, not product guarantees:

- real-engine tool calls, hand-offs, notes, plans and retries beyond one first chat and model listing;
- the exact real failed-reply record;
- Linux compilation and runtime behaviour;
- a real SSH connection, especially Windows remote commands;
- whether a gateway passes tool calls;
- the model picker against the full real catalogue;
- several page dialogs and stop controls by hand;
- a browser on a second device through network access;
- a device Test against an SSH host that answers;
- remote reconnect, file sync and scripts over real SSH rather than a stand-in;
- whether a real model follows the notes, plan and hand-off instructions;
- a real portable download from the package registry;
- the accepted stored-token form for one provider;
- when a running engine reads changed credentials;
- whether custom-gateway credentials in the portable settings are accepted;
- system-certificate handling on every supported Node.js release;
- portable download, provider and certificate behaviour on Linux.

Provider sign-in and custom gateways in the page are different: they are blocked work, and their server routes are not built.
