import { useEffect, useState, type ReactNode } from 'react'
import {
  Archive,
  CheckCircle2,
  ChevronDown,
  Circle,
  CircleAlert,
  Loader2,
  RotateCcw,
  Square,
} from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { ScrollArea } from '@/components/ui/scroll-area'

import { ApiError } from '../api/client'
import type { Task, TaskGroup, TaskState } from '../api/types'
import { canCancel, canDone, canRetry, canSkip } from '../state/tasks'
import { formatElapsed } from '../state/elapsed'
import { useApp } from '../state/store'
import { QuestionCard } from '../cards/QuestionCard'

function stateIcon(state: TaskState): ReactNode {
  if (state === 'done') return <CheckCircle2 className="size-3.5 text-emerald-600" />
  if (state === 'running') return <Loader2 className="size-3.5 animate-spin text-blue-600" />
  if (state === 'failed') return <CircleAlert className="size-3.5 text-destructive" />
  if (state === 'waiting_answer') return <CircleAlert className="size-3.5 text-amber-600" />
  if (state === 'blocked') return <Circle className="size-3.5 text-muted-foreground" />
  return <Circle className="size-3.5 text-primary" />
}

function stateLabel(state: TaskState): string {
  return state === 'waiting_answer' ? 'waiting for answer' : state
}

export function useActiveTaskCount(): number {
  return useApp((state) => {
    const tasks = [...state.tasks.groups, ...state.tasks.archived].flatMap((group) => group.tasks)
    return tasks.filter((task) => task.state === 'running' || task.state === 'waiting_answer').length
  })
}

function taskTarget(task: Task, projectCards: { id: string; name: string }[]): string {
  if (!task.target) return 'any'
  return projectCards.find((card) => card.id === task.target)?.name ?? task.target
}

function ActionMenu({
  task,
  onDone,
  onRetry,
  onSkip,
  onCancel,
  onEdit,
  onLink,
  error,
}: {
  task: Task
  onDone: () => void
  onRetry: () => void
  onSkip: () => void
  onCancel: () => void
  onEdit: () => void
  onLink: () => void
  error: string | null
}) {
  return (
    <details
      className="relative"
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          const menu = event.currentTarget
          menu.removeAttribute('open')
          menu.querySelector('summary')?.focus()
        }
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
          const buttons = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('button'))
          if (buttons.length === 0) return
          event.preventDefault()
          const index = buttons.indexOf(document.activeElement as HTMLButtonElement)
          const next = event.key === 'ArrowDown'
            ? (index + 1) % buttons.length
            : (index <= 0 ? buttons.length - 1 : index - 1)
          buttons[next]?.focus()
        }
      }}
    >
      <summary
        aria-label={`Actions for ${task.title}`}
        className="flex size-7 cursor-pointer list-none items-center justify-center rounded-md border text-muted-foreground hover:bg-muted"
      >
        <ChevronDown className="size-3.5" />
      </summary>
      <div className="absolute right-0 z-20 mt-1 min-w-36 rounded-md border bg-popover p-1 shadow-md">
        <button type="button" className="block w-full rounded px-2 py-1 text-left text-xs hover:bg-muted" onClick={onEdit}>Edit</button>
        <button type="button" className="block w-full rounded px-2 py-1 text-left text-xs hover:bg-muted" onClick={onLink}>Link dependency</button>
        {canDone(task) && <button type="button" className="block w-full rounded px-2 py-1 text-left text-xs hover:bg-muted" onClick={onDone}>Done</button>}
        {canRetry(task) && <button type="button" className="block w-full rounded px-2 py-1 text-left text-xs hover:bg-muted" onClick={onRetry}>Retry</button>}
        {canSkip(task) && <button type="button" className="block w-full rounded px-2 py-1 text-left text-xs hover:bg-muted" onClick={onSkip}>Skip</button>}
        {canCancel(task) && <button type="button" className="block w-full rounded px-2 py-1 text-left text-xs text-destructive hover:bg-muted" onClick={onCancel}>Cancel</button>}
        {error && <p role="alert" className="px-2 py-1 text-xs text-destructive">{error}</p>}
      </div>
    </details>
  )
}

export function TasksContent() {
  const api = useApp((state) => state.api)
  const detail = useApp((state) => state.detail)
  const views = useApp((state) => state.views)
  const taskView = useApp((state) => state.tasks)
  const questionView = useApp((state) => state.questions)
  const refreshTasks = useApp((state) => state.refreshTasks)
  const refreshArchivedTasks = useApp((state) => state.refreshArchivedTasks)
  const [showArchived, setShowArchived] = useState(false)
  const [actionErrors, setActionErrors] = useState<Record<string, string>>({})

  const projectId = detail?.project.id ?? null
  useEffect(() => {
    if (!projectId) return
    void refreshTasks()
    void refreshArchivedTasks()
  }, [projectId, refreshTasks, refreshArchivedTasks])

  const setError = (key: string, caught: unknown) => {
    const message = caught instanceof ApiError
      ? caught.message
      : caught instanceof Error
        ? caught.message
        : 'Task action failed'
    setActionErrors((current) => ({ ...current, [key]: message }))
  }

  const clearError = (key: string) => {
    setActionErrors((current) => {
      const next = { ...current }
      delete next[key]
      return next
    })
  }

  const mutate = async (key: string, action: () => Promise<unknown>) => {
    clearError(key)
    try {
      await action()
      await refreshTasks()
      await refreshArchivedTasks()
    } catch (caught) {
      setError(key, caught)
    }
  }

  const openCard = (task: Task) => {
    if (task.card_id) useApp.getState().expand(task.card_id)
  }

  const createGroup = async () => {
    if (!api || !projectId) return
    const name = window.prompt('Task group name')
    if (!name?.trim()) return
    const hoursText = window.prompt('Archive after hours (0 disables automatic archive)', '0')
    const archive_after_hours = Number(hoursText ?? 0)
    await mutate(`create-group:${name}`, () => api.createTaskGroup(projectId, {
      name: name.trim(),
      archive_after_hours: Number.isFinite(archive_after_hours) ? archive_after_hours : 0,
    }))
  }

  const createTask = async (group: TaskGroup) => {
    if (!api || !projectId) return
    const title = window.prompt(`Task title in ${group.name}`)
    if (!title?.trim()) return
    const kind = window.confirm('Create a command task? Cancel creates an AI task.') ? 'command' : 'ai'
    const command = kind === 'command'
      ? { line: window.prompt('Command line') || null, script: null, working_dir: '.', timeout_seconds: 300 }
      : null
    if (kind === 'command' && !command?.line) return
    await mutate(`create-task:${group.id}`, () => api.createTask(projectId, {
      group_id: group.id,
      title: title.trim(),
      details: window.prompt('Task details', '') ?? '',
      kind,
      target: 'any',
      depends_on: [],
      related: [],
      sequence: false,
      source: 'page',
      command,
    }))
  }

  const editTask = async (task: Task) => {
    if (!api || !projectId) return
    const title = window.prompt('Task title', task.title)
    if (title === null) return
    await mutate(`task:${task.id}`, () => api.editTask(projectId, task.id, {
      title: title.trim(),
      details: window.prompt('Task details', task.details) ?? task.details,
    }))
  }

  const linkTask = async (task: Task) => {
    if (!api || !projectId) return
    const dependency = window.prompt('Dependency task ID')
    if (!dependency?.trim()) return
    await mutate(`task:${task.id}`, () => api.linkTask(projectId, task.id, dependency.trim()))
  }

  const groups = showArchived ? taskView.archived : taskView.groups

  return (
    <ScrollArea className="min-h-0 flex-1">
      <div className="space-y-3 px-3 py-3">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1" role="tablist" aria-label="Task views">
            <button type="button" role="tab" aria-selected={!showArchived} onClick={() => setShowArchived(false)} className={`rounded-md px-2 py-1 text-xs ${showArchived ? 'text-muted-foreground' : 'bg-muted text-foreground'}`}>Tasks</button>
            <button type="button" role="tab" aria-selected={showArchived} onClick={() => setShowArchived(true)} className={`rounded-md px-2 py-1 text-xs ${showArchived ? 'bg-muted text-foreground' : 'text-muted-foreground'}`}>Archived</button>
          </div>
          {!showArchived && <Button size="xs" variant="outline" onClick={() => void createGroup()}>New group</Button>}
        </div>

        {taskView.loading && <p className="text-xs text-muted-foreground">Loading tasks…</p>}
        {taskView.stale && <p className="text-xs text-amber-600">Stale data — refresh in progress</p>}
        {taskView.error && <p role="alert" className="text-xs text-destructive">{taskView.error}</p>}

        {!taskView.loading && !showArchived && taskView.groups.length === 0 && (
          <p className="text-xs text-muted-foreground">No tasks yet</p>
        )}
        {!taskView.loading && showArchived && taskView.archived.length === 0 && (
          <p className="text-xs text-muted-foreground">No archived groups</p>
        )}

        {groups.map((group) => (
          <section key={group.id} className="rounded-md border p-2" aria-label={group.name}>
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  <h3 className="truncate text-xs font-medium">{group.name}</h3>
                  {group.archived_at_ms !== null && <Badge variant="outline" className="px-1 py-0 text-[10px]">Archived</Badge>}
                </div>
                <div className="mt-1 h-1.5 overflow-hidden rounded bg-muted" aria-label={`${group.progress.done} of ${group.progress.total} done`}>
                  <div className="h-full bg-primary" style={{ width: `${group.progress.total ? (group.progress.done / group.progress.total) * 100 : 0}%` }} />
                </div>
                <p className="mt-1 text-[10px] text-muted-foreground">{group.progress.done}/{group.progress.total} done{group.progress.skipped > 0 ? ` · ${group.progress.skipped} skipped` : ''}</p>
              </div>
              <div className="flex items-center gap-1">
                {!showArchived && <Button size="xs" variant="ghost" onClick={() => void createTask(group)}>Add</Button>}
                {group.archived_at_ms === null
                  ? <Button size="xs" variant="ghost" onClick={() => {
                      if (!api || !projectId) return
                      void mutate(`group:${group.id}`, () => api.archiveTaskGroup(projectId, group.id))
                    }}><Archive />Archive</Button>
                  : <Button size="xs" variant="ghost" onClick={() => {
                      if (!api || !projectId) return
                      void mutate(`group:${group.id}`, () => api.restoreTaskGroup(projectId, group.id))
                    }}><RotateCcw />Restore</Button>}
              </div>
            </div>

            {group.tasks.length === 0 && <p className="mt-2 text-xs text-muted-foreground">No tasks in this group</p>}
            <div className="mt-2 space-y-1.5">
              {group.tasks.map((task) => (
                <div key={task.id} className="rounded-md border p-2">
                  <div className="flex items-start gap-2">
                    <button type="button" className="min-w-0 flex-1 text-left" onClick={() => openCard(task)} aria-label={`Open task ${task.title}`}>
                      <span className="flex items-center gap-1.5 text-xs">
                        {stateIcon(task.state)}
                        <span className="truncate font-medium">{task.title}</span>
                      </span>
                      <span className="mt-1 flex flex-wrap gap-x-2 text-[10px] text-muted-foreground">
                        <span>{stateLabel(task.state)}</span>
                        <span>{task.kind}</span>
                        <span>{taskTarget(task, detail?.project.cards ?? [])}</span>
                        {task.depends_on.length > 0 && <span>Depends: {task.depends_on.join(', ')}</span>}
                      </span>
                      {(task.result || task.error) && (
                        <span className="mt-1 block truncate text-[10px] text-destructive">{task.error ?? task.result}</span>
                      )}
                      {task.command && <span className="mt-1 block truncate font-mono text-[10px]">{task.command.line ?? task.command.script}</span>}
                    </button>
                    {questionView.questions
                      .filter((question) => question.task_id === task.id)
                      .map((question) => (
                        <QuestionCard key={question.id} question={question} compact />
                      ))}
                    <ActionMenu
                      task={task}
                      onDone={() => void mutate(`task:${task.id}`, () => api!.doneTask(projectId!, task.id))}
                      onRetry={() => void mutate(`task:${task.id}`, () => api!.retryTask(projectId!, task.id))}
                      onSkip={() => void mutate(`task:${task.id}`, () => api!.skipTask(projectId!, task.id))}
                      onCancel={() => void mutate(`task:${task.id}`, () => api!.cancelTask(projectId!, task.id))}
                      onEdit={() => void editTask(task)}
                      onLink={() => void linkTask(task)}
                      error={actionErrors[`task:${task.id}`] ?? null}
                    />
                  </div>
                </div>
              ))}
            </div>
          </section>
        ))}

        {detail?.assignments && detail.assignments.length > 0 && (
          <section className="rounded-md border p-2">
            <h3 className="text-xs font-medium text-muted-foreground">Assignments</h3>
            <div className="mt-2 space-y-1">
              {detail.assignments.map((assignment) => (
                <button
                  type="button"
                  key={assignment.id}
                  className="block w-full rounded-md border px-2 py-1.5 text-left text-xs hover:bg-muted"
                  onClick={() => useApp.getState().expand(assignment.worker)}
                >
                  <span className="block truncate">{assignment.lead} → {assignment.worker}</span>
                  <span className="block truncate text-muted-foreground">{assignment.task}</span>
                </button>
              ))}
            </div>
          </section>
        )}

        {Object.values(views).some((view) => view.plan?.items.length) && (
          <section className="rounded-md border p-2">
            <h3 className="text-xs font-medium text-muted-foreground">Plans</h3>
            {Object.entries(views).map(([cardId, view]) => view.plan && view.plan.items.length > 0 && (
              <button
                type="button"
                key={cardId}
                className="mt-2 block w-full text-left text-xs"
                onClick={() => useApp.getState().expand(cardId)}
              >
                <span>{view.plan.items.filter((item) => item.state === 'done').length}/{view.plan.items.length} done</span>
              </button>
            ))}
          </section>
        )}

        {Object.values(views).some((view) => view.items.some((item) => item.kind === 'tool' && item.status === 'running')) && (
          <section className="rounded-md border p-2">
            <h3 className="text-xs font-medium text-muted-foreground">Running tools</h3>
            {Object.entries(views).map(([cardId, view]) => view.items.map((item) =>
              item.kind === 'tool' && item.status === 'running' ? (
                <div key={`${cardId}:${item.call_id}`} className="mt-2 flex items-center gap-2 rounded-md border p-2">
                  <button type="button" className="min-w-0 flex-1 text-left" onClick={() => useApp.getState().expand(cardId)}>
                    <span className="block truncate font-mono text-xs">{item.name}</span>
                    <span className="block text-[10px] text-muted-foreground">{formatElapsed(Date.now() - item.at_ms)}</span>
                  </button>
                  <Button size="xs" variant="outline" onClick={() => {
                    if (!api || !projectId) return
                    void mutate(`running:${cardId}`, () => api.abortCard(projectId, cardId))
                  }}><Square />Stop</Button>
                </div>
              ) : null,
            ))}
          </section>
        )}
      </div>
    </ScrollArea>
  )
}
