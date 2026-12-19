# Task: <task-name>

**Status:** not started <!-- not started | planning | plan approved | coding | done | blocked -->
**Model:** <model that does this task>
**Flow file:** [<flow-name>](../flows/<flow-name>.md)
**Depends on:** <tasks that must be done first, or "nothing">

Read this brief, the flow file above and [AGENTS.md](../../AGENTS.md). You need nothing else. Follow the steps under "Task briefs" in AGENTS.md: write your plan here first and stop; write code only after the plan is marked approved.

## Goal

<Two or three sentences: what exists when this task is done, and who uses it.>

## Background

<Only what a newcomer must know to do this task: what the project is in two lines, and the facts about outside tools this task relies on, with links.>

## Files

Create or change only these:

- `<path>`: <what goes in it>

Do not touch:

- `<path>`: <why>

## Interface

<The exact names, types and signatures other code and the tests rely on. Keep to these.>

## Rules

- <A constraint the code must respect, and why.>

## Out of scope

- <Something nearby that this task must not do.>

## Check

Run from the repo root:

```
<command>
```

Done means this passes, with output like: <what a pass looks like>.

## Your plan

<Sub-agent: list your steps as a checklist, then your questions and anything in this brief that looks wrong. Write no code yet.>

- [ ] <step>

## Review of plan

<Lead agent: "approved", or the corrections.>

## Result

<Sub-agent: paste the real output of the check command.>

## Handover

<Sub-agent: what is done, what is left, what surprised you.>
