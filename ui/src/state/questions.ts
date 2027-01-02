import type { AgentEvent } from '../api/types'

export interface QuestionItem {
  number: number
  question: string
  options: string[]
  recommended: string
}

export interface Question {
  id: string
  task_id: string | null
  card_id: string
  session_id: string
  state: 'open' | 'answered' | 'skipped'
  items: QuestionItem[]
  answers: Array<{ number: number; text: string }>
  changed_files: boolean
  asked_at_ms: number
  answered_at_ms: number | null
}

export interface QuestionViewState {
  project: string | null
  questions: Question[]
  loading: boolean
  stale: boolean
  error: string | null
  has_snapshot: boolean
  last_seq: number
}

export interface QuestionAnswerDraft {
  [number: string]: string
}

export function emptyQuestionView(project: string | null = null): QuestionViewState {
  return {
    project,
    questions: [],
    loading: false,
    stale: false,
    error: null,
    has_snapshot: false,
    last_seq: 0,
  }
}

export function applyQuestionLoading(
  current: QuestionViewState,
  loading = true,
): QuestionViewState {
  return {
    ...current,
    loading,
    stale: loading && current.questions.length > 0,
  }
}

export function applyQuestionSnapshot(
  current: QuestionViewState,
  questions: Question[],
): QuestionViewState {
  const open = questions
    .filter((question) => question.state === 'open')
    .map(cloneQuestion)
    .sort((a, b) => b.asked_at_ms - a.asked_at_ms || a.id.localeCompare(b.id))
  return {
    ...current,
    questions: open,
    loading: false,
    stale: false,
    error: null,
    has_snapshot: true,
  }
}

export function applyQuestionFailure(
  current: QuestionViewState,
  error: string,
): QuestionViewState {
  return {
    ...current,
    loading: false,
    stale: current.questions.length > 0,
    error,
  }
}

function cloneQuestion(question: Question): Question {
  return {
    ...question,
    items: question.items.map((item) => ({ ...item, options: [...item.options] })),
    answers: question.answers.map((answer) => ({ ...answer })),
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

export function parseQuestion(value: unknown): Question | null {
  if (!isRecord(value)) return null
  if (typeof value.id !== 'string' || typeof value.card_id !== 'string') return null
  if (!Array.isArray(value.items)) return null
  const items = value.items.flatMap((raw): QuestionItem[] => {
    if (!isRecord(raw) || typeof raw.number !== 'number' || typeof raw.question !== 'string') return []
    if (!Array.isArray(raw.options) || !raw.options.every((option) => typeof option === 'string')) return []
    if (typeof raw.recommended !== 'string') return []
    return [{
      number: raw.number,
      question: raw.question,
      options: [...raw.options],
      recommended: raw.recommended,
    }]
  })
  if (items.length !== value.items.length) return null
  return {
    id: value.id,
    task_id: typeof value.task_id === 'string' ? value.task_id : null,
    card_id: value.card_id,
    session_id: typeof value.session_id === 'string' ? value.session_id : '',
    state: value.state === 'answered' ? 'answered' : value.state === 'skipped' ? 'skipped' : 'open',
    items,
    answers: Array.isArray(value.answers)
      ? value.answers.flatMap((answer) =>
          isRecord(answer) && typeof answer.number === 'number' && typeof answer.text === 'string'
            ? [{ number: answer.number, text: answer.text }]
            : [])
      : [],
    changed_files: value.changed_files === true,
    asked_at_ms: typeof value.asked_at_ms === 'number' ? value.asked_at_ms : 0,
    answered_at_ms: typeof value.answered_at_ms === 'number' ? value.answered_at_ms : null,
  }
}

export interface QuestionEnvelope {
  project: string
  card: string
  seq: number
  at_ms: number
  event: AgentEvent
}

export function applyQuestionEvent(
  current: QuestionViewState,
  envelope: QuestionEnvelope,
): QuestionViewState {
  if (current.project && envelope.project !== current.project) return current
  if (envelope.seq <= current.last_seq) return current
  if (envelope.event.type !== 'question_changed') return current

  const question = parseQuestion(envelope.event.question)
  if (!question) return {
    ...current,
    last_seq: envelope.seq,
  }

  let questions = current.questions
  if (question.state === 'open') {
    questions = [
      ...questions.filter((item) => item.id !== question.id),
      cloneQuestion(question),
    ].sort((a, b) => b.asked_at_ms - a.asked_at_ms || a.id.localeCompare(b.id))
  } else {
    questions = questions.filter((item) => item.id !== question.id)
  }

  return {
    ...current,
    questions,
    last_seq: envelope.seq,
  }
}

export function chooseQuestionOption(
  draft: QuestionAnswerDraft,
  number: number,
  text: string,
): QuestionAnswerDraft {
  return { ...draft, [number]: text }
}

export function setQuestionFreeText(
  draft: QuestionAnswerDraft,
  number: number,
  text: string,
): QuestionAnswerDraft {
  return { ...draft, [number]: text }
}

export function completeQuestionAnswer(
  question: Question,
  draft: QuestionAnswerDraft,
): { answers: Array<{ number: number; text: string }> } | null {
  if (question.items.length === 0) return null
  const answers: Array<{ number: number; text: string }> = []
  for (const item of question.items) {
    const text = draft[String(item.number)]?.trim()
    if (!text) return null
    if (item.options.length > 0 && !item.options.includes(text) && text !== '') {
      // Free text is allowed for every item, including items with options.
    }
    answers.push({ number: item.number, text })
  }
  return { answers }
}

export function recommendationAnswer(
  question: Question,
): { skip: true } {
  void question
  return { skip: true }
}

export function recommendationAnswers(
  question: Question,
): Array<{ number: number; text: string }> {
  return question.items.map((item) => ({ number: item.number, text: item.recommended }))
}

export function closeQuestionForTask(
  current: QuestionViewState,
  taskId: string,
): QuestionViewState {
  const questions = current.questions.filter((question) => question.task_id !== taskId)
  if (questions.length === current.questions.length) return current
  return { ...current, questions }
}

export function openQuestionsForCard(
  questions: QuestionViewState,
  cardId: string,
): Question[] {
  return questions.questions.filter((question) => question.card_id === cardId)
}

export function openQuestionCount(questions: QuestionViewState): number {
  return questions.questions.filter((question) => question.state === 'open').length
}
