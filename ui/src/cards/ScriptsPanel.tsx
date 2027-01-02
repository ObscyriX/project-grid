import { useCallback, useEffect, useState } from 'react'
import { ChevronDown, FileCode2 } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@/components/ui/collapsible'
import type { Script } from '../api/types'
import { useApp } from '../state/store'

export function ScriptsPanel({ cardId }: { cardId: string }) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const [scripts, setScripts] = useState<Script[]>([])
  const [open, setOpen] = useState(true)
  const [loading, setLoading] = useState(false)
  const [loaded, setLoaded] = useState(false)
  const [error, setError] = useState('')

  const load = useCallback(() => {
    if (!api || !projectId) return
    setLoading(true)
    setError('')
    void api
      .scripts(projectId, cardId)
      .then((next) => {
        setScripts(next)
        setLoaded(true)
      })
      .catch((caught: unknown) => {
        setError(
          caught instanceof Error ? caught.message : 'Could not load scripts',
        )
      })
      .finally(() => setLoading(false))
  }, [api, cardId, projectId])

  useEffect(() => {
    queueMicrotask(load)
  }, [load])

  if (loaded && scripts.length === 0 && !error && !loading) return null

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
                <FileCode2 className="size-4" />
                Scripts
              </CardTitle>
              <ChevronDown className={open ? 'rotate-180' : ''} />
            </Button>
          </CollapsibleTrigger>
        </CardHeader>
        <CollapsibleContent>
          <CardContent className="space-y-2">
            {loading && (
              <p className="text-xs text-muted-foreground">Loading scripts…</p>
            )}
            {error && (
              <Alert variant="destructive">
                <AlertDescription className="space-y-2">
                  <p>{error}</p>
                  <Button size="xs" variant="outline" onClick={load}>
                    Retry
                  </Button>
                </AlertDescription>
              </Alert>
            )}
            {scripts.map((script) => (
              <div key={script.name} className="rounded-lg border p-2">
                <div className="flex items-center gap-2">
                  <span className="font-mono text-xs">
                    {script.name}
                  </span>
                  {script.shared && (
                    <Badge variant="outline">
                      Shared
                    </Badge>
                  )}
                </div>
                <p className="mt-1 text-xs text-muted-foreground">
                  {script.description}
                </p>
              </div>
            ))}
          </CardContent>
        </CollapsibleContent>
      </Collapsible>
    </Card>
  )
}
