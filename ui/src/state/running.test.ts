import { describe, expect, it } from 'vitest'

import type { RunningSnapshot } from '../api/types'
import {
  activeRunningCount,
  applyRunningEvent,
  applyRunningSnapshot,
  boundedRunningOutput,
  emptyRunningView,
  runningEngineAction,
  runningElapsed,
  runningSectionEmptyText,
  runningFetchDecision,
} from './running'

function deepFreeze<T>(value: T): T {
  if (value && typeof value === 'object') {
    Object.values(value).forEach(deepFreeze)
    Object.freeze(value)
  }
  return value
}

function snapshot(): RunningSnapshot {
  return {
    generated_ms: 1_700_000_000_000,
    shells: [
      {
        id: 'ai:project-a:card-a:call-1',
        source: 'ai',
        project_id: 'project-a',
        project_name: 'Project A',
        card_id: 'card-a',
        card_name: 'Card A',
        device_id: 'local',
        command: 'npm run dev',
        started_ms: 1_700_000_000_000,
        output_tail: 'starting',
        state: 'running',
      },
      {
        id: 'runner:project-b:card-b:task-1',
        source: 'runner',
        project_id: 'project-b',
        project_name: 'Project B',
        card_id: 'card-b',
        card_name: 'Runner',
        device_id: 'local',
        command: 'cargo test',
        started_ms: 1_700_000_000_050,
        output_tail: '',
        state: 'waiting for approval',
      },
    ],
    background: [
      {
        id: 'background-1',
        name: 'node',
        pid: 100,
        child_count: 2,
        cpu_percent: null,
        memory_bytes: null,
        started_ms: 1_700_000_000_100,
        project_id: 'project-a',
        project_name: 'Project A',
        card_id: 'card-a',
        card_name: 'Card A',
      },
    ],
    engines: [
      {
        id: 'engine-1',
        state: 'running',
        pid: 90,
        tracking: false,
        cpu_percent: 3.5,
        memory_bytes: 1_000_000,
        started_ms: 1_699_999_999_000,
        project_id: 'project-a',
        project_name: 'Project A',
        card_id: 'card-a',
        card_name: 'Card A',
      },
    ],
    recent: [],
  }
}

describe('running snapshot state', () => {
  it('counts live Shells, Background and Engines but not Recent', () => {
    const withRecent = snapshot()
    withRecent.recent.push({
      id: 'recent-1',
      source: 'ai',
      result: 'success',
      project_id: 'project-a',
      project_name: 'Project A',
      card_id: 'card-a',
      card_name: 'Card A',
      device_id: 'local',
      command: 'echo done',
      started_ms: 1,
      finished_ms: 2,
      duration_ms: 1,
      output_tail: 'done',
    })
    const view = applyRunningSnapshot(emptyRunningView(), withRecent)
    expect(activeRunningCount(view)).toBe(4)
  })

  it('keeps started_ms and computes elapsed time without server-side elapsed', () => {
    const started = snapshot().shells[0].started_ms
    expect(snapshot().shells[0]).not.toHaveProperty('elapsed_ms')
    expect(runningElapsed(started, started + 65_000)).toBe(65_000)
    expect(runningElapsed(started + 5_000, started)).toBe(0)
  })
})

describe('running live events', () => {
  it('folds an AI shell output and finish without mutating its input', () => {
    const original = deepFreeze(applyRunningSnapshot(emptyRunningView(), snapshot()))
    const output = applyRunningEvent(original, {
      project: 'project-a',
      card: 'card-a',
      seq: 11,
      at_ms: 1_700_000_000_500,
      event: { type: 'tool_output', call_id: 'call-1', text: 'ready\nlistening' },
    })
    const finished = applyRunningEvent(output, {
      project: 'project-a',
      card: 'card-a',
      seq: 12,
      at_ms: 1_700_000_001_000,
      event: {
        type: 'tool_finished',
        call_id: 'call-1',
        is_error: false,
        text: 'server ready',
        duration_ms: 1_000,
      },
    })

    expect(original.shells[0].output_tail).toBe('starting')
    expect(output.shells[0].output_tail).toBe('ready\nlistening')
    expect(finished.shells.some((shell) => shell.id.endsWith('call-1'))).toBe(false)
    expect(finished.recent[0]).toMatchObject({
      id: 'ai:project-a:card-a:call-1',
      result: 'success',
      duration_ms: 1_000,
      output_tail: 'server ready',
    })
  })

  it('folds runner output and a stopped task without requeueing it', () => {
    const start = applyRunningSnapshot(emptyRunningView(), snapshot())
    const output = applyRunningEvent(start, {
      project: 'project-b',
      card: 'card-b',
      seq: 4,
      at_ms: 1_700_000_000_700,
      event: {
        type: 'runner_output',
        source: 'runner',
        task_id: 'task-1',
        stream: 'stdout',
        text: 'checking\n',
      },
    })
    const finished = applyRunningEvent(output, {
      project: 'project-b',
      card: 'card-b',
      seq: 5,
      at_ms: 1_700_000_000_900,
      event: {
        type: 'runner_finished',
        source: 'runner',
        task_id: 'task-1',
        exit_code: null,
        timed_out: false,
        stopped: true,
        duration_ms: 850,
        output_tail: 'stopped by you',
      },
    })
    expect(output.shells[1].output_tail).toBe('checking\n')
    expect(finished.shells.some((shell) => shell.id.endsWith('task-1'))).toBe(false)
    expect(finished.recent[0]).toMatchObject({
      source: 'runner',
      result: 'stopped',
      duration_ms: 850,
    })
  })

  it('ignores old sequences, unknown events and shell events not in the snapshot', () => {
    const view = applyRunningSnapshot(emptyRunningView(), snapshot())
    const current = applyRunningEvent(view, {
      project: 'project-a',
      card: 'card-a',
      seq: 20,
      at_ms: 1,
      event: { type: 'tool_output', call_id: 'call-1', text: 'new' },
    })
    expect(
      applyRunningEvent(current, {
        project: 'project-a',
        card: 'card-a',
        seq: 19,
        at_ms: 2,
        event: { type: 'tool_output', call_id: 'call-1', text: 'old' },
      }),
    ).toBe(current)
    expect(
      applyRunningEvent(current, {
        project: 'project-a',
        card: 'card-a',
        seq: 21,
        at_ms: 3,
        event: { type: 'notice', text: 'not a shell event' },
      }),
    ).toBe(current)
    expect(
      applyRunningEvent(current, {
        project: 'project-z',
        card: 'card-z',
        seq: 1,
        at_ms: 4,
        event: { type: 'tool_output', call_id: 'missing', text: 'unknown' },
      }),
    ).toBe(current)
  })
})

describe('bounded output and recent commands', () => {
  it('keeps the final 8 KiB and at most 20 lines', () => {
    const lines = Array.from({ length: 30 }, (_, index) => `line-${index}`).join('\n')
    const large = `${'x'.repeat(9_000)}\n${lines}`
    const bounded = boundedRunningOutput(large)
    const bytes = new TextEncoder().encode(bounded).byteLength
    expect(bytes).toBeLessThanOrEqual(8 * 1024)
    expect(bounded.split('\n')).toHaveLength(20)
    expect(bounded.endsWith('line-29')).toBe(true)
  })

  it('keeps only the newest 100 Recent rows', () => {
    let view = emptyRunningView()
    const data = snapshot()
    data.recent = Array.from({ length: 110 }, (_, index) => ({
      id: `recent-${index}`,
      source: 'ai' as const,
      result: 'success' as const,
      project_id: 'project-a',
      project_name: 'Project A',
      card_id: 'card-a',
      card_name: 'Card A',
      device_id: 'local',
      command: `command-${index}`,
      started_ms: index,
      finished_ms: index + 1,
      duration_ms: 1,
      output_tail: '',
    }))
    view = applyRunningSnapshot(view, data)
    expect(view.recent).toHaveLength(100)
    expect(view.recent[0].id).toBe('recent-109')
    expect(view.recent[99].id).toBe('recent-10')
  })
})

describe('running server contract corrections', () => {
  it('takes a live AI shell device id from known rows and leaves unknown devices unknown', () => {
    const data = snapshot()
    data.shells[0].device_id = 'remote-a'
    let view = applyRunningSnapshot(emptyRunningView(), data)
    view = applyRunningEvent(view, {
      project: 'project-a',
      card: 'card-a',
      seq: 30,
      at_ms: 1_700_000_001_500,
      event: { type: 'tool_started', call_id: 'call-2', name: 'shell', args: { command: 'echo remote' } },
    })
    expect(view.shells.find((shell) => shell.id.endsWith(':call-2'))?.device_id).toBe('remote-a')

    view = applyRunningEvent(emptyRunningView(), {
      project: 'project-z',
      card: 'card-z',
      seq: 1,
      at_ms: 1_700_000_001_600,
      event: { type: 'tool_started', call_id: 'call-unknown', name: 'shell', args: { cmd: 'echo unknown' } },
    })
    expect(view.shells[0].device_id).toBe('')
  })

  it('matches AI live output only by the exact opaque call ID', () => {
    const data = snapshot()
    const suffixRow = {
      ...data.shells[0],
      id: 'ai:project-a:card-a:prefix:1',
      output_tail: 'wrong row',
    }
    const exactRow = {
      ...data.shells[0],
      id: 'ai:project-a:card-a:1',
      output_tail: 'exact row',
    }
    data.shells = [suffixRow, exactRow]
    const start = applyRunningSnapshot(emptyRunningView(), data)
    const output = applyRunningEvent(start, {
      project: 'project-a',
      card: 'card-a',
      seq: 31,
      at_ms: 1_700_000_002_000,
      event: { type: 'tool_output', call_id: '1', text: 'new exact output' },
    })
    expect(output.shells.find((shell) => shell.id === suffixRow.id)?.output_tail).toBe('wrong row')
    expect(output.shells.find((shell) => shell.id === exactRow.id)?.output_tail).toBe('new exact output')
  })

  it('uses only stopped for runner_finished and does not infer it from output text', () => {
    const start = applyRunningSnapshot(emptyRunningView(), snapshot())
    const finished = applyRunningEvent(start, {
      project: 'project-b',
      card: 'card-b',
      seq: 6,
      at_ms: 1_700_000_001_000,
      event: {
        type: 'runner_finished',
        source: 'runner',
        task_id: 'task-1',
        exit_code: 1,
        timed_out: false,
        stopped: false,
        duration_ms: 900,
        output_tail: 'stopped by you',
      },
    })
    expect(finished.recent[0].result).toBe('error')
  })
})

describe('running page snapshot decisions', () => {
  it('fetches open, Retry and after-stop while hidden, but only polls while visible', () => {
    expect(runningFetchDecision({ reason: 'open', hidden: true })).toBe(true)
    expect(runningFetchDecision({ reason: 'retry', hidden: true })).toBe(true)
    expect(runningFetchDecision({ reason: 'after-stop', hidden: true })).toBe(true)
    expect(runningFetchDecision({ reason: 'poll', hidden: true })).toBe(false)
    expect(runningFetchDecision({ reason: 'poll', hidden: false })).toBe(true)
  })

  it('shows loading text until the first snapshot arrives', () => {
    expect(runningSectionEmptyText(emptyRunningView(), 'shells')).toBe('Loading Running snapshot…')
    expect(runningSectionEmptyText(applyRunningSnapshot(emptyRunningView(), snapshot()), 'shells'))
      .toBe('No active shells.')
  })
})

describe('running engine row actions', () => {
  it('keeps a stored card engine as a card action', () => {
    expect(runningEngineAction({
      project_id: 'project-a',
      card_id: 'card-a',
    })).toEqual({
      kind: 'card',
      project: 'project-a',
      card: 'card-a',
    })
  })

  it('turns chat:c1 into a chat action', () => {
    expect(runningEngineAction({
      project_id: 'project-a',
      card_id: 'chat:c1',
    })).toEqual({
      kind: 'chat',
      project: 'project-a',
      chat: 'c1',
    })
  })

  it('preserves punctuation and further colons after chat:', () => {
    expect(runningEngineAction({
      project_id: 'project-a',
      card_id: 'chat:client/a:b!c',
    })).toEqual({
      kind: 'chat',
      project: 'project-a',
      chat: 'client/a:b!c',
    })
  })

  it('keeps an ID that contains chat elsewhere as a card', () => {
    expect(runningEngineAction({
      project_id: 'project-a',
      card_id: 'card-chat:main',
    })).toEqual({
      kind: 'card',
      project: 'project-a',
      card: 'card-chat:main',
    })
  })
})
