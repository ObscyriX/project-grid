import { useEffect, useMemo, useRef, useState } from 'react'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Skeleton } from '@/components/ui/skeleton'
import { Toaster } from '@/components/ui/sonner'
import { TooltipProvider } from '@/components/ui/tooltip'
import { AlertCircle, RotateCw } from 'lucide-react'

import { createApi } from '../api/client'
import { useApp } from '../state/store'
import { Board } from '../cards/Board'
import { ApprovalsBell } from './ApprovalsBell'
import { DevicesDialog } from './DevicesDialog'
import { GitPanel } from './GitPanel'
import { MainChatDrawer } from './MainChatDrawer'
import { ProjectDialog } from './ProjectDialog'
import { ResourceBar } from './ResourceBar'
import { SettingsDialog } from './SettingsDialog'
import { ServerDialog } from './ServerDialog'
import { Sidebar } from './Sidebar'

const loadToken = () => {
  const url = new URL(window.location.href)
  const addressToken = url.searchParams.get('token')
  if (addressToken) {
    sessionStorage.setItem('aic.token', addressToken)
    url.searchParams.delete('token')
    window.history.replaceState({}, '', `${url.pathname}${url.search}${url.hash}`)
    return addressToken
  }
  return sessionStorage.getItem('aic.token') ?? ''
}

export default function App() {
  const [token] = useState(loadToken)
  const api = useMemo(() => (token ? createApi({ base: '', token }) : null), [token])
  const initialized = useRef(false)
  const ready = useApp((state) => state.ready)
  const error = useApp((state) => state.error)
  const connected = useApp((state) => state.connected)
  const [hasConnected, setHasConnected] = useState(false)
  const [projectDialog, setProjectDialog] = useState(false)
  const [settingsDialog, setSettingsDialog] = useState(false)
  const [gitOpen, setGitOpen] = useState(false)
  const [devicesOpen, setDevicesOpen] = useState(false)
  const [networkOpen, setNetworkOpen] = useState(false)

  useEffect(() => {
    if (!api || initialized.current) return
    initialized.current = true
    void useApp.getState().init(api)
  }, [api])

  useEffect(() => {
    if (connected) setHasConnected(true)
  }, [connected])

  if (!token || !api) {
    return (
      <main className="flex min-h-screen items-center justify-center bg-background p-6">
        <Alert className="max-w-lg">
          <AlertCircle />
          <AlertTitle>
            Open Grid from the server address
          </AlertTitle>
          <AlertDescription>
            Start Grid server and open the address it prints. The access token is included in that address.
          </AlertDescription>
        </Alert>
      </main>
    )
  }

  return (
    <TooltipProvider>
      <div className="flex h-screen min-h-0 w-full max-w-full flex-col overflow-hidden bg-background text-foreground">
        <div className="flex min-h-0 min-w-0 flex-1">
          <Sidebar
            onNewProject={() => setProjectDialog(true)}
            onSettings={() => setSettingsDialog(true)}
            onDevices={() => setDevicesOpen(true)}
            onNetwork={() => setNetworkOpen(true)}
          />
          <main className="flex min-w-0 flex-1 flex-col">
            <header className="flex h-10 shrink-0 items-center justify-between border-b bg-card/50 px-3">
              <span className="font-heading text-sm font-semibold tracking-tight">Grid</span>
              <ApprovalsBell />
            </header>
            {hasConnected && !connected && (
              <div className="border-b px-4 py-1 text-right text-xs text-muted-foreground">
                Reconnecting…
              </div>
            )}
            {error && (
              <div className="border-b p-3">
                <Alert variant="destructive">
                  <AlertCircle />
                  <AlertTitle>
                    Cannot reach the server
                  </AlertTitle>
                  <AlertDescription className="flex items-center justify-between gap-3">
                    <span>
                      {error}
                    </span>
                    <Button size="sm" variant="outline" onClick={() => void useApp.getState().init(api)}>
                      <RotateCw /> Retry
                    </Button>
                  </AlertDescription>
                </Alert>
              </div>
            )}
            {!ready ? (
              <div className="grid flex-1 place-items-center">
                <div className="w-80 space-y-3">
                  <Skeleton className="h-5 w-1/2" />
                  <Skeleton className="h-44" />
                </div>
              </div>
            ) : (
              <Board onNewProject={() => setProjectDialog(true)} onGit={() => setGitOpen(true)} />
            )}
          </main>
          <MainChatDrawer />
        </div>
        <ResourceBar />
      </div>
      <ProjectDialog open={projectDialog} onOpenChange={setProjectDialog} />
      <SettingsDialog open={settingsDialog} onOpenChange={setSettingsDialog} />
      <DevicesDialog open={devicesOpen} onOpenChange={setDevicesOpen} />
      <ServerDialog open={networkOpen} onOpenChange={setNetworkOpen} />
      <GitPanel open={gitOpen} onOpenChange={setGitOpen} />
      <Toaster theme="dark" />
    </TooltipProvider>
  )
}
