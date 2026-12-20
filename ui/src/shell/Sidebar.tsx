import { useState } from 'react'
import {
  ChevronDown,
  MonitorCog,
  PanelLeftClose,
  PanelLeftOpen,
  Plus,
  Settings,
  Sparkles,
  Wifi,
} from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@/components/ui/collapsible'
import { Separator } from '@/components/ui/separator'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'

import { groupProjects } from '../state/groups'
import { useApp } from '../state/store'
import type { ProjectSummary } from '../api/types'

type Props = {
  onNewProject: () => void
  onSettings: () => void
  onDevices: () => void
  onNetwork: () => void
}

/** Where this browser remembers whether the sidebar is collapsed to its icon rail. */
const SIDEBAR_COLLAPSED_KEY = 'aic.sidebarCollapsed'

function readCollapsed(): boolean {
  if (typeof window === 'undefined') return false
  try {
    return window.localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === 'true'
  } catch {
    return false
  }
}

function writeCollapsed(collapsed: boolean): void {
  if (typeof window === 'undefined') return
  try {
    window.localStorage.setItem(SIDEBAR_COLLAPSED_KEY, String(collapsed))
  } catch {
    // Storage can be unavailable in private or restricted browser contexts.
  }
}

export function Sidebar({
  onNewProject,
  onSettings,
  onDevices,
  onNetwork,
}: Props) {
  const projects = useApp((state) => state.projects)
  const openId = useApp((state) => state.openId)
  const [collapsed, setCollapsed] = useState(readCollapsed)
  const groups = groupProjects(projects)

  const toggleCollapsed = () => {
    setCollapsed((current) => {
      const next = !current
      writeCollapsed(next)
      return next
    })
  }

  const openProject = (project: ProjectSummary) => {
    void useApp.getState().openProject(project.id)
  }

  const projectInitial = (project: ProjectSummary) =>
    (project.name.trim().charAt(0) || '?').toUpperCase()

  if (collapsed) {
    return (
      <aside className="flex w-14 shrink-0 flex-col border-r bg-sidebar text-sidebar-foreground">
        <div className="flex h-12 flex-col items-center justify-center gap-1">
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={toggleCollapsed}
                aria-label="Expand sidebar"
              >
                <PanelLeftOpen />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="right">
              Expand sidebar
            </TooltipContent>
          </Tooltip>
        </div>
        <Separator />
        <div className="flex justify-center p-2">
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={onNewProject}
                aria-label="New project"
              >
                <Plus />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="right">
              New project
            </TooltipContent>
          </Tooltip>
        </div>
        <nav className="flex flex-1 flex-col items-center gap-1 overflow-y-auto px-2 py-1">
          {projects.length === 0 ? (
            <span className="py-2 text-center text-[10px] text-muted-foreground">
              No projects
            </span>
          ) : (
            projects.map((project) => (
              <Tooltip key={project.id}>
                <TooltipTrigger asChild>
                  <Button
                    variant={project.id === openId ? 'secondary' : 'ghost'}
                    size="icon-sm"
                    className="relative shrink-0 font-medium"
                    onClick={() => openProject(project)}
                    aria-label={project.name}
                  >
                    {projectInitial(project)}
                    {project.running && (
                      <span
                        className="absolute right-0.5 top-0.5 size-1.5 rounded-full bg-primary"
                        aria-hidden="true"
                      />
                    )}
                  </Button>
                </TooltipTrigger>
                <TooltipContent side="right">
                  {project.name}
                  {project.group ? ` (${project.group})` : ''}
                  {project.running ? ' · running' : ''}
                </TooltipContent>
              </Tooltip>
            ))
          )}
        </nav>
        <Separator />
        <div className="flex flex-col items-center gap-1 p-2">
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={onDevices}
                disabled={!openId}
                aria-label="Devices"
              >
                <MonitorCog />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="right">
              Devices
            </TooltipContent>
          </Tooltip>
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={onSettings}
                disabled={!openId}
                aria-label="Project settings"
              >
                <Settings />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="right">
              Project settings
            </TooltipContent>
          </Tooltip>
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={onNetwork}
                aria-label="Network"
              >
                <Wifi />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="right">
              Network
            </TooltipContent>
          </Tooltip>
        </div>
      </aside>
    )
  }

  const renderProject = (project: ProjectSummary) => (
    <Button
      key={project.id}
      variant={project.id === openId ? 'secondary' : 'ghost'}
      className="h-auto min-h-8 w-full justify-between px-2 py-1.5 text-left font-normal"
      onClick={() => openProject(project)}
    >
      <span className="truncate">
        {project.name}
      </span>
      {project.running && (
        <Badge variant="secondary">
          running
        </Badge>
      )}
    </Button>
  )

  return (
    <aside className="flex w-[260px] shrink-0 flex-col border-r bg-sidebar text-sidebar-foreground">
      <div className="flex h-12 items-center justify-between px-3">
        <div className="flex items-center gap-2 font-heading font-semibold">
          <Sparkles className="size-4 text-primary" />
          aic
        </div>
        <div className="flex items-center gap-1">
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={onNewProject}
              >
                <Plus />
                <span className="sr-only">
                  New project
                </span>
              </Button>
            </TooltipTrigger>
            <TooltipContent>
              New project
            </TooltipContent>
          </Tooltip>
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={toggleCollapsed}
                aria-label="Collapse sidebar"
              >
                <PanelLeftClose />
              </Button>
            </TooltipTrigger>
            <TooltipContent>
              Collapse sidebar
            </TooltipContent>
          </Tooltip>
        </div>
      </div>
      <Separator />
      <nav className="flex-1 overflow-y-auto p-2">
        {projects.length === 0 ? (
          <div className="p-3 text-sm text-muted-foreground">
            <p className="mb-3">
              Your projects will appear here.
            </p>
            <Button className="w-full" onClick={onNewProject}>
              <Plus />
              New project
            </Button>
          </div>
        ) : (
          groups.map((group) => {
            // A group that holds only the project named after it needs no header.
            const only = group.projects[0]
            const redundantHeader =
              group.name !== null &&
              group.projects.length === 1 &&
              only.name.trim().toLowerCase() === group.name.trim().toLowerCase()
            if (redundantHeader) return renderProject(only)

            return (
              <Collapsible key={group.name ?? 'ungrouped'} defaultOpen>
                <CollapsibleTrigger asChild>
                  <Button
                    variant="ghost"
                    className="mb-1 w-full justify-between px-2 text-xs font-medium text-muted-foreground"
                  >
                    {group.name ?? 'Ungrouped'}
                    <ChevronDown className="size-3.5" />
                  </Button>
                </CollapsibleTrigger>
                <CollapsibleContent className="space-y-1">
                  {group.projects.map(renderProject)}
                </CollapsibleContent>
              </Collapsible>
            )
          })
        )}
      </nav>
      <Separator />
      <div className="space-y-1 p-2">
        <Button
          variant="ghost"
          className="w-full justify-start"
          onClick={onDevices}
          disabled={!openId}
        >
          <MonitorCog />
          Devices
        </Button>
        <Button
          variant="ghost"
          className="w-full justify-start"
          onClick={onSettings}
          disabled={!openId}
        >
          <Settings />
          Project settings
        </Button>
        <Button
          variant="ghost"
          className="w-full justify-start"
          onClick={onNetwork}
        >
          <Wifi />
          Network
        </Button>
      </div>
    </aside>
  )
}
