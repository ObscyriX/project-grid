import { useEffect, useRef, useState } from 'react'
import type { PointerEvent as ReactPointerEvent } from 'react'
import { GitBranch, Loader2, Plus, RotateCcw } from 'lucide-react'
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
import { Label } from '@/components/ui/label'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'

import { useApp } from '../state/store'
import { panBy, resetView, zoomAt, type Viewport } from '../state/viewport'
import { Card } from './Card'

type Props = {
  onNewProject: () => void
  onGit: () => void
}

export function Board({ onNewProject, onGit }: Props) {
  const api = useApp((state) => state.api)
  const detail = useApp((state) => state.detail)
  const [addOpen, setAddOpen] = useState(false)
  const [name, setName] = useState('')
  const [parent, setParent] = useState('')
  const [device, setDevice] = useState('local')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [view, setView] = useState<Viewport>(resetView)
  const [panning, setPanning] = useState(false)
  const canvasRef = useRef<HTMLDivElement | null>(null)
  const drag = useRef<{ lastX: number; lastY: number; pointerId: number } | null>(null)
  const hasCanvas = detail !== null

  useEffect(() => {
    const element = canvasRef.current
    if (!element) return
    const onWheel = (event: WheelEvent) => {
      event.preventDefault()
      const rect = element.getBoundingClientRect()
      const px = event.clientX - rect.left
      const py = event.clientY - rect.top
      const factor = Math.exp(-event.deltaY * 0.0015)
      setView((current) => zoomAt(current, current.scale * factor, px, py))
    }
    element.addEventListener('wheel', onWheel, { passive: false })
    return () => element.removeEventListener('wheel', onWheel)
  }, [hasCanvas])

  if (!detail) {
    return (
      <div className="grid flex-1 place-items-center p-8">
        <div className="text-center">
          <h1 className="font-heading mb-2 text-xl">
            Welcome to aic
          </h1>
          <p className="mb-4 text-sm text-muted-foreground">
            Create a project to start an agent card.
          </p>
          <Button onClick={onNewProject}>
            <Plus />
            New project
          </Button>
        </div>
      </div>
    )
  }

  const cards = detail.project.cards
  const roots = cards.filter((card) => !card.parent)

  const addCard = async () => {
    if (!api) return
    setBusy(true)
    setError('')
    try {
      await api.addCard(detail.project.id, {
        name: name.trim(),
        ...(parent && { parent }),
        ...(device !== 'local' && { device }),
      })
      await useApp.getState().refreshDetail()
      setAddOpen(false)
      setName('')
      setParent('')
      setDevice('local')
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'The request failed')
    } finally {
      setBusy(false)
    }
  }

  const startPan = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return
    const target = event.target as Element | null
    if (target?.closest('[data-card],button,a,input,textarea')) return
    const element = canvasRef.current
    if (!element || !target || !element.contains(target)) return
    element.setPointerCapture(event.pointerId)
    drag.current = {
      lastX: event.clientX,
      lastY: event.clientY,
      pointerId: event.pointerId,
    }
    setPanning(true)
  }

  const movePan = (event: ReactPointerEvent<HTMLDivElement>) => {
    const current = drag.current
    if (!current || current.pointerId !== event.pointerId) return
    const dx = event.clientX - current.lastX
    const dy = event.clientY - current.lastY
    current.lastX = event.clientX
    current.lastY = event.clientY
    setView((value) => panBy(value, dx, dy))
  }

  const endPan = (event: ReactPointerEvent<HTMLDivElement>) => {
    const current = drag.current
    if (!current || current.pointerId !== event.pointerId) return
    drag.current = null
    setPanning(false)
    const element = canvasRef.current
    if (element?.hasPointerCapture(event.pointerId)) {
      element.releasePointerCapture(event.pointerId)
    }
  }

  return (
    <section className="flex min-h-0 min-w-0 max-w-full flex-1 flex-col overflow-hidden">
      <div className="flex h-12 shrink-0 items-center justify-between border-b px-4">
        <div className="min-w-0">
          <h1 className="truncate font-heading font-medium">
            {detail.project.name}
          </h1>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" size="sm" onClick={onGit}>
            <GitBranch />
            Git
          </Button>
          <Button size="sm" onClick={() => setAddOpen(true)}>
            <Plus />
            Add card
          </Button>
        </div>
      </div>
      <div
        ref={canvasRef}
        className={`relative min-h-0 min-w-0 max-w-full flex-1 touch-none overflow-hidden ${
          cards.length > 0
            ? panning
              ? 'cursor-grabbing select-none'
              : 'cursor-grab'
            : ''
        }`}
        style={{
          backgroundImage: 'radial-gradient(circle, var(--border) 1px, transparent 1px)',
          backgroundSize: '24px 24px',
        }}
        onPointerDown={startPan}
        onPointerMove={movePan}
        onPointerUp={endPan}
        onPointerCancel={endPan}
      >
        {cards.length === 0 ? (
          <div className="grid h-full place-items-center p-5">
            <div className="grid min-h-64 w-full max-w-xl place-items-center rounded-xl border border-dashed">
              <Button onClick={() => setAddOpen(true)}>
                <Plus />
                Add the first card
              </Button>
            </div>
          </div>
        ) : (
          <>
            <div
              className="absolute left-0 top-0 w-max"
              style={{
                transform: `translate(${view.x}px, ${view.y}px) scale(${view.scale})`,
                transformOrigin: '0 0',
              }}
            >
              <div className="flex w-max items-start gap-5 p-5">
                {roots.map((root) => (
                  <div key={root.id} className="flex flex-col items-center">
                    <Card card={root} />
                    {cards.some((card) => card.parent === root.id) && (
                      <div className="h-6 w-px bg-border" />
                    )}
                    <div className="flex items-start gap-4">
                      {cards
                        .filter((card) => card.parent === root.id)
                        .map((worker) => (
                          <div
                            key={worker.id}
                            className="relative pt-4 before:absolute before:inset-x-0
                              before:top-0 before:h-px before:bg-border
                              after:absolute after:top-0 after:left-1/2 after:h-4
                              after:w-px after:bg-border"
                          >
                            <Card card={worker} />
                          </div>
                        ))}
                    </div>
                  </div>
                ))}
              </div>
            </div>
            <Button
              variant="outline"
              size="sm"
              className="absolute right-3 top-3 z-10"
              onPointerDown={(event) => event.stopPropagation()}
              onClick={() => setView(resetView())}
            >
              <RotateCcw />
              Reset view
            </Button>
          </>
        )}
      </div>
      <Dialog
        open={addOpen}
        onOpenChange={(open) => {
          if (!busy) {
            setError('')
            setAddOpen(open)
          }
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              Add card
            </DialogTitle>
            <DialogDescription>
              Create a lead card or a worker under another card.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-3">
            <div className="space-y-1">
              <Label htmlFor="card-name">
                Name
              </Label>
              <Input
                id="card-name"
                value={name}
                onChange={(event) => setName(event.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label>
                Device
              </Label>
              <Select value={device} onValueChange={setDevice}>
                <SelectTrigger className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="local">
                    This machine
                  </SelectItem>
                  {detail.project.devices.map((item) => (
                    <SelectItem key={item.id} value={item.id}>
                      {item.id}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1">
              <Label>
                Parent (optional)
              </Label>
              <Select
                value={parent || 'none'}
                onValueChange={(value) => {
                  setParent(value === 'none' ? '' : value)
                }}
              >
                <SelectTrigger className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="none">
                    No parent
                  </SelectItem>
                  {cards.map((card) => (
                    <SelectItem key={card.id} value={card.id}>
                      {card.name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          </div>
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
              onClick={() => setAddOpen(false)}
            >
              Cancel
            </Button>
            <Button
              disabled={busy || !name.trim()}
              onClick={() => void addCard()}
            >
              {busy && <Loader2 className="animate-spin" />}
              Add card
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  )
}
