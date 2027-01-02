import { describe, expect, it } from 'vitest'

import type { Task, TaskGroup } from '../api/types'
import {
  activeTaskCount,
  applyTaskEvent,
  applyTaskSnapshot,
  emptyTaskView,
  recalculateProgress,
  sortTasks,
} from './tasks'

function deepFreeze<T>(value: T): T {
  if (value && typeof value === 'object') {
    Object.values(value).forEach(deepFreeze)
    Object.freeze(value)
  }
  return value
}

function task(id: string, state: Task['state'] = 'ready', order = 1): Task {
  return {
    id,
    group_id: 'g1',
    title: id,
    details: '',
    kind: 'ai',
    target: null,
    state,
    depends_on: [],
    related: [],
    order,
    created_at_ms: order,
    updated_at_ms: order,
    started_at_ms: null,
    answered_at_ms: null,
    finished_at_ms: null,
    result: null,
    error: null,
    session_id: `task-${id}`,
    card_id: null,
    attempt_no: 0,
    source: 'page',
    source_lead_id: null,
    command: null,
    waiting_detail: null,
  }
}

function group(tasks: Task[], archivedAt: number | null = null): TaskGroup {
  return {
    id: 'g1',
    name: 'Feature',
    order: 1,
    archive_after_hours: 24,
    created_at_ms: 1,
    updated_at_ms: 1,
    archived_at_ms: archivedAt,
    restored_at_ms: null,
    progress: { done: 0, skipped: 0, total: tasks.length },
    tasks,
  }
}

describe('task store state', () => {
  it('groups and sorts tasks and recalculates progress', () => {
    const view = applyTaskSnapshot(emptyTaskView('demo'), [
      recalculateProgress(group([
        task('done', 'done', 3),
        task('running', 'running', 1),
        task('blocked', 'blocked', 2),
      ])),
    ])
    expect(view.groups[0].tasks.map((item) => item.id)).toEqual(['running', 'blocked', 'done'])
    expect(view.groups[0].progress).toEqual({ done: 1, skipped: 0, total: 3 })
    expect(sortTasks(view.groups[0].tasks).map((item) => item.id)).toEqual(['running', 'blocked', 'done'])
  })

  it('accepts live updates without mutating prior state and rejects old duplicates', () => {
    const prior = applyTaskSnapshot(emptyTaskView('demo'), [group([task('a')])])
    deepFreeze(prior)
    const next = applyTaskEvent(prior, {
      project: 'demo',
      card: '',
      seq: 2,
      at_ms: 2,
      event: { type: 'tasks_changed', task_id: 'a', tasks: [task('a', 'running')] },
    })
    expect(next.groups[0].tasks[0].state).toBe('running')
    expect(prior.groups[0].tasks[0].state).toBe('ready')
    expect(applyTaskEvent(next, {
      project: 'demo',
      card: '',
      seq: 2,
      at_ms: 3,
      event: { type: 'tasks_changed', task_id: 'a', tasks: [task('a', 'done')] },
    })).toBe(next)
  })

  it('moves groups into archive and back live and counts active tasks', () => {
    let view = applyTaskSnapshot(emptyTaskView('demo'), [group([task('a', 'running')])])
    view = applyTaskEvent(view, {
      project: 'demo',
      card: '',
      seq: 1,
      at_ms: 1,
      event: { type: 'group_changed', group: group([task('a', 'running')], 10) },
    })
    expect(view.groups).toEqual([])
    expect(view.archived).toHaveLength(1)
    view = applyTaskEvent(view, {
      project: 'demo',
      card: '',
      seq: 2,
      at_ms: 2,
      event: { type: 'group_changed', group: group([task('a', 'waiting_answer')]) },
    })
    expect(view.archived).toEqual([])
    expect(activeTaskCount(view)).toBe(1)
  })
})
