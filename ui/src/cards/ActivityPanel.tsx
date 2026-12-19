import { useState } from 'react'
import { ChevronDown, Loader2, Square, Wrench } from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@/components/ui/collapsible'
import { useApp } from '../state/store'

export function ActivityPanel({ cardId }: { cardId: string }) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const view = useApp((state) => state.views[cardId])
  const [open, setOpen] = useState(true)
  const tools = [...(view?.items ?? [])]
    .filter((item) => item.kind === 'tool')
    .reverse()
  if (tools.length === 0) return null

  const abort = async () => {
    if (!api || !projectId) return
    try {
      await api.abortCard(projectId, cardId)
      await useApp.getState().refreshDetail()
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not stop the run',
      )
    }
  }

  return (
    <Card size="sm">
      <Collapsible open={open} onOpenChange={setOpen}>
        <CardHeader>
          <CollapsibleTrigger asChild>
            <Button
              variant="ghost"
              className="h-auto w-full justify-between p-0"
            >
              <CardTitle className="flex items-center gap-2">
                <Wrench className="size-4" />
                Activity
              </CardTitle>
              <ChevronDown className={open ? 'rotate-180' : ''} />
            </Button>
          </CollapsibleTrigger>
        </CardHeader>
        <CollapsibleContent>
          <CardContent className="space-y-3">
            {tools.map((tool) => (
              <div key={tool.id} className="space-y-2 rounded-lg border p-2">
                <div className="flex items-center justify-between gap-2">
                  <span className="truncate font-mono text-xs">
                    {tool.name}
                  </span>
                  <Badge
                    variant={tool.status === 'error' ? 'destructive' : 'outline'}
                  >
                    {tool.status === 'running' ? (
                      <Loader2 className="animate-spin" />
                    ) : (
                      tool.status
                    )}
                  </Badge>
                </div>
                <div className="min-w-0 max-h-40 overflow-auto rounded-md border bg-muted/30 p-2">
                  <pre className="whitespace-pre-wrap break-words font-mono text-xs text-muted-foreground">
                    {JSON.stringify(tool.args, null, 2)}
                  </pre>
                </div>
                {tool.output && (
                  <div className="min-w-0 max-h-48 overflow-auto rounded-md border p-2">
                    <pre className="whitespace-pre-wrap break-words font-mono text-xs">
                      {tool.output}
                    </pre>
                  </div>
                )}
                {tool.status === 'running' && (
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => void abort()}
                  >
                    <Square />
                    Stop
                  </Button>
                )}
              </div>
            ))}
          </CardContent>
        </CollapsibleContent>
      </Collapsible>
    </Card>
  )
}
