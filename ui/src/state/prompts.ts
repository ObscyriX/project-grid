import type { PromptSection } from '../api/types'

export type PromptDialogScope = 'global' | 'project'

export function promptBadge(
  section: PromptSection,
  scope: PromptDialogScope,
): 'Default' | 'Edited' | 'Edited for this project' | 'Locked' {
  if (!section.editable) return 'Locked'
  if (scope === 'project') {
    if (section.source === 'project') return 'Edited for this project'
    if (section.source === 'global') return 'Edited'
  } else if (section.source === 'global') {
    return 'Edited'
  }
  return 'Default'
}

export function promptResetLabel(
  _section: PromptSection,
  scope: PromptDialogScope,
): 'Reset to default' | 'Use the all-projects text' {
  return scope === 'project'
    ? 'Use the all-projects text'
    : 'Reset to default'
}

export function promptViewText(
  section: PromptSection,
  scope: PromptDialogScope,
): string {
  if (scope === 'global') return section.default_text
  return section.global_text !== null ? section.global_text : section.default_text
}

export function hasUnsavedPromptChanges(saved: string, draft: string): boolean {
  return saved !== draft
}

export function shouldConfirmPromptClose(dirty: boolean): boolean {
  return dirty
}

export function canResetPrompt(
  section: PromptSection,
  scope: PromptDialogScope,
  dirty: boolean,
): boolean {
  if (dirty) return true
  return scope === 'project'
    ? section.project_text !== null
    : section.global_text !== null
}

export function promptSaveSuccessText(section: PromptSection): string {
  return section.key === 'user_chat'
    ? 'Saved. The next User Chat message uses the new text.'
    : 'Saved. Running cards use the new text after their current run.'
}

export function promptResetSuccessText(section: PromptSection): string {
  return section.key === 'user_chat'
    ? 'Reset. The next User Chat message uses the new text.'
    : 'Reset. Running cards use the new text after their current run.'
}
