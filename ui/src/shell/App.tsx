import { useEffect, useMemo, useRef, useState } from 'react'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Skeleton } from '@/components/ui/skeleton'
import { Toaster } from '@/components/ui/sonner'
import { TooltipProvider } from '@/components/ui/tooltip'
import {
  Activity,
  AlertCircle,
  Bot,
  KeyRound,
  Monitor,
  Moon,
  RotateCw,
  Settings,
  Sun,
  Wifi,
} from 'lucide-react'

import { createApi } from '../api/client'
import { useApp } from '../state/store'
import {
  loadThemeChoice,
  resolveTheme,
  saveThemeChoice,
  type ThemeChoice,
} from '../state/theme'
import { Board } from '../cards/Board'
import { ApprovalsBell } from './ApprovalsBell'
import { EngineInstallDialog } from './EngineInstallDialog'
import { GitPanel } from './GitPanel'
import { MainChatDrawer } from './MainChatDrawer'
import { ProjectDialog } from './ProjectDialog'
import { ProviderLoginDialog } from './ProviderLoginDialog'
import { PromptsDialog } from '../dialogs/PromptsDialog'
import { ResourceBar } from './ResourceBar'
import { ServerDialog } from './ServerDialog'
import { Sidebar } from './Sidebar'
import { RunningPanel } from './RunningPanel'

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
  const runningOpen = useApp((state) => state.runningOpen)
  const running = useApp((state) => state.running)
  const runningRouteMissing = useApp((state) => state.runningRouteMissing)
  const runningButton = useRef<HTMLButtonElement>(null)
  const [themeChoice, setThemeChoice] = useState<ThemeChoice>(loadThemeChoice)
  const [systemTheme, setSystemTheme] = useState<'light' | 'dark'>(() =>
    window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
  )
  const resolvedTheme = resolveTheme(themeChoice, systemTheme)
  const [projectDialog, setProjectDialog] = useState(false)
  const [gitOpen, setGitOpen] = useState(false)
  const [networkOpen, setNetworkOpen] = useState(false)
  const [engineOpen, setEngineOpen] = useState(false)
  const [providerOpen, setProviderOpen] = useState(false)
  const [promptsOpen, setPromptsOpen] = useState(false)

  useEffect(() => {
    if (!api || initialized.current) return
    initialized.current = true
    void useApp.getState().init(api)
  }, [api])

  useEffect(() => {
    const root = document.documentElement
    root.classList.remove('light', 'dark')
    root.classList.add(resolvedTheme)
  }, [resolvedTheme])

  useEffect(() => {
    if (themeChoice !== 'system') return
    const query = window.matchMedia('(prefers-color-scheme: dark)')
    const update = () => setSystemTheme(query.matches ? 'dark' : 'light')
    query.addEventListener('change', update)
    return () => query.removeEventListener('change', update)
  }, [themeChoice])

  useEffect(() => {
    if (!runningOpen) return
    const handleEscape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      const dialogOpen = document.querySelector('[role="dialog"][data-state="open"]')
      if (dialogOpen) return
      event.preventDefault()
      useApp.getState().closeRunning()
      window.requestAnimationFrame(() => runningButton.current?.focus())
    }
    document.addEventListener('keydown', handleEscape)
    return () => document.removeEventListener('keydown', handleEscape)
  }, [runningOpen])

  const chooseTheme = (choice: ThemeChoice) => {
    if (choice === 'system') {
      setSystemTheme(
        window.matchMedia('(prefers-color-scheme: dark)').matches
          ? 'dark'
          : 'light',
      )
    }
    setThemeChoice(choice)
    saveThemeChoice(choice)
  }

  const runningCount =
    running.shells.length + running.background.length + running.engines.length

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
          />
          <main className="flex min-w-0 flex-1 flex-col">
            <header className="flex h-10 shrink-0 items-center justify-between border-b bg-card/50 px-3">
              <span className="flex items-center gap-2 text-xs text-muted-foreground">
                <span
                  className={`size-2 rounded-full ${
                    connected ? 'bg-primary' : 'bg-muted-foreground/50'
                  }`}
                  aria-hidden="true"
                />
                {connected ? 'Connected' : 'Connecting…'}
              </span>
              <div className="flex items-center gap-1">
                <Button
                  ref={runningButton}
                  size="sm"
                  variant={runningOpen ? 'secondary' : 'ghost'}
                  aria-pressed={runningOpen}
                  onClick={() => {
                    if (runningOpen) {
                      useApp.getState().closeRunning()
                      window.requestAnimationFrame(() => runningButton.current?.focus())
                    } else {
                      useApp.getState().openRunning()
                    }
                  }}
                >
                  <Activity />
                  <span>Running</span>
                  {!runningRouteMissing && runningCount > 0 && (
                    <span className="tabular-nums">{runningCount}</span>
                  )}
                </Button>
                <ApprovalsBell />
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <Button variant="ghost" size="sm" aria-label="Settings">
                      <Settings />
                      <span className="text-xs">Settings</span>
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end" className="w-56">
                    <DropdownMenuLabel>Machine settings</DropdownMenuLabel>
                    <DropdownMenuSub>
                      <DropdownMenuSubTrigger>
                        <Monitor />
                        Appearance
                      </DropdownMenuSubTrigger>
                      <DropdownMenuSubContent>
                        <DropdownMenuRadioGroup
                          value={themeChoice}
                          onValueChange={(value) => chooseTheme(value as ThemeChoice)}
                        >
                          <DropdownMenuRadioItem value="light">
                            <Sun />
                            Light
                          </DropdownMenuRadioItem>
                          <DropdownMenuRadioItem value="dark">
                            <Moon />
                            Dark
                          </DropdownMenuRadioItem>
                          <DropdownMenuRadioItem value="system">
                            <Monitor />
                            System
                          </DropdownMenuRadioItem>
                        </DropdownMenuRadioGroup>
                      </DropdownMenuSubContent>
                    </DropdownMenuSub>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem onSelect={() => setPromptsOpen(true)}>
                      <Bot />
                      Agent prompts
                    </DropdownMenuItem>
                    <DropdownMenuItem onSelect={() => setEngineOpen(true)}>
                      <Bot />
                      Agent engine
                    </DropdownMenuItem>
                    <DropdownMenuItem onSelect={() => setProviderOpen(true)}>
                      <KeyRound />
                      Provider sign-in
                    </DropdownMenuItem>
                    <DropdownMenuItem onSelect={() => setNetworkOpen(true)}>
                      <Wifi />
                      Network access
                    </DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
              </div>
            </header>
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
              <div className="relative flex min-h-0 min-w-0 flex-1">
                <div
                  aria-hidden={runningOpen}
                  inert={runningOpen ? true : undefined}
                  className={
                    runningOpen
                      ? 'absolute inset-0 invisible pointer-events-none'
                      : 'flex min-h-0 min-w-0 flex-1'
                  }
                >
                  <Board onNewProject={() => setProjectDialog(true)} onGit={() => setGitOpen(true)} />
                </div>
                {runningOpen && <RunningPanel />}
              </div>
            )}
          </main>
          <MainChatDrawer />
        </div>
        <ResourceBar />
      </div>
      <ProjectDialog open={projectDialog} onOpenChange={setProjectDialog} />
      <ServerDialog open={networkOpen} onOpenChange={setNetworkOpen} />
      <GitPanel open={gitOpen} onOpenChange={setGitOpen} />
      <EngineInstallDialog open={engineOpen} onOpenChange={setEngineOpen} />
      <ProviderLoginDialog open={providerOpen} onOpenChange={setProviderOpen} />
      <PromptsDialog open={promptsOpen} onOpenChange={setPromptsOpen} />
      <Toaster theme={resolvedTheme} />
    </TooltipProvider>
  )
}
