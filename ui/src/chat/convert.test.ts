import type { ThreadMessageLike } from '@assistant-ui/react'
import { describe, expect, it } from 'vitest'

import type { ChatItem } from '../state/events'
import { toThreadMessages } from './convert'

const user = (id: string, text: string): ChatItem => ({ kind: 'user', id, at_ms: 1000, text })
const thinking = (id: string, text: string, streaming = false): ChatItem => ({ kind: 'thinking', id, at_ms: 1000, text, streaming })
const reply = (id: string, text: string, streaming = false): ChatItem => ({ kind: 'assistant', id, at_ms: 1000, text, streaming })
const notice = (id: string, text: string, level: 'info' | 'warning' = 'warning'): ChatItem => ({ kind: 'notice', id, at_ms: 1000, text, level })
const failure = (id: string, text: string): ChatItem => ({ kind: 'error', id, at_ms: 1000, text })
const tool = (id: string, status: 'running' | 'done' | 'error', output = ''): ChatItem => ({
  kind: 'tool',
  id,
  at_ms: 1000,
  call_id: `call-${id}`,
  name: 'bash',
  args: { command: 'ls' },
  output,
  status,
  duration_ms: status === 'running' ? null : 12,
})

type Part = { type: string; text?: string; toolCallId?: string; toolName?: string; result?: unknown; isError?: boolean }

function parts(message: ThreadMessageLike): Part[] {
  return typeof message.content === 'string'
    ? [{ type: 'text', text: message.content }]
    : (message.content as unknown as Part[])
}

const text = (message: ThreadMessageLike) =>
  parts(message)
    .filter((p) => p.type === 'text')
    .map((p) => p.text)
    .join('')

describe('toThreadMessages', () => {
  it('gives nothing for an empty chat', () => {
    expect(toThreadMessages([])).toEqual([])
  })

  it('turns a simple exchange into a user and an assistant message', () => {
    const messages = toThreadMessages([user('1', 'Hi'), reply('2', 'Hello')])
    expect(messages.map((m) => m.role)).toEqual(['user', 'assistant'])
    expect(text(messages[0])).toBe('Hi')
    expect(text(messages[1])).toBe('Hello')
  })

  it('joins replies and tool calls between two human messages into one assistant message', () => {
    const messages = toThreadMessages([
      user('1', 'Count the files'),
      reply('2', 'Let me look.'),
      tool('3', 'done', 'a.txt\nb.txt'),
      reply('4', 'Two files.'),
      user('5', 'Thanks'),
      reply('6', 'Any time.'),
    ])
    expect(messages.map((m) => m.role)).toEqual(['user', 'assistant', 'user', 'assistant'])

    const middle = parts(messages[1])
    expect(middle.map((p) => p.type)).toEqual(['text', 'tool-call', 'text'])
    expect(middle[0].text).toBe('Let me look.')
    expect(middle[1]).toMatchObject({ toolCallId: 'call-3', toolName: 'bash' })
    expect(JSON.stringify(middle[1].result)).toContain('a.txt')
    expect(middle[2].text).toBe('Two files.')
    expect(text(messages[3])).toBe('Any time.')
  })

  it('leaves a running tool call without a result and marks a failed one', () => {
    const running = parts(toThreadMessages([tool('1', 'running')])[0])
    expect(running[0].type).toBe('tool-call')
    expect(running[0].result).toBeUndefined()

    const failed = parts(toThreadMessages([tool('1', 'error', 'exit 1')])[0])
    expect(failed[0].isError).toBe(true)
    expect(JSON.stringify(failed[0].result)).toContain('exit 1')
  })

  it('shows notices as system messages that split the assistant messages around them', () => {
    const messages = toThreadMessages([reply('1', 'Working'), notice('2', 'Retrying'), reply('3', 'Done')])
    expect(messages.map((m) => m.role)).toEqual(['assistant', 'system', 'assistant'])
    expect(text(messages[1])).toBe('Retrying')
  })

  it('passes on what kind of row a notice or a failure is', () => {
    const messages = toThreadMessages([
      user('1', 'hi'),
      notice('2', 'The engine is retrying in 4s (try 2 of 3): 429'),
      failure('3', '404 model not available'),
      notice('4', 'Run aborted', 'info'),
    ])
    expect(messages.map((m) => m.role)).toEqual(['user', 'system', 'system', 'system'])
    expect(messages.slice(1).map((m) => m.metadata?.custom)).toEqual([
      { kind: 'notice', level: 'warning' },
      { kind: 'error' },
      { kind: 'notice', level: 'info' },
    ])
    expect(text(messages[2])).toBe('404 model not available')
    expect(messages[0].metadata?.custom).toBeUndefined()
  })

  it('passes a notice text through unchanged', () => {
    const noticeText = 'The engine is retrying in 4s (try 2 of 3): <message>'
    const messages = toThreadMessages([notice('1', noticeText)])
    expect(text(messages[0])).toBe(noticeText)
  })

  it('turns thinking items into reasoning parts inside the assistant message', () => {
    const messages = toThreadMessages([
      user('1', 'Plan this'),
      thinking('2', 'Let me reason first.', false),
      reply('3', 'Here is the plan.'),
    ])
    expect(messages.map((m) => m.role)).toEqual(['user', 'assistant'])
    const content = parts(messages[1])
    expect(content.map((p) => p.type)).toEqual(['reasoning', 'text'])
    expect(content[0].text).toBe('Let me reason first.')
    expect(content[1].text).toBe('Here is the plan.')

    const hidden = toThreadMessages([
      user('1', 'Plan this'),
      thinking('2', 'Hidden thought', false),
      reply('3', 'Visible reply'),
    ], { showThinking: false })
    expect(parts(hidden[1]).map((p) => p.type)).toEqual(['text'])
  })

  it('gives every message a stable id of its own', () => {
    const items = [user('1', 'a'), reply('2', 'b'), tool('3', 'done', 'x'), user('4', 'c'), reply('5', 'd')]
    const first = toThreadMessages(items).map((m) => m.id)
    expect(first.every((id) => typeof id === 'string' && id.length > 0)).toBe(true)
    expect(new Set(first).size).toBe(first.length)
    const grown = toThreadMessages([...items, reply('6', 'e', true)]).map((m) => m.id)
    expect(grown.slice(0, first.length - 1)).toEqual(first.slice(0, -1))
  })
})
