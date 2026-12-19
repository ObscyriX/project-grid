import { useEffect, useState } from 'react'
import { Activity, ChevronDown, ChevronUp } from 'lucide-react'
import { Button } from '@/components/ui/button'

import type { SystemResources } from '../api/types'
import { useApp } from '../state/store'

/** How often the machine snapshot is refreshed; the flow says every 2–3 s. */
const POLL_MS = 2500

const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB']

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '—'
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${unit === 0 ? value.toFixed(0) : value.toFixed(1)} ${UNITS[unit]}`
}

function formatRate(bytesPerSecond: number): string {
  return `${formatBytes(bytesPerSecond)}/s`
}

function formatPercent(used: number, total: number): string {
  if (!Number.isFinite(total) || total <= 0) return '—'
  return `${Math.round((used / total) * 100)}%`
}

function formatCost(cost: number): string {
  if (!Number.isFinite(cost) || cost < 0) return '$0.00'
  return cost < 0.01 ? `$${cost.toFixed(4)}` : `$${cost.toFixed(2)}`
}

/**
 * A slim bar pinned to the bottom of the window: the machine's CPU, RAM, disk and
 * network use, polled from the server, plus the open project's active card count
 * and the total cost of this session. Collapses to a thin strip.
 */
export function ResourceBar() {
  const api = useApp((state) => state.api)
  const detail = useApp((state) => state.detail)
  const views = useApp((state) => state.views)
  const [open, setOpen] = useState(true)
  const [resources, setResources] = useState<SystemResources | null>(null)

  useEffect(() => {
    if (!api) return
    let stopped = false
    const poll = async () => {
      try {
        const next = await api.systemResources()
        if (!stopped) setResources(next)
      } catch {
        // The last reading stays on screen; the next poll tries again.
      }
    }
    void poll()
    const timer = setInterval(() => void poll(), POLL_MS)
    return () => {
      stopped = true
      clearInterval(timer)
    }
  }, [api])

  const activeCards = detail
    ? detail.project.cards.filter((card) => {
        const state = views[card.id]?.state
        return state === 'running' || state === 'idle'
      }).length
    : 0
  const totalCost = Object.values(views).reduce((sum, view) => sum + view.cost, 0)

  const cpu = resources ? `${resources.cpu_percent.toFixed(0)}%` : '—'
  const ram = resources
    ? `${formatBytes(resources.ram_used_bytes)} / ${formatBytes(resources.ram_total_bytes)}`
    : '—'
  const disk = resources
    ? formatPercent(resources.disk_used_bytes, resources.disk_total_bytes)
    : '—'
  const down = resources ? formatRate(resources.net_rx_bytes_per_sec) : '—'
  const up = resources ? formatRate(resources.net_tx_bytes_per_sec) : '—'

  if (!open) {
    return (
      <div className="flex h-6 shrink-0 items-center justify-end gap-2 border-t bg-muted/40 px-3 text-[11px] text-muted-foreground">
        <Activity className="size-3" />
        resources
        <Button
          variant="ghost"
          size="icon-xs"
          className="size-5"
          onClick={() => setOpen(true)}
        >
          <ChevronUp />
          <span className="sr-only">Show resources</span>
        </Button>
      </div>
    )
  }

  return (
    <div className="flex h-7 shrink-0 items-center gap-4 border-t bg-muted/40 px-3 font-mono text-[11px] text-muted-foreground">
      <span className="flex items-center gap-1.5" title="CPU use">
        <Activity className="size-3" />
        {cpu}
      </span>
      <span
        title={
          resources
            ? `RAM ${formatBytes(resources.ram_used_bytes)} of ${formatBytes(resources.ram_total_bytes)}`
            : 'RAM'
        }
      >
        RAM {ram}
      </span>
      <span
        title={
          resources
            ? `Disk ${formatBytes(resources.disk_used_bytes)} of ${formatBytes(resources.disk_total_bytes)}`
            : 'Disk'
        }
      >
        Disk {disk}
      </span>
      <span title="Network down / up">
        ↓ {down} ↑ {up}
      </span>
      <span className="ml-auto" title="Cards running or idle">
        {activeCards} active
      </span>
      <span title="Total model cost this session">{formatCost(totalCost)}</span>
      <Button
        variant="ghost"
        size="icon-xs"
        className="size-5"
        onClick={() => setOpen(false)}
      >
        <ChevronDown />
        <span className="sr-only">Hide resources</span>
      </Button>
    </div>
  )
}