import type { AgentEvent, Task, TaskGroup, TaskState } from '../api/types'

export interface TaskViewState {
  project: string | null
  groups: TaskGroup[]
  archived: TaskGroup[]
  loading: boolean
  stale: boolean
  error: string | null
  has_snapshot: boolean
  last_seq: number
  last_sequence: Record<string, number>
}

export interface TaskEnvelope {
  project: string
  card: string
  seq: number
  at_ms: number
  event: AgentEvent
}

export function emptyTaskView(project: string | null = null): TaskViewState {
  return {
    project,
    groups: [],
    archived: [],
    loading: false,
    stale: false,
    error: null,
    has_snapshot: false,
    last_seq: 0,
    last_sequence: {},
  }
}

function cloneTask(task: Task): Task {
  return {
    ...task,
    depends_on: [...task.depends_on],
    related: [...task.related],
    command: task.command ? { ...task.command } : null,
  }
}

function cloneGroup(group: TaskGroup): TaskGroup {
  return {
    ...group,
    progress: { ...group.progress },
    tasks: group.tasks.map(cloneTask),
  }
}

export function sortTasks(tasks: Task[]): Task[] {
  const order: Record<TaskState, number> = {
    running: 0,
    waiting_answer: 1,
    ready: 2,
    blocked: 3,
    failed: 4,
    done: 5,
    skipped: 6,
  }
  return [...tasks].sort((a, b) =>
    order[a.state] - order[b.state] ||
    a.order - b.order ||
    a.created_at_ms - b.created_at_ms ||
    a.id.localeCompare(b.id),
  )
}

export function sortTaskGroups(groups: TaskGroup[]): TaskGroup[] {
  return [...groups].sort((a, b) => a.order - b.order || a.created_at_ms - b.created_at_ms || a.id.localeCompare(b.id))
}

export function recalculateProgress(group: TaskGroup): TaskGroup {
  const tasks = sortTasks(group.tasks)
  return {
    ...cloneGroup(group),
    tasks,
    progress: {
      done: tasks.filter((task) => task.state === 'done').length,
      skipped: tasks.filter((task) => task.state === 'skipped').length,
      total: tasks.length,
    },
  }
}

export function applyTaskSnapshot(
  current: TaskViewState,
  groups: TaskGroup[],
  archived = false,
): TaskViewState {
  const sorted = sortTaskGroups(groups.map(recalculateProgress))
  if (archived) {
    return { ...current, archived: sorted, loading: false, stale: false, error: null }
  }
  return {
    ...current,
    groups: sorted,
    loading: false,
    stale: false,
    error: null,
    has_snapshot: true,
  }
}

export function applyTaskLoading(
  current: TaskViewState,
  loading = true,
): TaskViewState {
  return { ...current, loading }
}

export function applyTaskFailure(
  current: TaskViewState,
  error: string,
): TaskViewState {
  return {
    ...current,
    loading: false,
    stale: current.groups.length > 0 || current.archived.length > 0,
    error,
  }
}

export function applyTaskEvent(
  current: TaskViewState,
  envelope: TaskEnvelope,
): TaskViewState {
  if (current.project && envelope.project !== current.project) return current
  if (envelope.seq <= current.last_seq) return current

  const event = envelope.event
  let groups = current.groups
  let archived = current.archived

  if (event.type === 'group_changed') {
    const group = recalculateProgress(cloneGroup(event.group))
    const isArchived = group.archived_at_ms !== null
    if (isArchived) {
      archived = sortTaskGroups([
        ...archived.filter((item) => item.id !== group.id),
        group,
      ])
      groups = groups.filter((item) => item.id !== group.id)
    } else {
      groups = sortTaskGroups([
        ...groups.filter((item) => item.id !== group.id),
        group,
      ])
      archived = archived.filter((item) => item.id !== group.id)
    }
  } else if (event.type === 'groups_changed') {
    const changed = event.groups.map(recalculateProgress)
    for (const group of changed) {
      if (group.archived_at_ms !== null) {
        archived = sortTaskGroups([...archived.filter((item) => item.id !== group.id), cloneGroup(group)])
        groups = groups.filter((item) => item.id !== group.id)
      } else {
        groups = sortTaskGroups([...groups.filter((item) => item.id !== group.id), cloneGroup(group)])
        archived = archived.filter((item) => item.id !== group.id)
      }
    }
  } else if (event.type === 'tasks_changed') {
    const updates = event.tasks.map(cloneTask)
    const exactId = event.task_id
    const selected = exactId
      ? updates.filter((task) => task.id === exactId)
      : updates

    const updateIn = (list: TaskGroup[]) =>
      list.map((group) => {
        let tasks = group.tasks.map(cloneTask)
        for (const task of selected) {
          if (task.group_id !== group.id) continue
          const index = tasks.findIndex((item) => item.id === task.id)
          tasks = index >= 0
            ? tasks.map((item, i) => i === index ? cloneTask(task) : item)
            : [...tasks, cloneTask(task)]
        }
        return recalculateProgress({ ...cloneGroup(group), tasks })
      })
    groups = updateIn(groups)
    archived = updateIn(archived)
  }

  return {
    ...current,
    groups,
    archived,
    last_seq: envelope.seq,
    last_sequence: {
      ...current.last_sequence,
      [event.type]: envelope.seq,
    },
  }
}

export const applyTaskLiveEvent = applyTaskEvent

export function applyTaskEvents(
  current: TaskViewState,
  envelopes: TaskEnvelope[],
): TaskViewState {
  let view = current
  for (const envelope of envelopes) view = applyTaskEvent(view, envelope)
  return view
}

export function activeTaskCount(view: TaskViewState): number {
  const tasks = [...view.groups, ...view.archived].flatMap((group) => group.tasks)
  return tasks.filter((task) => task.state === 'running' || task.state === 'waiting_answer').length
}

export function taskStateOrder(state: TaskState): number {
  const order: Record<TaskState, number> = {
    running: 0,
    waiting_answer: 1,
    ready: 2,
    blocked: 3,
    failed: 4,
    done: 5,
    skipped: 6,
  }
  return order[state]
}

export function canDone(task: Task): boolean {
  return task.state !== 'running'
}

export function canRetry(task: Task): boolean {
  return task.state === 'failed'
}

export function canSkip(task: Task): boolean {
  return task.state !== 'done' && task.state !== 'skipped'
}

export function canCancel(task: Task): boolean {
  return task.state === 'running' || task.state === 'waiting_answer'
}

export function taskFetchDecision({ hidden, reason }: { hidden: boolean; reason: 'open' | 'retry' | 'poll' }): boolean {
  return reason !== 'poll' || !hidden
}
