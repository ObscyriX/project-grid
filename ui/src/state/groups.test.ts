import { describe, expect, it } from 'vitest'

import type { ProjectSummary } from '../api/types'
import { groupProjects } from './groups'

const project = (name: string, group: string | null): ProjectSummary => ({
  id: name.toLowerCase(),
  name,
  group,
  running: false,
  cards: [],
})

describe('groupProjects', () => {
  it('gives nothing for no projects', () => {
    expect(groupProjects([])).toEqual([])
  })

  it('sorts groups and the projects in them by name, ignoring case, with ungrouped projects last', () => {
    const groups = groupProjects([
      project('zebra', 'shop'),
      project('Loose', null),
      project('apple', 'Billing'),
      project('Mango', 'shop'),
      project('also-loose', ''),
      project('Cart', 'shop'),
    ])
    expect(groups.map((g) => [g.name, g.projects.map((p) => p.name)])).toEqual([
      ['Billing', ['apple']],
      ['shop', ['Cart', 'Mango', 'zebra']],
      [null, ['also-loose', 'Loose']],
    ])
  })

  it('leaves out the ungrouped section when every project has a group', () => {
    expect(groupProjects([project('a', 'g')]).map((g) => g.name)).toEqual(['g'])
  })
})
