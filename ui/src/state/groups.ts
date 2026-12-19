import type { ProjectSummary } from '../api/types'

export interface ProjectGroup {
  /** The group's name, or null for projects with no group. */
  name: string | null
  projects: ProjectSummary[]
}

/** Sorts projects into their groups for the sidebar. */
export function groupProjects(_projects: ProjectSummary[]): ProjectGroup[] {
  if (_projects.length === 0) return []

  const named = new Map<string, ProjectSummary[]>()
  const ungrouped: ProjectSummary[] = []

  for (const project of _projects) {
    const name = project.group && project.group.trim() ? project.group : null
    if (name === null) {
      ungrouped.push(project)
      continue
    }
    const existing = named.get(name)
    if (existing) existing.push(project)
    else named.set(name, [project])
  }

  const byName = (a: ProjectSummary, b: ProjectSummary) =>
    a.name.localeCompare(b.name, undefined, { sensitivity: 'base' })

  const groups: ProjectGroup[] = []
  for (const [name, projects] of named) {
    groups.push({ name, projects: [...projects].sort(byName) })
  }
  groups.sort((a, b) => {
    const aa = a.name ?? ''
    const bb = b.name ?? ''
    return aa.localeCompare(bb, undefined, { sensitivity: 'base' })
  })
  if (ungrouped.length > 0) {
    groups.push({ name: null, projects: [...ungrouped].sort(byName) })
  }
  return groups
}
