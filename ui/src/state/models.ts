import type { ModelInfo } from '../api/types'

/** One model as the picker shows it. */
export interface ModelEntry {
  /** `provider/id`: what a card saves and what recents and favourites are kept by. */
  key: string
  provider: string
  id: string
  /** The heading it is listed under: the gateway route, or the provider for an ID with no `/`. */
  group: string
  /** The ID without its group. */
  name: string
  /** The last part of the group: who actually serves the model. */
  upstream: string
  /** True when the ID ends in `-free` or `:free`. */
  free: boolean
}

export interface ModelGroup {
  label: string
  entries: ModelEntry[]
}

export function describeModel(_provider: string, _id: string): ModelEntry {
  const parts = _id.split('/').filter((part) => part.length > 0)
  let group: string
  let name: string
  if (parts.length >= 3) {
    group = parts.slice(0, 2).join('/')
    name = parts.slice(2).join('/')
  } else if (parts.length === 2) {
    group = parts[0]
    name = parts[1]
  } else if (parts.length === 1) {
    group = _provider
    name = parts[0]
  } else {
    group = _provider
    name = _id
  }

  const upstream = group.split('/').filter((part) => part.length > 0).pop() ?? _provider
  const lower = _id.toLowerCase()
  return {
    key: `${_provider}/${_id}`,
    provider: _provider,
    id: _id,
    group,
    name,
    upstream,
    free: lower.endsWith('-free') || lower.endsWith(':free'),
  }
}

/** Groups in alphabetical order, entries in alphabetical order of their names; case is ignored. */
export function groupModels(_models: ModelInfo[]): ModelGroup[] {
  const groups = new Map<string, ModelEntry[]>()
  for (const model of _models) {
    const entry = describeModel(model.provider, model.id)
    const existing = groups.get(entry.group)
    if (existing) existing.push(entry)
    else groups.set(entry.group, [entry])
  }

  const compareText = (a: string, b: string) =>
    a.localeCompare(b, undefined, { sensitivity: 'base' })
  return [...groups.entries()]
    .sort(([a], [b]) => compareText(a, b))
    .map(([label, entries]) => ({
      label,
      entries: [...entries].sort((a, b) => {
        const name = compareText(a.name, b.name)
        return name !== 0 ? name : compareText(a.id, b.id)
      }),
    }))
}

/** Keeps the models in which every word of `query` appears (in the provider, the ID or the name), and only free ones when asked. */
export function filterModels(_models: ModelInfo[], _query: string, _freeOnly: boolean): ModelInfo[] {
  const words = _query.trim().toLowerCase().split(/\s+/).filter((word) => word.length > 0)
  return _models.filter((model) => {
    const entry = describeModel(model.provider, model.id)
    const haystack = `${entry.provider} ${entry.id} ${entry.name}`.toLowerCase()
    return (!_freeOnly || entry.free) && words.every((word) => haystack.includes(word))
  })
}

/** What a card shows for its saved model (`provider/id`, or null for the engine's default). */
export function modelLabel(_saved: string | null): string {
  if (!_saved) return 'default'
  const slash = _saved.indexOf('/')
  if (slash < 0) return _saved

  const id = _saved.slice(slash + 1)
  if (!id) return _saved
  const parts = id.split('/').filter((part) => part.length > 0)
  if (parts.length === 0) return id
  if (parts.length === 1) return parts[0]

  let group: string
  let name: string
  if (parts.length >= 3) {
    group = parts.slice(0, 2).join('/')
    name = parts.slice(2).join('/')
  } else {
    group = parts[0]
    name = parts[1]
  }
  return `${group} · ${name}`
}

/** The listed model a card's saved value means, or null when it is no longer in the list. */
export function findModel(_models: ModelInfo[], _saved: string | null): ModelInfo | null {
  if (!_saved) return null
  const slash = _saved.indexOf('/')
  if (slash < 0) {
    return _models.find((model) => model.id === _saved) ?? null
  }

  const provider = _saved.slice(0, slash)
  const id = _saved.slice(slash + 1)
  return (
    _models.find((model) => model.provider === provider && model.id === id) ??
    _models.find((model) => model.id === _saved) ??
    null
  )
}