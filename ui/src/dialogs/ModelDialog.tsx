import { useEffect, useMemo, useState } from 'react'
import { Check, ChevronDown, Loader2, Star } from 'lucide-react'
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
      <button
        type="button"
        className="mt-0.5 text-muted-foreground"
        aria-label={favorite ? 'Remove favourite' : 'Add favourite'}
        onClick={(event) => {
          event.stopPropagation()
          onFavorite(entry.key)
        }}
      >
        <Star className={favorite ? 'size-4 fill-current text-amber-400' : 'size-4'} />
      </button>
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
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(false)
  const [loaded, setLoaded] = useState(false)
  const [busy, setBusy] = useState(false)
  const [, refreshPrefs] = useState(0)

  useEffect(() => {
    if (!open || !api || !projectId) return
    let active = true
    setLoading(true)
    setLoaded(false)
    setModels([])
    setError('')
    setSelected('')
    setEffort(card.thinking ?? null)
    setQuery('')
    setFreeOnly(false)
    void api
      .models(projectId, card.id)
      .then((next) => {
        if (!active) return
        setModels(next)
        setLoaded(true)
        const current = findModel(next, card.model)
        const entry = current
          ? describeModel(current.provider, current.id)
          : null
        setSelected(entry?.key ?? '')
        setOpenGroups(entry ? { [entry.group]: true } : {})
      })
      .catch((caught: unknown) => {
        if (!active) return
        setError(
          caught instanceof Error ? caught.message : 'Could not load models',
        )
      })
      .finally(() => {
        if (active) setLoading(false)
      })
    return () => {
      active = false
    }
  }, [api, card.id, card.model, card.thinking, open, projectId])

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

  const save = async () => {
    if (!api || !projectId) return
    const model = modelChanged
      ? models.find((item) => `${item.provider}/${item.id}` === selected)
      : undefined
    if (!model && !effortChanged) return
    setBusy(true)
    setError('')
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
      setError(caught instanceof Error ? caught.message : 'The request failed')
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
            <AlertDescription>
              This card's model is no longer in the list: {card.model}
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
        <ScrollArea className="h-[28rem] rounded-lg border p-2">
          {loading ? (
            <p className="py-8 text-center text-sm text-muted-foreground">
              Loading models…
            </p>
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
                <p className="py-8 text-center text-sm text-muted-foreground">
                  No models found
                </p>
              )}
            </div>
          )}
        </ScrollArea>
        {error && (
          <Alert variant="destructive">
            <AlertDescription>
              {error}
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
