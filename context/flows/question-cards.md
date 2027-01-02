# Flow: question-cards

**Purpose:** Let an AI card pause for one or more human answers, continue unrelated work, and resume in the same task conversation.
**Starts at:** A finished AI reply that contains an `aic-question` block.
**Ends with:** Answers saved durably, the card resumed, and a reply card removed from active questions.
**Model:** mai-code-2

Question storage is part of the [task queue](./task-queue.md) SQLite store. Questions and task sessions survive a server restart. A card without a task can also ask.

## Question contract

The store adds:

| Table | Columns |
|---|---|
| `task_questions` | `id TEXT PRIMARY KEY`, `task_id TEXT NULL`, `card_id TEXT NOT NULL`, `session_id TEXT NOT NULL`, `state TEXT NOT NULL CHECK(state IN ('open','answered','skipped'))`, `items_json TEXT NOT NULL`, `answers_json TEXT NULL`, `changed_files INTEGER NOT NULL`, `asked_at_ms INTEGER NOT NULL`, `answered_at_ms INTEGER NULL` |

One question record contains one or more items. Its item shape is:

```json
{"number":1,"question":"Which login flow should be built first?","options":["Email","SSO"],"recommended":"Email"}
```

The public question shape is exactly:

```json
{"id":"q_01","task_id":"t_01","card_id":"main","session_id":"task-t_01","state":"open","items":[{"number":1,"question":"Which login flow should be built first?","options":["Email","SSO"],"recommended":"Email"}],"answers":[],"changed_files":false,"asked_at_ms":0,"answered_at_ms":null}
```

## Steps

1. **Teach only the safe block** — `core/coord/src/lib.rs` (`prompt_sections`, `QUESTIONS_DEFAULT_TEXT`, `parse_blocks`, `Block::Question`)
   - In: an AI card's finished reply.
   - Does: the locked `questions` prompt section follows `ask_first` for AI cards only. It contains the exact block grammar and working example, and says plain text cannot pause a task. User Chat and runners do not receive it.
   - Does: parses `aic-question` for every AI card, including workers. A worker still cannot hand work to another card or create a card.
   - Does: accepts a question block anywhere in the reply, including before ordinary closing text. Two question blocks are returned in reply order.
   - Out: `QuestionBlock { items }` in reply order. The server joins multiple blocks into one question card and numbers their items continuously.
   - Fails: a missing question or recommendation, an empty option, duplicate options, a bad recommendation, or an unclosed block returns a block error. Plain prose questions are not detected.

2. **Narrow worker reply handling** — `core/server/src/runtime.rs` (`handle_reply`)
   - In: an assistant reply from a root, worker, or other AI card.
   - Does: root cards may carry out question, task, assignment, and new-card blocks. A card with a parent may carry out only `aic-question`; all other block kinds are ignored.
   - Does: a question goes to durable human state. It never sends a message to another card, so the narrower worker rule cannot create a card-to-card loop.
   - Out: the open question and no automatic reply to the card.
   - Fails: the first malformed question on an active task is sent back to that same card once as a correction problem. The task stays running and is not reported done. If the corrected reply is malformed again, the task becomes `waiting_answer` with the raw reply shown to the human as one free-text question.

3. **Pause only the asking task** — `core/server/src/questions.rs` (`open_question`, `is_changed_after_tools`), `core/server/src/task_runtime.rs` (`pause_for_question`)
   - In: a parsed question, the active task if any, task session, and the current attempt.
   - Does: if attached to a task, changes that task from `running` to `waiting_answer` and releases its card claim. The card can work on another task or accept direct chat.
   - Does: dependencies on the waiting task, directly or through another task, remain blocked. Other work in the same group and every other group continues normally.
   - Does: a no-task question belongs to the card's direct chat session and does not create a task.
   - Out: a durable open question. The lead gets no report while the question is open, and the waiting worker still counts as working in the lead's sibling count.
   - Fails: if the attempt is stale, the question is not opened.

4. **Track uncertain file changes** — `core/agent/src/lib.rs` (`AgentEvent::ToolStarted`), `core/pi/src/translate.rs` (`mutates_files`), `core/server/src/questions.rs` (`is_changed_after_tools`)
   - In: engine-neutral mutating-tool metadata from the run.
   - Does: records `changed_files=true` when the run had a mutating tool after its last human answer. It does not infer a language or git state.
   - Out: the question's warning flag.
   - Fails: when metadata is unknown, the runtime is conservative and leaves the warning visible for a tool-using run.

5. **Expose questions over HTTP** — `core/server/src/http.rs`
   - In: authenticated question routes below.
   - Does: lists questions across the open project, returns one, and saves a complete answer set.
   - Out: the JSON question shape above, plus a task moved to `ready` at the head priority or an ordinary card resume.
   - Fails: 400 for a missing answer, unknown item number, option not in the item, or a partial answer set; 404 for an unknown question; 409 for a non-open question.

6. **Answer and resume** — `core/server/src/questions.rs` (`answer_question`, `question_resume_message`), `core/server/src/task_runtime.rs` (`resume_after_answer`)
   - In: one answer per item, in item order, or the explicit `skip:true` recommendation action.
   - Does: saves answers, sets the task's `answered_at_ms`, and returns the task to `ready`. It does not interrupt running work.
   - Does: the scheduler resumes on the stored task session and sends the original questions with every answer. A direct-card answer sends the same message to that card's stored session.
   - Does: dependents take their normal turn after the resumed task is done. The resumed task is not reported done while the question remains open.
   - Out: the card continues with the whole earlier conversation.
   - Fails: if the task session's device or card no longer exists, the task becomes `failed` with that reason.

7. **Close without an answer** — `core/server/src/task_runtime.rs` (`done`, `retry`, `skip`)
   - In: a task with an open question, plus a human Done, Retry, or Skip action.
   - Does: changes the question to `skipped` and sends no message to the card. Done/Skip make the task terminal; Retry makes it eligible again.
   - Out: no active question and no synthetic answer in the task's conversation.
   - Fails: Retry on running work is 409. A stale question cannot be reopened by an old task event.

8. **Show the question card** — `ui/src/api/types.ts`, `ui/src/api/client.ts`, `ui/src/state/store.ts`, `ui/src/state/questions.ts`, `ui/src/cards/QuestionCard.tsx`, `ui/src/cards/Board.tsx`, `ui/src/chat/CardChat.tsx`, `ui/src/shell/ApprovalsBell.tsx`, `ui/src/shell/TasksDrawer.tsx`, `ui/src/index.css`
   - In: open-question updates.
   - Does: draws one question card beside the asking card, a tray item in the header, and an entry in Tasks. Each item has option buttons, a free-text field, `Answer`, and `Skip — use your recommendation`.
   - Does: a question with `changed_files=true` warns: `This task changed files before it paused. Review the work before answering.`
   - Does: when the card is open, `ui/src/chat/CardChat.tsx` renders the same question form directly above its composer. The composer help says: `A plain chat message goes to the card's direct chat and does not answer this question.`
   - Does: reopening the page or reconnecting the server redraws the saved question; no question is held only in memory.
   - Out: one complete answer request, then the question card disappears and the task shows ready/running.
   - Fails: the form keeps the entered text and shows the API error inline.

9. **Keep questions available from the CLI** — `core/cli/src/main.rs`
   - In: `aic task question list`, `show`, and `answer`.
   - Does: lists and answers with the same stable JSON as the UI; the caller may answer with option text or use the recommendation.
   - Out: question JSON or a resumed question and task.
   - Fails: partial answers and unknown options follow the API errors and existing exit codes.

## Block format

Every question starts with the `question:` key. An optional `options:` line follows, with options separated by `|`. Every item then has a required `recommended:` line. Repeating `question:` starts the next item.

Keys ignore case. A question is one line. Whitespace around values is trimmed. The closing fence must be followed only by whitespace.

```aic-question
question: Which login flow should be built first?
options: Email | SSO
recommended: Email
question: What should happen when the provider is unavailable?
recommended: Show a retry button and keep the entered values.
```

The first card asks an ordinary choice. The second asks for a recommended free-text answer. A plain question such as `Should I use SSO?` has no machine-readable boundary, options, or recommendation, so the server cannot detect it reliably.

## HTTP shapes

| Method and route | Body or query | Result |
|---|---|---|
| `GET /api/projects/{p}/questions?state=open` | none | `{"questions":[Question]}` |
| `GET /api/projects/{p}/questions/{q}` | none | `Question` |
| `POST /api/projects/{p}/questions/{q}/answer` | `{"answers":[{"number":1,"text":"Email"}]}` | `{"question":Question,"task":Task|null}` |
| `POST /api/projects/{p}/questions/{q}/answer` | `{"skip":true}` | the same result, using every recommendation |

An option button sends its exact option as `text`. Free text may be sent for any item. `skip:true` cannot be mixed with `answers`.

## CLI

| Command | Result with `--json` |
|---|---|
| `aic task question list <project> [--card ID] [--state open]` | `{"questions":[Question]}` |
| `aic task question show <project> <question>` | `Question` |
| `aic task question answer <project> <question> --answer N=TEXT [--answer N=TEXT ...]` | `{"question":Question,"task":Task|null}` |
| `aic task question answer <project> <question> --skip` | the same, with all recommendations used |

## Tests

- `core/coord/tests/coord.rs`: `ask_first` remains exactly unchanged; AI card section order is `ask_first`, locked `questions`, then today's sections; User Chat and runners have no question section; the example parses; multiple items, options, free text, CR LF and key case work; bad blocks fail; plain text is ignored; worker cards can parse questions but no other control blocks.
- `core/tasks/tests/tasks.rs`: question rows and answers survive reopen; a task question keeps its task session; no-task questions round trip.
- `core/server/tests/questions.rs`: root and worker questions, only-dependents blocking, unrelated progress, no lead report while waiting, waiting in the sibling count, manual Done/Retry/Skip closing without an answer, answer ordering, no interruption, resume prompt, direct-card questions, changed-file warning, stale attempts and server restart.
- `core/cli/tests/tasks.rs`: question list, show, answer and skip, in text and JSON.
- `ui/src/state/questions.test.ts`: question grouping, option choice, partial and complete answer validation, recommendation skip, task-action closure, composer warning, tray count, restart replay and changed-file warning.
- `npm run build` in `ui/`: question cards type-check and build.

## Decisions

- 2027-01-01 [active] Until m7-06b3 implements durable question handling, a valid `aic-question` reply is left visible in the card chat and writes the notice `This card is asking you a question. Answer in its chat.` It sends no automatic message to that card. A worker's question remains inside its ordinary report to the lead. m7-06b3 replaces this temporary hand-off with durable question state.
- 2027-01-01 [must] Worker replies are still not searched for assignment, task-creation, or new-card blocks. They are searched only for `aic-question`, which writes human-visible state and cannot trigger another card.
- 2027-01-01 [must] A plain-text question is not treated as a pause because the server cannot detect its boundary reliably.
- 2027-01-01 [must] Question syntax is taught by the locked AI-card-only `questions` section, not editable `ask_first`. User Chat never receives a question-card contract.
- 2027-01-01 [must] A waiting task freezes only itself and tasks that depend on it. The asking card is free, and unrelated tasks continue.
- 2027-01-01 [active] An answered task resumes on its original card and task session. It gains queue priority but never interrupts running work.
- 2027-01-01 [active] `Skip` means use every stored recommendation. It is not the same as skipping the task.
- 2027-01-01 [must] Done, Retry, or Skip on a task closes its open question as skipped and sends no answer to the card. Only the question form's Answer or Skip sends answers.
- 2027-01-01 [must] A plain card-chat message never answers a question. The form above the composer is the only chat-page answer control.
- 2027-01-01 [must] A question and the task's chat session survive a server restart in their durable store and session files.
- 2027-01-01 [replaced] A question is carried out only when its block is the last non-whitespace content. Models often append an ordinary closing sentence, so this could lose a valid question.
- 2027-01-01 [must] A question block may appear anywhere in a reply. Text after it is allowed, and multiple blocks are joined into one question card with continuous item numbers.
- 2027-01-01 [must] A malformed task question gets one same-card correction attempt. A second malformed reply becomes `waiting_answer` with the raw text as one free-text question; it never falls through as a done task.

