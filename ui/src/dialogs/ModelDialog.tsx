import { useCallback, useEffect, useMemo, useState } from 'react'
import { Check, ChevronDown, Copy, Loader2, Star } from 'lucide-react'
import { toast } from 'sonner'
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
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import type { Card, ModelInfo } from '../api/types'
import {
  describeModel,
  filterModels,
  findModel,
  groupModels,
  type ModelEntry,
} from '../state/models'
import { useApp } from '../state/store'
import { THINKING_LEVELS } from '../state/thinking'

type Props = {
  card: Card
  open: boolean
  onOpenChange: (open: boolean) => void
}

type RowProps = {
  entry: ModelEntry
  selected: string
  current: string
  favorite: boolean
  failure: string | null
  onSelect: (key: string) => void
  onFavorite: (key: string) => void
}

function ModelRow({
  entry,
  selected,
  current,
  favorite,
  failure,
  onSelect,
  onFavorite,
}: RowProps) {
  const isCurrent = current === entry.key
  return (
    <div
      className={`flex cursor-pointer items-start gap-2 rounded-md px-2 py-2 hover:bg-muted${isCurrent ? ' bg-muted/60' : ''}`}
      onClick={() => onSelect(entry.key)}
    >
      <Tooltip>
        <TooltipTrigger asChild>
          <button
            type="button"
            className="mt-0.5 text-muted-foreground"
            aria-label={favorite ? 'Remove favourite' : 'Add favourite'}
            onClick={(event) => {
              event.stopPropagation()
              onFavorite(entry.key)
            }}
          >
            <Star className={favorite ? 'size-4 fill-current text-chart-3' : 'size-4'} />
          </button>
        </TooltipTrigger>
        <TooltipContent>
          {favorite ? 'Remove favourite' : 'Add favourite'}
        </TooltipContent>
      </Tooltip>
      <Tooltip>
        <TooltipTrigger asChild>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <span className="truncate font-medium">
                {entry.name}
              </span>
              <Badge variant="outline">
                {entry.upstream}
              </Badge>
              {entry.free && (
                <Badge variant="secondary">
                  free
                </Badge>
              )}
              {isCurrent && (
                <Badge variant="default" className="ml-auto">
                  Current
                </Badge>
              )}
              {selected === entry.key && (
                <Check className={isCurrent ? 'size-4' : 'ml-auto size-4'} />
              )}
            </div>
            {failure && (
              <p className="mt-1 text-xs text-destructive">
                {failure}
              </p>
            )}
          </div>
        </TooltipTrigger>
        <TooltipContent>
          {entry.key}
        </TooltipContent>
      </Tooltip>
    </div>
  )
}

export function ModelDialog({ card, open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const modelPrefs = useApp((state) => state.modelPrefs)
  const [models, setModels] = useState<ModelInfo[]>([])
  const [selected, setSelected] = useState('')
  const [effort, setEffort] = useState<string | null>(card.thinking ?? null)
  const [query, setQuery] = useState('')
  const [freeOnly, setFreeOnly] = useState(false)
  const [openGroups, setOpenGroups] = useState<Record<string, boolean>>({})
  const [loadError, setLoadError] = useState('')
  const [saveError, setSaveError] = useState('')
  const [loading, setLoading] = useState(false)
  const [loaded, setLoaded] = useState(false)
  const [busy, setBusy] = useState(false)
  const [, refreshPrefs] = useState(0)

  const loadModels = useCallback(async () => {
    if (!api || !projectId) return
    setLoading(true)
    setLoaded(false)
    setModels([])
    setLoadError('')
    setSaveError('')
    setSelected('')
    setEffort(card.thinking ?? null)
    setQuery('')
    setFreeOnly(false)
    try {
      const next = await api.models(projectId, card.id)
      setModels(next)
      setLoaded(true)
      const current = findModel(next, card.model)
      const entry = current
        ? describeModel(current.provider, current.id)
        : null
      setSelected(entry?.key ?? '')
      setOpenGroups(entry ? { [entry.group]: true } : {})
    } catch (caught) {
      setLoadError(
        caught instanceof Error ? caught.message : 'Could not load available models',
      )
    } finally {
      setLoading(false)
    }
  }, [api, card.id, card.model, card.thinking, projectId])

  useEffect(() => {
    if (open) queueMicrotask(() => void loadModels())
  }, [loadModels, open])

  const filtered = useMemo(
    () => filterModels(models, query, freeOnly),
    [freeOnly, models, query],
  )
  const groups = useMemo(() => groupModels(filtered), [filtered])
  const entries = useMemo(
    () => filtered.map((model) => describeModel(model.provider, model.id)),
    [filtered],
  )
  const byKey = useMemo(
    () => new Map(entries.map((entry) => [entry.key, entry])),
    [entries],
  )
  const favorites = modelPrefs.favorites()
    .map((key) => byKey.get(key))
    .filter((entry): entry is ModelEntry => !!entry)
  const recent = modelPrefs.recent()
    .map((key) => byKey.get(key))
    .filter((entry): entry is ModelEntry => !!entry)
  const failures = modelPrefs.failures()
  const favoriteKeys = new Set(modelPrefs.favorites())
  const currentModel = findModel(models, card.model)
  const currentEntry = currentModel
    ? describeModel(currentModel.provider, currentModel.id)
    : null
  const currentKey = currentEntry?.key ?? ''
  const missing = loaded && card.model !== null && currentModel === null
  const modelChanged = Boolean(
    selected && selected !== currentKey && byKey.has(selected),
  )
  const effortChanged = (effort ?? null) !== (card.thinking ?? null)

  const select = (key: string) => setSelected(key)
  const toggleFavorite = (key: string) => {
    modelPrefs.toggleFavorite(key)
    refreshPrefs((value) => value + 1)
  }
  const copySavedModel = async () => {
    if (!card.model) return
    try {
      if (!navigator.clipboard?.writeText) throw new Error('Clipboard is not available')
      await navigator.clipboard.writeText(card.model)
      toast.success('Saved model ID copied')
    } catch {
      toast.error('Could not copy the saved model ID')
    }
  }

  const save = async () => {
    if (!api || !projectId) return
    const model = modelChanged
      ? models.find((item) => `${item.provider}/${item.id}` === selected)
      : undefined
    if (!model && !effortChanged) return
    setBusy(true)
    setSaveError('')
    try {
      if (model) {
        await api.setModel(projectId, card.id, model.provider, model.id)
      }
      if (effortChanged) {
        await api.setThinking(projectId, card.id, effort ?? null)
      }
      await useApp.getState().refreshDetail()
      if (model) modelPrefs.noteUsed(selected)
      onOpenChange(false)
    } catch (caught) {
      setSaveError(caught instanceof Error ? caught.message : 'The request failed')
    } finally {
      setBusy(false)
    }
  }

  const rows = (rowEntries: ModelEntry[]) =>
    rowEntries.map((entry) => (
      <ModelRow
        key={entry.key}
        entry={entry}
        selected={selected}
        current={currentKey}
        favorite={favoriteKeys.has(entry.key)}
        failure={failures[entry.key]?.text ?? null}
        onSelect={select}
        onFavorite={toggleFavorite}
      />
    ))

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>
            Choose a model
          </DialogTitle>
          <DialogDescription>
            Listing models starts this card's agent. Switching during a chat can
            increase cost.
          </DialogDescription>
        </DialogHeader>
        {missing && loaded && !loading && (
          <Alert>
            <AlertDescription className="space-y-2">
              <p className="font-medium">Saved model unavailable</p>
              <p>The saved model is not in the current list.</p>
              <div className="flex items-center gap-2">
                <code className="min-w-0 flex-1 truncate rounded border bg-muted px-2 py-1 text-xs">
                  {card.model}
                </code>
                <Tooltip>
                  <TooltipTrigger asChild>
                    <Button size="icon-xs" variant="outline" aria-label="Copy saved model ID" onClick={() => void copySavedModel()}>
                      <Copy />
                    </Button>
                  </TooltipTrigger>
                  <TooltipContent>Copy saved model ID</TooltipContent>
                </Tooltip>
              </div>
            </AlertDescription>
          </Alert>
        )}
        <div className="flex items-center gap-3">
          <Label htmlFor="model-reasoning-effort">
            Reasoning effort
          </Label>
          <Select
            value={effort ?? 'default'}
            onValueChange={(value) =>
              setEffort(value === 'default' ? null : value)
            }
          >
            <SelectTrigger id="model-reasoning-effort" className="w-48">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {THINKING_LEVELS.map((item) => (
                <SelectItem
                  key={item.value ?? 'default'}
                  value={item.value ?? 'default'}
                >
                  {item.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        <div className="flex items-center gap-3">
          <Input
            value={query}
            placeholder="Search models…"
            aria-label="Search models"
            onChange={(event) => setQuery(event.target.value)}
          />
          <div className="flex shrink-0 items-center gap-2">
            <Label htmlFor="free-models">
              Free only
            </Label>
            <Switch
              id="free-models"
              checked={freeOnly}
              onCheckedChange={setFreeOnly}
            />
          </div>
        </div>
        <p className="text-xs text-muted-foreground">
          {filtered.length} of {models.length} models
        </p>
        <ScrollArea className="max-h-[28rem] rounded-lg border p-2">
          {loading ? (
            <p className="py-8 text-center text-sm text-muted-foreground">
              Loading available models…
            </p>
          ) : loadError ? (
            <div className="space-y-2 py-6 text-center">
              <p className="text-sm text-destructive">
                Could not load available models
              </p>
              <p className="text-xs text-muted-foreground">
                {loadError}
              </p>
              <Button size="sm" variant="outline" onClick={() => void loadModels()}>
                Retry
              </Button>
            </div>
          ) : (
            <div className="space-y-3">
              {favorites.length > 0 && (
                <section>
                  <h3 className="px-2 py-1 text-xs font-medium text-muted-foreground">
                    Favourites ({favorites.length})
                  </h3>
                  {rows(favorites)}
                </section>
              )}
              {recent.length > 0 && (
                <section>
                  <h3 className="px-2 py-1 text-xs font-medium text-muted-foreground">
                    Recent ({recent.length})
                  </h3>
                  {rows(recent)}
                </section>
              )}
              {groups.map((group) => {
                const isOpen = !!query || !!openGroups[group.label]
                return (
                  <Collapsible
                    key={group.label}
                    open={isOpen}
                    onOpenChange={(next) => {
                      setOpenGroups((current) => ({
                        ...current,
                        [group.label]: next,
                      }))
                    }}
                  >
                    <CollapsibleTrigger asChild>
                      <Button
                        variant="ghost"
                        className="w-full justify-between px-2"
                      >
                        <span>
                          {group.label}
                          <span className="ml-2 text-xs text-muted-foreground">
                            {group.entries.length}
                          </span>
                        </span>
                        <ChevronDown className={isOpen ? 'rotate-180' : ''} />
                      </Button>
                    </CollapsibleTrigger>
                    <CollapsibleContent>
                      {isOpen ? rows(group.entries) : null}
                    </CollapsibleContent>
                  </Collapsible>
                )
              })}
              {filtered.length === 0 && (
                <div className="space-y-2 py-6 text-center text-sm text-muted-foreground">
                  <p>
                    {models.length === 0
                      ? 'No models are available. Open Settings, then Provider sign-in, to add a provider or gateway.'
                      : 'No models match these filters.'}
                  </p>
                  <Button size="sm" variant="outline" onClick={() => void loadModels()}>
                    Retry
                  </Button>
                </div>
              )}
            </div>
          )}
        </ScrollArea>
        {saveError && (
          <Alert variant="destructive">
            <AlertDescription>
              {saveError}
            </AlertDescription>
          </Alert>
        )}
        <DialogFooter>
          <Button
            variant="outline"
            disabled={busy}
            onClick={() => onOpenChange(false)}
          >
            Cancel
          </Button>
          <Button
            disabled={busy || loading || (!modelChanged && !effortChanged)}
            onClick={() => void save()}
          >
            {busy && <Loader2 className="animate-spin" />}
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
