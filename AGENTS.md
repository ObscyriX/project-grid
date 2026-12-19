# Working rules for this repo

This repo is developed mostly by AI agents and reviewed by a human. The human keeps track of the project by reading the flow files in `context/flows/`, not by reading all the code. Those files are only useful while they stay true, so the rules below exist to keep them in step with the code.

## Flow files

A flow is one path through the system, from a starting point (an API route, a CLI command, a job, a script) to its result. Each flow has one file, `context/flows/<flow-name>.md`, based on `context/flows/_template.md`. Files whose names start with `_` are not flows.

- Each step names the code that implements it, as a path from the repo root.
- Steps describe behaviour: what comes in, what happens, what goes out, and how it fails. They do not repeat the code.
- Every code file you create or change must appear in a step of some flow.
- Code used by more than one flow gets its own flow file, and the other flows link to it instead of describing it again.
- If a step grows past about ten lines, split it into two steps.

## Order of work

For any change that alters behaviour:

1. Read the flow files that cover the area. If none does, create one from the template.
2. Update the flow file to describe the new behaviour, then stop and show the human that change. Wait for approval before going further.
3. Write or update the tests listed in the flow file.
4. Write the code.
5. Run the tests and report the real output.

For a change that does not alter behaviour (a refactor, a rename, a typo), skip the approval stop, but keep the paths in the flow file correct.

The human may approve several flow files in one go, such as all those for one milestone.

## Modules

Every part that might be replaced is its own package behind one small interface. The list of packages is in `context/plan.md` under "Modules and what can be swapped".

- A package uses only what another package exports.
- Knowledge of one outside tool stays in one package. Pi's flags and record shapes appear only in `core/pi`; git commands only in `core/vcs`; the chat library only in `ui/src/chat`.
- Only the server package names a concrete implementation. Everything else depends on interfaces.
- Before adding code, decide which package it belongs to. If it fits none, say so before creating a new one.

The flow file, tests and code for one change go in the same commit.

## Task briefs

A sub-agent works from a task brief, `context/tasks/<task>.md`, based on `context/tasks/_template.md`. The brief, the flow file it links to and this file must be enough for any model to do the task with no other reading and no memory of earlier chats.

The agent the human talks to writes the brief. A task then goes through these steps, and the brief's status line says which one it is at:

1. **Plan.** The sub-agent reads the brief and writes its own steps into the brief as a checklist, with any questions and anything in the brief that looks wrong. It writes no code.
2. **Check.** The agent the human talks to checks those steps against the flow file and records "approved" or the corrections in the brief.
3. **Code.** The sub-agent writes the code and ticks each step as it finishes. It does not change the tests or the flow file. If one of them looks wrong, it stops and says so. It does not run a formatter or any other whole-package tool that rewrites files outside its brief (`cargo fmt` rewrites every file in the package); it formats only its own files, for example `rustfmt <file>`.
4. **Result.** The sub-agent runs the brief's check command and pastes the real output into the brief.
5. **Handover.** The sub-agent records what is done, what is left and what surprised it, so another model can continue from the brief alone.

A task is done when its check command passes, not when the sub-agent says so. The agent the human talks to runs the check command itself, and confirms the test files are the ones it wrote, before reporting a task as done.

## Model

Each flow file names a model in its header. That model writes the code for the flow's steps. A step can name a different model on its own `Model:` line, which applies to that step only. The flow file and the tests are written by the agent the human is talking to.

- Hand the code writing to a sub-agent running on the named model, with a task brief (see "Task briefs").
- If you cannot run the named model, say so before writing any code.
- Changing the model line does not alter behaviour, so it needs no approval stop.

## When the flow file and the code disagree

Stop and tell the human what differs. Do not rewrite the flow file to match the code, because the code may be the part that is wrong.

## Decisions

When the human makes a choice that is not obvious from the code, record it under "Decisions" in the flow file, with the date and the reason. Each decision carries one status:

- `[active]`: applies now.
- `[must]`: applies now, and every later change to this flow has to respect it.
- `[replaced]`: no longer applies. Do not delete it; add the new decision below it.

## Reporting

Report a finished change in this order: what changed in the flow file, what the tests cover and their result, then the code files touched and the model that wrote them.
