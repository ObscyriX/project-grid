import { useEffect, useState } from 'react'
import { AlertCircle, Send } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'

import type { Question, QuestionAnswerDraft } from '../state/questions'
import { completeQuestionAnswer, setQuestionFreeText } from '../state/questions'
import { useApp } from '../state/store'

export function QuestionCard({
  question,
  compact = false,
}: {
  question: Question
  compact?: boolean
}) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const stale = useApp((state) => state.questions.stale)
  const [draft, setDraft] = useState<QuestionAnswerDraft>({})
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    setError(null)
  }, [question.id])

  const answer = async (skip = false) => {
    if (!api || !projectId) return
    setBusy(true)
    setError(null)
    try {
      const body = skip
        ? { skip: true }
        : completeQuestionAnswer(question, draft)
      if (!skip && !body) {
        setError('Answer every item before submitting.')
        return
      }
      const questionApi = api as typeof api & {
        answerQuestion?: (
          project: string,
          questionId: string,
          body: { answers: Array<{ number: number; text: string }> } | { skip: true },
        ) => Promise<unknown>
      }
      if (!questionApi.answerQuestion) throw new Error('Question answers are not available on this server.')
      await questionApi.answerQuestion(projectId, question.id, body as {
        answers: Array<{ number: number; text: string }>
      } | { skip: true })
      await useApp.getState().refreshQuestions()
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'Could not submit the answer')
    } finally {
      setBusy(false)
    }
  }

  return (
    <form
      className={compact ? 'space-y-2 rounded-md border bg-card p-2' : 'space-y-3 rounded-lg border bg-card p-3'}
      onSubmit={(event) => {
        event.preventDefault()
        void answer(false)
      }}
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          event.currentTarget.querySelector<HTMLButtonElement>('[data-question-close]')?.focus()
        }
      }}
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5">
          <Badge variant="secondary">Question</Badge>
          {stale && <Badge variant="outline">Stale</Badge>}
        </div>
        {question.changed_files && (
          <Badge variant="outline" className="text-destructive">Changed files</Badge>
        )}
      </div>

      {question.changed_files && (
        <Alert variant="destructive" className="py-2">
          <AlertCircle />
          <AlertDescription className="text-xs">
            This task changed files before it paused. Review the work before answering.
          </AlertDescription>
        </Alert>
      )}

      <div className="space-y-3">
        {question.items.map((item) => (
          <fieldset key={item.number} className="space-y-1.5">
            <legend className="text-xs font-medium">
              {item.number}. {item.question}
            </legend>
            {item.options.length > 0 && (
              <div className="flex flex-wrap gap-1.5" role="group" aria-label={`Options for ${item.question}`}>
                {item.options.map((option) => (
                  <Button
                    key={option}
                    type="button"
                    size="xs"
                    variant={draft[String(item.number)] === option ? 'default' : 'outline'}
                    aria-pressed={draft[String(item.number)] === option}
                    onClick={() => {
                      setDraft((current) => ({
                        ...current,
                        [item.number]: option,
                      }))
                      setError(null)
                    }}
                  >
                    {option}
                  </Button>
                ))}
              </div>
            )}
            <Label htmlFor={`question-${question.id}-${item.number}`} className="text-[11px] text-muted-foreground">
              Free text
            </Label>
            <Input
              id={`question-${question.id}-${item.number}`}
              value={draft[String(item.number)] ?? ''}
              disabled={busy}
              onChange={(event) => {
                setDraft((current) => setQuestionFreeText(current, item.number, event.target.value))
                setError(null)
              }}
              placeholder={item.recommended}
            />
          </fieldset>
        ))}
      </div>

      {error && <p role="alert" className="text-xs text-destructive">{error}</p>}
      <div className="flex flex-wrap items-center gap-2">
        <Button type="submit" size="sm" disabled={busy}>
          <Send />
          Answer
        </Button>
        <Button type="button" size="sm" variant="outline" disabled={busy} onClick={() => void answer(true)}>
          Skip - use your recommendation
        </Button>
      </div>
    </form>
  )
}
