import { describe, expect, it } from 'vitest'

import type { PromptSection } from '../api/types'
import {
  hasUnsavedPromptChanges,
  promptBadge,
  promptResetLabel,
  promptViewText,
  shouldConfirmPromptClose,
} from './prompts'

/*
 * Contract:
 * promptBadge(section, scope): 'Default' | 'Edited' | 'Edited for this project' | 'Locked'
 * promptResetLabel(section, scope): 'Reset to default' | 'Use the all-projects text'
 * promptViewText(section, scope): string, the lower-level/default text the UI can show
 * hasUnsavedPromptChanges(saved: string, draft: string): boolean
 * shouldConfirmPromptClose(dirty: boolean): boolean
 * All functions are pure and preserve blank text and placeholder braces.
 */

function section(overrides: Partial<PromptSection> = {}): PromptSection {
  return {
    key: 'notes',
    title: 'Notes',
    help: 'How cards use notes and the plan.',
    editable: true,
    placeholders: ['notes', 'notes_detail', 'plan'],
    default_text: 'Read {notes}, {notes_detail} and {plan}.',
    global_text: null,
    project_text: null,
    source: 'default',
    text: 'Read {notes}, {notes_detail} and {plan}.',
    ...overrides,
  }
}

describe('prompt labels', () => {
  it('shows default, global edit, project edit and locked badges', () => {
    expect(promptBadge(section(), 'global')).toBe('Default')
    expect(promptBadge(section({ source: 'global', global_text: 'edited' }), 'global')).toBe('Edited')
    expect(promptBadge(section({ source: 'project' }), 'project')).toBe('Edited for this project')
    expect(promptBadge(section({ key: 'tools', editable: false }), 'global')).toBe('Locked')
  })

  it('resets a global edit to default and a project edit to all-projects text', () => {
    expect(promptResetLabel(section(), 'global')).toBe('Reset to default')
    expect(
      promptResetLabel(
        section({ global_text: 'global text', source: 'project' }),
        'project',
      ),
    ).toBe('Use the all-projects text')
  })
})

describe('prompt preview and drafts', () => {
  it('shows the default globally and the global or default text for a project', () => {
    const globalEdit = section({
      global_text: 'Global: {notes}.',
      text: 'Global: {notes}.',
      source: 'global',
    })
    expect(promptViewText(globalEdit, 'global')).toBe(globalEdit.default_text)
    expect(promptViewText(globalEdit, 'project')).toBe('Global: {notes}.')

    const projectEdit = section({
      source: 'project',
      global_text: 'All projects: {notes}.',
      project_text: 'This project.',
      text: 'This project.',
    })
    expect(promptViewText(projectEdit, 'project')).toBe('All projects: {notes}.')
  })

  it('preserves blank drafts, placeholders and exact unsaved changes', () => {
    expect(hasUnsavedPromptChanges('saved', 'saved')).toBe(false)
    expect(hasUnsavedPromptChanges('saved', '')).toBe(true)
    expect(hasUnsavedPromptChanges('{notes}', '{notes} {unknown}')).toBe(true)
    expect(shouldConfirmPromptClose(false)).toBe(false)
    expect(shouldConfirmPromptClose(true)).toBe(true)
  })
})
