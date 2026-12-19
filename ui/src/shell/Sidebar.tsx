import {
  ChevronDown,
  MonitorCog,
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

export function Sidebar({
  onNewProject,
  onSettings,
  onDevices,
  onNetwork,
}: Props) {
  const projects = useApp((state) => state.projects)
  const openId = useApp((state) => state.openId)
  const groups = groupProjects(projects)

  return (
    <aside className="flex w-[260px] shrink-0 flex-col border-r bg-sidebar text-sidebar-foreground">
      <div className="flex h-12 items-center justify-between px-3">
        <div className="flex items-center gap-2 font-heading font-semibold">
          <Sparkles className="size-4 text-primary" />
          aic
        </div>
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
            const renderProject = (project: ProjectSummary) => (
              <Button
                key={project.id}
                variant={project.id === openId ? 'secondary' : 'ghost'}
                className="h-auto min-h-8 w-full justify-between px-2 py-1.5 text-left font-normal"
                onClick={() => {
                  void useApp.getState().openProject(project.id)
                }}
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
