import { useCallback, useEffect, useState } from 'react'
import {
  ChevronLeft,
  ChevronRight,
  ExternalLink,
  FileAudio,
  FileCode,
  FileImage,
  FileText,
  FileVideo,
  FolderOpen,
  Maximize2,
  RefreshCw,
  Trash2,
} from 'lucide-react'
import { toast } from 'sonner'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card as UiCard,
  CardContent,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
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
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'

import type { MediaItem } from '../api/types'
import { FolderPickerDialog } from '../dialogs/FolderPickerDialog'
import { useApp } from '../state/store'

function kindIcon(kind: MediaItem['kind']) {
  if (kind === 'image') return FileImage
  if (kind === 'audio') return FileAudio
  if (kind === 'video') return FileVideo
  if (kind === 'html') return FileCode
  return FileText
}

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} KB`
  return `${bytes} B`
}

function pathLabel(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean)
  return parts.at(-1) ?? 'Media'
}

/**
 * Canvas Media Viewer/Player card with a compact view (selected folder path +
 * scrollable file list) and a spacious modal viewer/player (images, audio,
 * video and PDFs with Previous/Next navigation).
 */
export function MediaViewerCard() {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id ?? null)
  const [dirInput, setDirInput] = useState('')
  const [activeDir, setActiveDir] = useState('')
  const [items, setItems] = useState<MediaItem[]>([])
  const [selectedIndex, setSelectedIndex] = useState(0)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [open, setOpen] = useState(false)
  const [textPreview, setTextPreview] = useState<string | null>(null)
  const [previewError, setPreviewError] = useState<string | null>(null)
  const [previewAttempt, setPreviewAttempt] = useState(0)
  const [deleting, setDeleting] = useState(false)
  const [deleteConfirm, setDeleteConfirm] = useState(false)
  const [pickerOpen, setPickerOpen] = useState(false)

  const load = useCallback(
    async (requestedDir?: string) => {
      if (!api || !projectId) return
      setLoading(true)
      setError(null)
      try {
        const res = await api.listMedia(projectId, requestedDir)
        setActiveDir(res.dir)
        setDirInput(res.dir)
        setItems(res.items)
        setSelectedIndex(0)
        if (requestedDir !== undefined) {
          await api.setMediaDir(projectId, res.dir)
        }
      } catch (caught) {
        setError(caught instanceof Error ? caught.message : 'Could not read folder')
      } finally {
        setLoading(false)
      }
    },
    [api, projectId],
  )

  const projectMediaDir = useApp((state) => state.detail?.project.media_dir ?? null)

  useEffect(() => {
    if (!projectId) return
    queueMicrotask(() => void load())
  }, [load, projectId, projectMediaDir])

  const selected = items[selectedIndex] ?? null
  const mediaUrl =
    selected && api && projectId
      ? api.mediaFileUrl(projectId, selected.path)
      : null
  const folderLabel = activeDir ? pathLabel(activeDir) : 'Media'
  const viewerLabel = selected?.name || folderLabel

  useEffect(() => {
    if (!open || !selected || selected.kind !== 'text' || !mediaUrl) {
      queueMicrotask(() => setTextPreview(null))
      return
    }
    let cancelled = false
    queueMicrotask(() => setTextPreview('Loading…'))
    fetch(mediaUrl)
      .then((res) => (res.ok ? res.text() : Promise.reject(new Error(`HTTP ${res.status}`))))
      .then((text) => {
        if (!cancelled) setTextPreview(text)
      })
      .catch((caught) => {
        if (!cancelled) {
          setTextPreview(null)
          setPreviewError(
            caught instanceof Error ? `Could not preview file: ${caught.message}` : 'Could not preview file',
          )
        }
      })
    return () => {
      cancelled = true
    }
  }, [open, selected, mediaUrl, previewAttempt])

  useEffect(() => {
    queueMicrotask(() => setPreviewError(null))
  }, [selected?.path, previewAttempt])

  if (!projectId || !api) return null

  const removeSelected = async () => {
    if (!api || !projectId || !selected) return
    setDeleting(true)
    try {
      await api.deleteMediaFile(projectId, selected.path)
      toast.success(`Removed ${selected.name}`)
      setDeleteConfirm(false)
      await load()
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not remove file')
    } finally {
      setDeleting(false)
    }
  }

  const openItem = (index: number) => {
    setSelectedIndex(index)
    setOpen(true)
  }

  return (
    <>
      <UiCard className="flex min-h-[212px] w-72 flex-col">
        <CardHeader className="pb-2">
          <CardTitle className="flex items-center justify-between gap-2 text-sm">
            <span className="flex min-w-0 items-center gap-1.5">
              <FolderOpen className="size-4 shrink-0 text-primary" />
              <span className="truncate">{folderLabel}</span>
            </span>
            <div className="flex shrink-0 items-center gap-1">
              <Badge variant="outline" className="text-[10px]">
                {items.length}
              </Badge>
              <Tooltip>
                <TooltipTrigger asChild>
                  <Button
                    size="icon-xs"
                    variant="ghost"
                    aria-label={`Open ${folderLabel}`}
                    onClick={() => setOpen(true)}
                  >
                    <Maximize2 className="size-3.5" />
                  </Button>
                </TooltipTrigger>
                <TooltipContent>Open media viewer</TooltipContent>
              </Tooltip>
            </div>
          </CardTitle>
        </CardHeader>
        <CardContent className="flex flex-1 flex-col gap-2">
          <form
            className="flex gap-1"
            onSubmit={(event) => {
              event.preventDefault()
              void load(dirInput)
            }}
          >
            <Label htmlFor="media-folder-path" className="sr-only">
              Folder path
            </Label>
            <Input
              id="media-folder-path"
              aria-label="Folder path"
              value={dirInput}
              onChange={(event) => setDirInput(event.target.value)}
              placeholder="Folder path…"
              className="h-7 font-mono text-[11px]"
            />
            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  size="icon-xs"
                  variant="outline"
                  type="button"
                  disabled={loading}
                  aria-label="Browse folder"
                  onClick={() => setPickerOpen(true)}
                >
                  <FolderOpen className="size-3" />
                </Button>
              </TooltipTrigger>
              <TooltipContent>Browse folder</TooltipContent>
            </Tooltip>
            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  size="icon-xs"
                  variant="outline"
                  type="submit"
                  disabled={loading}
                  aria-label="Load folder"
                >
                  <RefreshCw className={`size-3 ${loading ? 'animate-spin' : ''}`} />
                </Button>
              </TooltipTrigger>
              <TooltipContent>Load folder</TooltipContent>
            </Tooltip>
          </form>

          {error && (
            <Alert variant="destructive">
              <AlertDescription className="space-y-2">
                <p>{error}</p>
                <Button size="xs" variant="outline" onClick={() => void load(dirInput)}>
                  Retry
                </Button>
              </AlertDescription>
            </Alert>
          )}

          <ScrollArea className="max-h-28 min-h-0 flex-1 rounded border bg-muted/20 p-1">
            {items.length === 0 ? (
              <p className="p-2 text-center text-xs text-muted-foreground">
                No supported files in this folder.
              </p>
            ) : (
              <div className="space-y-0.5">
                {items.map((item, idx) => {
                  const Icon = kindIcon(item.kind)
                  return (
                    <button
                      key={item.path}
                      type="button"
                      onClick={() => openItem(idx)}
                      className={`flex w-full items-center gap-1.5 rounded px-1.5 py-1 text-left text-xs hover:bg-muted ${
                        idx === selectedIndex ? 'bg-muted/80 font-medium' : ''
                      }`}
                    >
                      <Icon className="size-3.5 shrink-0 text-muted-foreground" />
                      <span className="truncate">{item.name}</span>
                    </button>
                  )
                })}
              </div>
            )}
          </ScrollArea>
        </CardContent>
      </UiCard>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent
          onOpenAutoFocus={(event) => event.preventDefault()}
          className="flex h-[88vh] w-[calc(100vw-2rem)] max-w-[1200px] flex-col gap-3 overflow-hidden sm:max-w-[1200px]"
        >
          <DialogHeader className="shrink-0 border-b pb-3 pr-8">
            <DialogTitle className="flex items-center gap-2">
              <FolderOpen className="size-4 text-primary" />
              <span className="truncate">{viewerLabel}</span>
              {selected && (
                <Badge variant="outline" className="ml-1 text-[10px]">
                  {selected.kind}
                </Badge>
              )}
            </DialogTitle>
            <DialogDescription className="truncate text-xs">
              {selected
                ? `Previewing ${selected.name} from ${folderLabel}`
                : `Media in ${folderLabel}`}
            </DialogDescription>
            <form
              className="mt-1 flex gap-2"
              onSubmit={(event) => {
                event.preventDefault()
                void load(dirInput)
              }}
            >
              <Label htmlFor="media-dialog-folder-path" className="sr-only">
                Folder path
              </Label>
              <Input
                id="media-dialog-folder-path"
                aria-label="Folder path"
                value={dirInput}
                onChange={(event) => setDirInput(event.target.value)}
                placeholder="Folder path…"
                className="h-8 font-mono text-xs"
              />
              <Button size="sm" variant="outline" type="submit" disabled={loading}>
                <RefreshCw className={`size-3.5 ${loading ? 'animate-spin' : ''}`} />
                Load folder
              </Button>
            </form>
            {error && (
              <Alert variant="destructive">
                <AlertDescription className="space-y-2">
                  <p>{error}</p>
                  <Button size="xs" variant="outline" onClick={() => void load(dirInput)}>
                    Retry
                  </Button>
                </AlertDescription>
              </Alert>
            )}
          </DialogHeader>

          <div className="grid min-h-0 flex-1 gap-3 overflow-hidden md:grid-cols-[260px_minmax(0,1fr)]">
            <ScrollArea className="min-h-0 rounded-lg border bg-muted/20 p-2">
              {items.length === 0 ? (
                <p className="py-6 text-center text-xs text-muted-foreground">
                  No supported files in this folder.
                </p>
              ) : (
                <div className="space-y-1">
                  {items.map((item, idx) => {
                    const Icon = kindIcon(item.kind)
                    return (
                      <button
                        key={item.path}
                        type="button"
                        onClick={() => setSelectedIndex(idx)}
                        className={`flex w-full items-start gap-2 rounded-md p-2 text-left text-xs hover:bg-muted ${
                          idx === selectedIndex ? 'bg-muted font-medium' : ''
                        }`}
                      >
                        <Icon className="mt-0.5 size-3.5 shrink-0 text-primary" />
                        <span className="min-w-0 flex-1">
                          <span className="block truncate">{item.name}</span>
                          <span className="block text-[10px] text-muted-foreground">
                            {item.kind} · {formatBytes(item.size_bytes)}
                          </span>
                        </span>
                      </button>
                    )
                  })}
                </div>
              )}
            </ScrollArea>

            <div className="flex min-h-0 flex-col gap-2 overflow-hidden rounded-lg border bg-muted/40 p-3">
              {!selected || !mediaUrl ? (
                <div className="grid flex-1 place-items-center text-xs text-muted-foreground">
                  Select a file from the left to preview or play it.
                </div>
              ) : (
                <>
                  <div className="flex items-center justify-between gap-2">
                    <span className="truncate font-mono text-xs">{selected.name}</span>
                    <div className="flex shrink-0 items-center gap-1">
                      <Button
                        size="xs"
                        variant="outline"
                        asChild
                      >
                        <a href={mediaUrl} target="_blank" rel="noopener noreferrer">
                          <ExternalLink className="size-3.5" />
                          Open
                        </a>
                      </Button>
                      <Tooltip>
                        <TooltipTrigger asChild>
                          <Button
                            size="xs"
                            variant="destructive"
                            disabled={deleting}
                            aria-label={`Delete ${selected.name}`}
                            onClick={() => setDeleteConfirm(true)}
                          >
                            <Trash2 className="size-3.5" />
                          </Button>
                        </TooltipTrigger>
                        <TooltipContent>Delete {selected.name}</TooltipContent>
                      </Tooltip>
                      <Button
                        size="xs"
                        variant="outline"
                        disabled={selectedIndex <= 0}
                        onClick={() => setSelectedIndex((i) => Math.max(0, i - 1))}
                      >
                        <ChevronLeft className="size-3.5" />
                        Previous
                      </Button>
                      <span className="px-1 text-xs text-muted-foreground">
                        {selectedIndex + 1}/{items.length}
                      </span>
                      <Button
                        size="xs"
                        variant="outline"
                        disabled={selectedIndex >= items.length - 1}
                        onClick={() => setSelectedIndex((i) => Math.min(items.length - 1, i + 1))}
                      >
                        Next
                        <ChevronRight className="size-3.5" />
                      </Button>
                    </div>
                  </div>
                  {previewError && (
                    <Alert variant="destructive">
                      <AlertDescription className="space-y-2">
                        <p>{previewError}</p>
                        <Button
                          size="xs"
                          variant="outline"
                          onClick={() => setPreviewAttempt((current) => current + 1)}
                        >
                          Retry preview
                        </Button>
                      </AlertDescription>
                    </Alert>
                  )}
                  <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto">
                    {selected.kind === 'image' && (
                      <img
                        key={`${selected.path}-${previewAttempt}`}
                        src={mediaUrl}
                        alt={selected.name}
                        onError={() => setPreviewError('Could not preview this image.')}
                        className="max-h-full max-w-full rounded object-contain"
                      />
                    )}
                    {selected.kind === 'audio' && (
                      <audio
                        key={`${selected.path}-${previewAttempt}`}
                        controls
                        autoPlay
                        src={mediaUrl}
                        className="w-full max-w-lg"
                        onError={() => setPreviewError('Could not play this audio file.')}
                      />
                    )}
                    {selected.kind === 'video' && (
                      <video
                        key={`${selected.path}-${previewAttempt}`}
                        controls
                        autoPlay
                        src={mediaUrl}
                        className="max-h-full max-w-full rounded bg-background"
                        onError={() => setPreviewError('Could not play this video.')}
                      />
                    )}
                    {selected.kind === 'pdf' && (
                      <iframe
                        key={`${selected.path}-${previewAttempt}`}
                        src={mediaUrl}
                        title={selected.name}
                        className="h-full w-full rounded border bg-background"
                        onError={() => setPreviewError('Could not preview this PDF.')}
                      />
                    )}
                    {selected.kind === 'html' && (
                      <iframe
                        key={`${selected.path}-${previewAttempt}`}
                        src={mediaUrl}
                        sandbox="allow-scripts"
                        title={selected.name}
                        className="h-full w-full rounded border bg-background"
                        onError={() => setPreviewError('Could not preview this HTML file.')}
                      />
                    )}
                    {selected.kind === 'text' && (
                      <pre className="h-full w-full overflow-auto whitespace-pre-wrap break-words rounded border bg-background p-3 font-mono text-xs text-foreground">
                        {textPreview ?? (previewError ? '' : 'Loading…')}
                      </pre>
                    )}
                  </div>
                </>
              )}
            </div>
          </div>
        </DialogContent>
      </Dialog>
      <Dialog
        open={deleteConfirm}
        onOpenChange={(next) => {
          if (!deleting) setDeleteConfirm(next)
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Delete "{selected?.name ?? 'file'}"?</DialogTitle>
            <DialogDescription>
              Only this file is removed. Other files in the folder stay.
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button
              variant="outline"
              disabled={deleting}
              onClick={() => setDeleteConfirm(false)}
            >
              Cancel
            </Button>
            <Button
              variant="destructive"
              disabled={deleting || !selected}
              onClick={() => void removeSelected()}
            >
              Delete file
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <FolderPickerDialog
        open={pickerOpen}
        onOpenChange={setPickerOpen}
        initialPath={activeDir || dirInput}
        title="Select media folder"
        onSelect={(selectedDir) => {
          setDirInput(selectedDir)
          void load(selectedDir)
        }}
      />
    </>
  )
}
