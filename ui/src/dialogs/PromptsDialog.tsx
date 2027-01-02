import { useCallback, useEffect, useState, type ReactElement } from 'react'
import { ChevronDown, Loader2, LockKeyhole, RotateCcw } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@/components/ui/collapsible'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Label } from '@/components/ui/label'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Textarea } from '@/components/ui/textarea'

import type { PromptSection, PromptSectionKey } from '../api/types'
import {
  hasUnsavedPromptChanges,
  canResetPrompt,
  promptBadge,
  promptResetLabel,
  promptResetSuccessText,
  promptSaveSuccessText,
  promptViewText,
  shouldConfirmPromptClose,
  type PromptDialogScope,
} from '../state/prompts'
import { useApp } from '../state/store'

export function PromptsDialog(props: {
  open: boolean
  onOpenChange: (open: boolean) => void
  project?: string
}): ReactElement {
  const { open, onOpenChange, project } = props
  const api = useApp((state) => state.api)
  const scope: PromptDialogScope = project ? 'project' : 'global'
  const [sections, setSections] = useState<PromptSection[]>([])
  const [selectedKey, setSelectedKey] = useState<PromptSectionKey | null>(null)
  const [saved, setSaved] = useState<Record<string, string>>({})
  const [drafts, setDrafts] = useState<Record<string, string>>({})
  const [loading, setLoading] = useState(false)
  const [loadError, setLoadError] = useState('')
  const [operatingKey, setOperatingKey] = useState<PromptSectionKey | null>(null)
  const [errors, setErrors] = useState<Record<string, string>>({})
  const [successes, setSuccesses] = useState<Record<string, string>>({})

  const load = useCallback(async () => {
    if (!api) return
    setLoading(true)
    setLoadError('')
    try {
      const catalog = scope === 'project'
        ? await api.projectPrompts(project as string)
        : await api.globalPrompts()
      const nextSaved: Record<string, string> = {}
      const nextDrafts: Record<string, string> = {}
      catalog.sections.forEach((section) => {
        nextSaved[section.key] = section.text
        nextDrafts[section.key] = section.text
      })
      setSections(catalog.sections)
      setSaved(nextSaved)
      setDrafts(nextDrafts)
      setSelectedKey(catalog.sections[0]?.key ?? null)
      setErrors({})
      setSuccesses({})
    } catch (caught) {
      setLoadError(caught instanceof Error ? caught.message : 'Could not load prompts')
    } finally {
      setLoading(false)
    }
  }, [api, project, scope])

  useEffect(() => {
    if (open) queueMicrotask(() => void load())
  }, [load, open])

  const dirtyKeys = sections.filter((section) =>
    hasUnsavedPromptChanges(saved[section.key] ?? '', drafts[section.key] ?? ''),
  ).map((section) => section.key)

  const requestClose = (next: boolean) => {
    if (next) {
      onOpenChange(true)
      return
    }
    if (operatingKey) return
    const dirtyCount = dirtyKeys.length
    if (shouldConfirmPromptClose(dirtyCount > 0)) {
      const label = dirtyCount === 1
        ? 'Close with 1 section of unsaved prompt edits? Unsaved edits will be discarded.'
        : `Close with ${dirtyCount} sections of unsaved prompt edits? Unsaved edits will be discarded.`
      if (!window.confirm(label)) return
    }
    onOpenChange(false)
  }

  const active = sections.find((section) => section.key === selectedKey) ?? null

  const updateDraft = (key: PromptSectionKey, text: string) => {
    setDrafts((current) => ({ ...current, [key]: text }))
    setErrors((current) => ({ ...current, [key]: '' }))
    setSuccesses((current) => ({ ...current, [key]: '' }))
  }

  const replaceSection = (changed: PromptSection) => {
    setSections((current) =>
      current.map((section) => section.key === changed.key ? changed : section),
    )
    setSaved((current) => ({ ...current, [changed.key]: changed.text }))
    setDrafts((current) => ({ ...current, [changed.key]: changed.text }))
  }

  const save = async (section: PromptSection) => {
    if (!api || operatingKey) return
    const draft = drafts[section.key] ?? ''
    setOperatingKey(section.key)
    setErrors((current) => ({ ...current, [section.key]: '' }))
    setSuccesses((current) => ({ ...current, [section.key]: '' }))
    try {
      const changed = scope === 'project'
        ? await api.saveProjectPrompt(project as string, section.key, draft)
        : await api.saveGlobalPrompt(section.key, draft)
      replaceSection(changed)
      setSuccesses((current) => ({
        ...current,
        [section.key]: promptSaveSuccessText(section),
      }))
    } catch (caught) {
      setErrors((current) => ({
        ...current,
        [section.key]: caught instanceof Error ? caught.message : 'The request failed',
      }))
    } finally {
      setOperatingKey(null)
    }
  }

  const reset = async (section: PromptSection) => {
    if (!api || operatingKey) return
    const dirty = hasUnsavedPromptChanges(
      saved[section.key] ?? '',
      drafts[section.key] ?? '',
    )
    if (dirty && !window.confirm(`Reset ${section.title} and discard its unsaved draft?`)) return
    setOperatingKey(section.key)
    setErrors((current) => ({ ...current, [section.key]: '' }))
    setSuccesses((current) => ({ ...current, [section.key]: '' }))
    try {
      const changed = scope === 'project'
        ? await api.resetProjectPrompt(project as string, section.key)
        : await api.resetGlobalPrompt(section.key)
      replaceSection(changed)
      setSuccesses((current) => ({
        ...current,
        [section.key]: promptResetSuccessText(section),
      }))
    } catch (caught) {
      setErrors((current) => ({
        ...current,
        [section.key]: caught instanceof Error ? caught.message : 'The request failed',
      }))
    } finally {
      setOperatingKey(null)
    }
  }

  const title = scope === 'project' ? 'Project prompts' : 'Agent prompts'
  const draft = active ? drafts[active.key] ?? '' : ''
  const activeDirty = active
    ? hasUnsavedPromptChanges(saved[active.key] ?? '', draft)
    : false

  return (
    <Dialog open={open} onOpenChange={requestClose}>
      <DialogContent
        showCloseButton={!operatingKey}
        className="grid w-[calc(100%-2rem)] h-[85vh] max-h-[85vh] grid-rows-[auto_minmax(0,1fr)_auto] gap-0 overflow-hidden p-0 sm:max-w-[1200px]"
      >
        <DialogHeader className="border-b px-4 py-3 pr-12">
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>
            The engine's own prompt is always sent first and cannot be shown.
            {project ? ` Project: ${project}` : ' Applies to every project.'}
          </DialogDescription>
          {loadError && (
            <Alert variant="destructive" className="mt-2">
              <AlertDescription className="flex items-center justify-between gap-3">
                <span>{loadError}</span>
                <Button size="xs" variant="outline" onClick={() => void load()}>
                  Retry
                </Button>
              </AlertDescription>
            </Alert>
          )}
        </DialogHeader>

        <div className="grid min-h-0 grid-cols-[224px_minmax(0,1fr)] xl:grid-cols-[280px_minmax(0,1fr)]">
          <ScrollArea className="min-h-0 border-r">
            <div className="space-y-1 p-2">
              {loading && sections.length === 0 ? (
                <div className="flex items-center gap-2 p-3 text-xs text-muted-foreground">
                  <Loader2 className="animate-spin" />
                  Loading prompts…
                </div>
              ) : sections.map((section) => {
                const badge = promptBadge(section, scope)
                const isDirty = hasUnsavedPromptChanges(
                  saved[section.key] ?? '',
                  drafts[section.key] ?? '',
                )
                const selected = section.key === selectedKey
                return (
                  <button
                    type="button"
                    key={section.key}
                    className={`w-full rounded-lg border px-3 py-2 text-left transition-colors focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none ${
                      selected
                        ? 'border-border bg-muted'
                        : 'border-transparent hover:bg-muted/60'
                    }`}
                    onClick={() => setSelectedKey(section.key)}
                    aria-current={selected ? 'true' : undefined}
                  >
                    <span className="flex items-center justify-between gap-2">
                      <span className="truncate font-medium">{section.title}</span>
                      {isDirty && (
                        <Badge variant="outline" className="shrink-0">
                          Unsaved
                        </Badge>
                      )}
                    </span>
                    <span className="mt-1 flex items-center gap-1 text-[11px] text-muted-foreground">
                      {badge === 'Locked' && <LockKeyhole />}
                      {badge}
                    </span>
                  </button>
                )
              })}
            </div>
          </ScrollArea>

          <div className="flex min-h-0 flex-col">
            {active ? (
              <div className="flex min-h-0 h-full flex-col p-4">
                <div className="shrink-0">
                  <div className="flex items-start justify-between gap-3">
                    <div>
                      <h2 className="font-heading text-base font-medium">{active.title}</h2>
                      <p className="mt-1 text-sm text-muted-foreground">{active.help}</p>
                    </div>
                    <Badge
                      variant={promptBadge(active, scope) === 'Locked' ? 'secondary' : 'outline'}
                    >
                      {promptBadge(active, scope) === 'Locked' && <LockKeyhole />}
                      {promptBadge(active, scope)}
                    </Badge>
                  </div>
                  {activeDirty && (
                    <p className="mt-2 text-xs font-medium text-muted-foreground">
                      Unsaved draft
                    </p>
                  )}
                </div>

                {active.editable ? (
                  <div className="flex min-h-0 flex-1 flex-col pt-3">
                    <Label htmlFor={`prompt-${active.key}`} className="shrink-0">
                      Prompt text
                    </Label>
                    <Textarea
                      id={`prompt-${active.key}`}
                      className="mt-1 min-h-24 flex-1 resize-none font-mono"
                      value={draft}
                      disabled={operatingKey === active.key}
                      onChange={(event) => updateDraft(active.key, event.target.value)}
                      placeholder="No text"
                    />
                    {draft.trim() === '' && (
                      <p className="shrink-0 pt-1 text-xs text-muted-foreground">
                        This section will be switched off.
                      </p>
                    )}
                    {active.placeholders.length > 0 && (
                      <p className="shrink-0 pt-1 text-xs text-muted-foreground">
                        Required placeholders: {active.placeholders.map((value) => `{${value}}`).join(', ')}
                      </p>
                    )}

                    <Collapsible className="mt-2 shrink-0 rounded-lg border">
                      <CollapsibleTrigger asChild>
                        <Button
                          type="button"
                          variant="ghost"
                          size="sm"
                          className="w-full justify-between px-3"
                        >
                          <Label>
                            {scope === 'project'
                              ? 'Lower-level text: All-projects text'
                              : 'Lower-level text: Built-in default'}
                          </Label>
                          <ChevronDown className="size-3.5" />
                        </Button>
                      </CollapsibleTrigger>
                      <CollapsibleContent>
                        <pre className="max-h-24 overflow-y-auto whitespace-pre-wrap break-words border-t px-3 py-2 font-mono text-xs">
                          {promptViewText(active, scope) || 'Blank — this section is off.'}
                        </pre>
                      </CollapsibleContent>
                    </Collapsible>

                    <div className="max-h-20 shrink-0 overflow-y-auto">
                      {errors[active.key] && (
                        <Alert variant="destructive" className="mt-2">
                          <AlertDescription>{errors[active.key]}</AlertDescription>
                        </Alert>
                      )}
                      {successes[active.key] && (
                        <Alert className="mt-2">
                          <AlertDescription>{successes[active.key]}</AlertDescription>
                        </Alert>
                      )}
                    </div>

                    <div className="mt-2 flex shrink-0 flex-wrap justify-end gap-2">
                      <Button
                        size="sm"
                        variant="outline"
                        disabled={
                          !!operatingKey
                          || !canResetPrompt(active, scope, activeDirty)
                        }
                        onClick={() => void reset(active)}
                      >
                        {operatingKey === active.key ? (
                          <Loader2 className="animate-spin" />
                        ) : (
                          <RotateCcw />
                        )}
                        {promptResetLabel(active, scope)}
                      </Button>
                      <Button
                        size="sm"
                        disabled={!!operatingKey || !activeDirty}
                        onClick={() => void save(active)}
                      >
                        {operatingKey === active.key && <Loader2 className="animate-spin" />}
                        Save
                      </Button>
                    </div>
                  </div>
                ) : (
                  <div className="mt-3 min-h-0 flex-1 space-y-3">
                    <Alert>
                      <LockKeyhole />
                      <AlertDescription>
                        This section is locked because it supplies tool-dependent text.
                      </AlertDescription>
                    </Alert>
                    <div className="space-y-1">
                      <Label>Representative text</Label>
                      <ScrollArea className="h-[calc(100%-4rem)] min-h-32 rounded-lg border">
                        <pre className="whitespace-pre-wrap break-words p-3 font-mono text-xs">
                          {active.text || 'Blank — this section is off.'}
                        </pre>
                      </ScrollArea>
                    </div>
                  </div>
                )}
              </div>
            ) : (
              <div className="grid h-full place-items-center p-6 text-sm text-muted-foreground">
                {loading ? 'Loading prompt sections…' : 'No prompt sections are available.'}
              </div>
            )}
          </div>
        </div>

        <div className="flex min-h-12 shrink-0 items-center justify-between gap-3 border-t bg-muted/50 px-4 py-2">
          <span className="text-xs text-muted-foreground">
            {dirtyKeys.length === 0
              ? 'No unsaved edits'
              : `${dirtyKeys.length} unsaved ${dirtyKeys.length === 1 ? 'section' : 'sections'}`}
          </span>
          <Button
            size="sm"
            variant="outline"
            disabled={!!operatingKey}
            onClick={() => requestClose(false)}
          >
            Close
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}
