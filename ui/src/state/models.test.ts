import { describe, expect, it } from 'vitest'

import type { ModelInfo } from '../api/types'
import { describeModel, filterModels, findModel, groupModels, modelLabel } from './models'

const gw = (id: string): ModelInfo => ({ provider: 'gateway-by-key', id, name: id })
const catalog: ModelInfo[] = [
  gw('contact/tokenrouter/deepseek-v4.1-flash-1214-free'),
  gw('account2/tokenrouter/deepseek-v4.1-flash-1214-free'),
  gw('contact/tokenrouter/Minimax-m3'),
  gw('education/nvidia/meta/llama-4-70b'),
  gw('groq/llama-4-8b:free'),
  gw('solo-model'),
  { provider: 'anthropic', id: 'claude-sonnet-5', name: 'Claude Sonnet 5' },
]

describe('describeModel', () => {
  it('splits a gateway path into its route and the model', () => {
    expect(describeModel('gateway-by-key', 'contact/tokenrouter/deepseek-v4.1-flash-1214-free')).toEqual({
      key: 'gateway-by-key/contact/tokenrouter/deepseek-v4.1-flash-1214-free',
      provider: 'gateway-by-key',
      id: 'contact/tokenrouter/deepseek-v4.1-flash-1214-free',
      group: 'contact/tokenrouter',
      name: 'deepseek-v4.1-flash-1214-free',
      upstream: 'tokenrouter',
      free: true,
    })
  })

  it('keeps the rest of a longer path as the name', () => {
    expect(describeModel('gateway-by-key', 'education/nvidia/meta/llama-4-70b')).toMatchObject({
      group: 'education/nvidia',
      name: 'meta/llama-4-70b',
      upstream: 'nvidia',
      free: false,
    })
  })

  it('uses the first part alone when there are two', () => {
    expect(describeModel('gateway-by-key', 'groq/llama-4-8b:free')).toMatchObject({ group: 'groq', name: 'llama-4-8b:free', upstream: 'groq', free: true })
  })

  it('groups an ID with no path by its provider', () => {
    expect(describeModel('anthropic', 'claude-sonnet-5')).toMatchObject({ group: 'anthropic', name: 'claude-sonnet-5', upstream: 'anthropic', free: false })
  })

  it('sees free only at the end of the ID', () => {
    expect(describeModel('p', 'a/b/freedom-1').free).toBe(false)
    expect(describeModel('p', 'a/b/x-FREE').free).toBe(true)
    expect(describeModel('p', 'a/free/x').free).toBe(false)
  })
})

describe('groupModels', () => {
  it('puts groups and their models in alphabetical order, ignoring case', () => {
    const groups = groupModels(catalog)
    expect(groups.map((g) => g.label)).toEqual(['account2/tokenrouter', 'anthropic', 'contact/tokenrouter', 'education/nvidia', 'gateway-by-key', 'groq'])
    expect(groups[2].entries.map((e) => e.name)).toEqual(['deepseek-v4.1-flash-1214-free', 'Minimax-m3'])
    expect(groups[4].entries.map((e) => e.id)).toEqual(['solo-model'])
    expect(groups.flatMap((g) => g.entries)).toHaveLength(catalog.length)
  })

  it('gives nothing for an empty list', () => {
    expect(groupModels([])).toEqual([])
  })
})

describe('filterModels', () => {
  it('keeps models in which every word typed appears, in any order and case', () => {
    expect(filterModels(catalog, 'DEEPSEEK contact', false).map((m) => m.id)).toEqual(['contact/tokenrouter/deepseek-v4.1-flash-1214-free'])
    expect(filterModels(catalog, '  tokenrouter  ', false)).toHaveLength(3)
    expect(filterModels(catalog, 'sonnet', false).map((m) => m.provider)).toEqual(['anthropic'])
    expect(filterModels(catalog, 'no-such-thing', false)).toEqual([])
  })

  it('searches the name as well as the ID', () => {
    expect(filterModels(catalog, 'Claude Sonnet', false)).toHaveLength(1)
  })

  it('returns everything, in the order given, for an empty search', () => {
    expect(filterModels(catalog, '', false)).toEqual(catalog)
  })

  it('can keep only free models', () => {
    expect(filterModels(catalog, '', true).map((m) => m.id)).toEqual([
      'contact/tokenrouter/deepseek-v4.1-flash-1214-free',
      'account2/tokenrouter/deepseek-v4.1-flash-1214-free',
      'groq/llama-4-8b:free',
    ])
    expect(filterModels(catalog, 'account2', true)).toHaveLength(1)
  })
})

describe('modelLabel', () => {
  it('shows the route and the model, so two accounts do not look the same', () => {
    expect(modelLabel('gateway-by-key/contact/tokenrouter/deepseek-v4.1-flash-1214-free')).toBe('contact/tokenrouter · deepseek-v4.1-flash-1214-free')
    expect(modelLabel('gateway-by-key/account2/tokenrouter/deepseek-v4.1-flash-1214-free')).toBe('account2/tokenrouter · deepseek-v4.1-flash-1214-free')
    expect(modelLabel('gateway-by-key/groq/llama-4-8b:free')).toBe('groq · llama-4-8b:free')
    expect(modelLabel('gateway-by-key/education/nvidia/meta/llama-4-70b')).toBe('education/nvidia · meta/llama-4-70b')
  })

  it('shows a plain model by its ID alone', () => {
    expect(modelLabel('anthropic/claude-sonnet-5')).toBe('claude-sonnet-5')
    expect(modelLabel('fake/fake-large')).toBe('fake-large')
    expect(modelLabel('scenario:echo')).toBe('scenario:echo')
  })

  it('says default when the card has no model', () => {
    expect(modelLabel(null)).toBe('default')
    expect(modelLabel('')).toBe('default')
  })
})

describe('findModel', () => {
  it('finds a saved model by provider and ID, or by ID alone', () => {
    expect(findModel(catalog, 'anthropic/claude-sonnet-5')).toBe(catalog[6])
    expect(findModel(catalog, 'gateway-by-key/groq/llama-4-8b:free')).toBe(catalog[4])
    expect(findModel(catalog, 'solo-model')).toBe(catalog[5])
  })

  it('finds a saved model given as a bare multi-part ID', () => {
    expect(findModel(catalog, 'contact/tokenrouter/deepseek-v4.1-flash-1214-free')).toBe(catalog[0])
    expect(findModel(catalog, 'groq/llama-4-8b:free')).toBe(catalog[4])
  })

  it('gives null for a model that has left the list, and for none', () => {
    expect(findModel(catalog, 'gateway-by-key/contact/tokenrouter/deepseek-v4.1-flash-1017-free')).toBeNull()
    expect(findModel(catalog, null)).toBeNull()
    expect(findModel([], 'anthropic/claude-sonnet-5')).toBeNull()
  })
})