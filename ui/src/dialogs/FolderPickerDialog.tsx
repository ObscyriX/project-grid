import { useCallback, useEffect, useState } from 'react'
import { ChevronRight, CornerLeftUp, Folder, FolderOpen, Loader2 } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'

import { useApp } from '../state/store'

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
  initialPath?: string
  title?: string
  onSelect: (path: string) => void
}

function joinPath(base: string, child: string): string {
  const sep = base.includes('\\') ? '\\' : '/'
  const trimmed = base.length > 1 ? base.replace(/[\\/]+$/, '') : base
  if (trimmed === '/' || trimmed === '\\') return `${trimmed}${child}`
  return `${trimmed}${sep}${child}`
}

/**
 * VS Code-style folder browser backed by `GET /api/fs`.
 * Works on both Linux and Windows hosts.
 */
export function FolderPickerDialog({
  open,
  onOpenChange,
  initialPath,
  title = 'Select folder',
  onSelect,
}: Props) {
  const api = useApp((state) => state.api)
  const [pathInput, setPathInput] = useState('')
  const [currentPath, setCurrentPath] = useState('')
  const [parentPath, setParentPath] = useState<string | null>(null)
  const [dirs, setDirs] = useState<string[]>([])
  const [filter, setFilter] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const load = useCallback(
    async (target?: string) => {
      if (!api) return
      setLoading(true)
      setError(null)
      try {
        const clean = target?.trim() ? target.trim() : undefined
        const listing = await api.listFolders(clean)
        setCurrentPath(listing.path)
        setPathInput(listing.path)
        setParentPath(listing.parent)
        setDirs(listing.dirs)
        setFilter('')
      } catch (caught) {
        setError(caught instanceof Error ? caught.message : 'Could not open folder')
      } finally {
        setLoading(false)
      }
    },
    [api],
  )

  useEffect(() => {
    if (!open) return
    queueMicrotask(() => void load(initialPath || undefined))
  }, [open, initialPath, load])

  const filtered = filter.trim()
    ? dirs.filter((d) => d.toLowerCase().includes(filter.trim().toLowerCase()))
    : dirs

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2 text-sm">
            <FolderOpen className="size-4 text-primary" />
            {title}
          </DialogTitle>
          <DialogDescription className="text-xs">
            Click a folder to open it, or select the current folder.
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-2">
          <form
            className="flex items-center gap-1.5"
            onSubmit={(event) => {
              event.preventDefault()
              void load(pathInput)
            }}
          >
            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  type="button"
                  size="icon-sm"
                  variant="outline"
                  disabled={!parentPath || loading}
                  aria-label="Open parent folder"
                  onClick={() => parentPath && void load(parentPath)}
                >
                  <CornerLeftUp className="size-3.5" />
                </Button>
              </TooltipTrigger>
              <TooltipContent>Parent folder</TooltipContent>
            </Tooltip>
            <Input
              value={pathInput}
              onChange={(event) => setPathInput(event.target.value)}
              placeholder="Enter path…"
              className="h-8 font-mono text-xs"
            />
            <Button type="submit" size="sm" variant="outline" disabled={loading}>
              Go
            </Button>
          </form>

          <Input
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            placeholder="Filter folders…"
            className="h-7 text-xs"
          />

          {error && (
            <Alert variant="destructive">
              <AlertDescription className="space-y-2">
                <p>{error}</p>
                <Button size="xs" variant="outline" onClick={() => void load(pathInput)}>
                  Retry
                </Button>
              </AlertDescription>
            </Alert>
          )}

          <ScrollArea className="h-64 rounded-md border bg-background p-1">
            {loading ? (
              <div className="flex h-full items-center justify-center gap-2 py-8 text-xs text-muted-foreground">
                <Loader2 className="size-3.5 animate-spin" />
                Loading…
              </div>
            ) : filtered.length === 0 ? (
              <p className="py-8 text-center text-xs text-muted-foreground">
                {dirs.length === 0 ? 'No subfolders here.' : 'No matching folders.'}
              </p>
            ) : (
              <div className="space-y-0.5">
                {filtered.map((dir) => (
                  <button
                    key={dir}
                    type="button"
                    onClick={() => void load(joinPath(currentPath, dir))}
                    className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-xs text-foreground hover:bg-accent"
                  >
                    <Folder className="size-3.5 shrink-0 text-primary" />
                    <span className="min-w-0 flex-1 truncate">{dir}</span>
                    <ChevronRight className="size-3 shrink-0 text-muted-foreground" />
                  </button>
                ))}
              </div>
            )}
          </ScrollArea>
        </div>

        <DialogFooter className="gap-2 sm:justify-between">
          <span className="min-w-0 flex-1 truncate self-center font-mono text-[11px] text-muted-foreground">
            {currentPath}
          </span>
          <div className="flex shrink-0 gap-2">
            <Button variant="outline" size="sm" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button
              size="sm"
              disabled={!currentPath || loading}
              onClick={() => {
                onSelect(currentPath)
                onOpenChange(false)
              }}
            >
              Select folder
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
