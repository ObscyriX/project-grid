import { useEffect, useState } from 'react'
import {
  AlertCircle,
  ArrowDown,
  ArrowUp,
  GitBranch,
  Loader2,
  RefreshCw,
} from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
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
import { Label } from '@/components/ui/label'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import type { GitAction } from '../api/client'
import type { GitStatus } from '../api/types'
import { useApp } from '../state/store'

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

type GitButtonProps = {
  busy: string
  label: string
  reason: string
  onClick: () => void
}

function GitButton({ busy, label, reason, onClick }: GitButtonProps) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span>
          <Button
            variant="outline"
            size="sm"
            disabled={!!reason || !!busy}
            onClick={onClick}
          >
            {busy === label.toLowerCase() && (
              <Loader2 className="animate-spin" />
            )}
            {label}
          </Button>
        </span>
      </TooltipTrigger>
      {reason && (
        <TooltipContent>
          {reason}
        </TooltipContent>
      )}
    </Tooltip>
  )
}

export function GitPanel({ open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const running = useApp((state) =>
    Object.values(state.detail?.status ?? {}).some(
      (status) => status.state === 'running',
    ),
  )
  const [status, setStatus] = useState<GitStatus | null>(null)
  const [message, setMessage] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState('')

  useEffect(() => {
    if (!open || !api || !projectId) return
    setError('')
    void api
      .git(projectId)
      .then(setStatus)
      .catch((caught: unknown) => {
        setError(
          caught instanceof Error ? caught.message : 'Could not load git status',
        )
      })
  }, [api, open, projectId])

  const action = async (kind: GitAction) => {
    if (!api || !projectId) return
    setBusy(kind)
    setError('')
    try {
      setStatus(await api.gitAction(projectId, kind))
      await useApp.getState().refreshDetail()
    } catch (caught) {
      setError(
        caught instanceof Error ? caught.message : 'The git request failed',
      )
    } finally {
      setBusy('')
    }
  }

  const refresh = async () => {
    if (!api || !projectId) return
    setBusy('refresh')
    setError('')
    try {
      setStatus(await api.git(projectId))
    } catch (caught) {
      setError(
        caught instanceof Error ? caught.message : 'Could not refresh git status',
      )
    } finally {
      setBusy('')
    }
  }

  const commit = async () => {
    if (!api || !projectId) return
    setBusy('commit')
    setError('')
    try {
      await api.gitCommit(projectId, message.trim())
      setMessage('')
      setStatus(await api.git(projectId))
      await useApp.getState().refreshDetail()
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'The commit failed')
    } finally {
      setBusy('')
    }
  }

  const unavailable = !status
    ? 'Git status is loading'
    : !status.available
      ? 'Git is not available'
      : !status.is_repo
        ? 'This project is not a git repository'
        : ''
  const remoteUnavailable =
    unavailable || (!status?.remote ? 'A remote is required' : '')
  const commitUnavailable =
    unavailable ||
    (status && status.changed.length === 0
      ? 'There are no changed files'
      : !message.trim()
        ? 'Enter a commit message'
        : '')

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <GitBranch />
            Git
          </DialogTitle>
          <DialogDescription>
            Repository state for the open project.
          </DialogDescription>
        </DialogHeader>
        {status ? (
          <div className="space-y-4">
            <div className="flex flex-wrap items-center gap-2">
              <Badge variant={status.is_repo ? 'default' : 'outline'}>
                {status.is_repo ? 'repository' : 'not a repository'}
              </Badge>
              {status.branch && (
                <Badge variant="outline">
                  {status.branch}
                </Badge>
              )}
              {status.ahead !== null && (
                <span className="flex items-center gap-1 text-xs text-muted-foreground">
                  <ArrowUp className="size-3" />
                  {status.ahead}
                </span>
              )}
              {status.behind !== null && (
                <span className="flex items-center gap-1 text-xs text-muted-foreground">
                  <ArrowDown className="size-3" />
                  {status.behind}
                </span>
              )}
            </div>
            <div className="text-sm">
              <span className="text-muted-foreground">
                Remote:{' '}
              </span>
              {status.remote || 'none'}
            </div>
            <div className="space-y-1">
              <Label>
                Changed files ({status.changed.length})
              </Label>
              <ScrollArea className="h-40 rounded-lg border">
                <div className="space-y-1 p-2 font-mono text-xs">
                  {status.changed.map((file) => (
                    <div
                      key={`${file.state}-${file.path}`}
                      className="flex gap-2"
                    >
                      <Badge variant="outline">
                        {file.state}
                      </Badge>
                      <span>
                        {file.path}
                      </span>
                    </div>
                  ))}
                  {status.changed.length === 0 && (
                    <p className="p-2 text-muted-foreground">
                      Working tree clean
                    </p>
                  )}
                </div>
              </ScrollArea>
            </div>
            <div className="flex flex-wrap gap-2">
              {!status.is_repo && (
                <GitButton
                  busy={busy}
                  label="Init"
                  reason={status.available ? '' : 'Git is not available'}
                  onClick={() => void action('init')}
                />
              )}
              <GitButton
                busy={busy}
                label="Fetch"
                reason={remoteUnavailable}
                onClick={() => void action('fetch')}
              />
              <GitButton
                busy={busy}
                label="Push"
                reason={remoteUnavailable}
                onClick={() => void action('push')}
              />
              <GitButton
                busy={busy}
                label="Pull"
                reason={
                  remoteUnavailable ||
                  (running
                    ? 'A card is running; stop it before pulling'
                    : '')
                }
                onClick={() => void action('pull')}
              />
              <Button
                variant="outline"
                size="sm"
                disabled={!!busy}
                onClick={() => void refresh()}
              >
                <RefreshCw />
                Refresh
              </Button>
            </div>
            <div className="flex gap-2">
              <Input
                aria-label="Commit message"
                placeholder="Commit message"
                value={message}
                onChange={(event) => setMessage(event.target.value)}
              />
              <Tooltip>
                <TooltipTrigger asChild>
                  <span>
                    <Button
                      disabled={!!commitUnavailable || !!busy}
                      onClick={() => void commit()}
                    >
                      {busy === 'commit' && (
                        <Loader2 className="animate-spin" />
                      )}
                      Commit
                    </Button>
                  </span>
                </TooltipTrigger>
                {commitUnavailable && (
                  <TooltipContent>
                    {commitUnavailable}
                  </TooltipContent>
                )}
              </Tooltip>
            </div>
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">
            Loading…
          </p>
        )}
        {error && (
          <Alert variant="destructive">
            <AlertCircle />
            <AlertDescription>
              {error}
            </AlertDescription>
          </Alert>
        )}
        <DialogFooter showCloseButton />
      </DialogContent>
    </Dialog>
  )
}
