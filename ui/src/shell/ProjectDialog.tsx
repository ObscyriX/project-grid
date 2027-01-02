import { useEffect, useState } from 'react'
import { Folder, GitFork, Loader2, Plus } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandItem,
  CommandList,
} from '@/components/ui/command'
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
import { Switch } from '@/components/ui/switch'
import {
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from '@/components/ui/tabs'
import type { Project } from '../api/types'
import { FolderPickerDialog } from '../dialogs/FolderPickerDialog'
import { useApp } from '../state/store'

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

const messageOf = (error: unknown) =>
  error instanceof Error ? error.message : 'The request failed'

export function ProjectDialog({ open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const [tab, setTab] = useState('new')
  const [name, setName] = useState('')
  const [group, setGroup] = useState('')
  const [workingDir, setWorkingDir] = useState('')
  const [git, setGit] = useState(true)
  const [remote, setRemote] = useState('')
  const [localPath, setLocalPath] = useState('')
  const [url, setUrl] = useState('')
  const [dest, setDest] = useState('')
  const [folderPath, setFolderPath] = useState('')
  const [folderParent, setFolderParent] = useState<string | null>(null)
  const [dirs, setDirs] = useState<string[]>([])
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [homeDir, setHomeDir] = useState('')
  const [pickerTarget, setPickerTarget] = useState<'new' | 'local' | null>(null)

  useEffect(() => {
    if (!open || !api || homeDir) return
    void api
      .listFolders()
      .then((listing) => setHomeDir(listing.path))
      .catch(() => {})
  }, [open, api, homeDir])

  const slug = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '') || 'project-name'
  const sep = homeDir.includes('\\') ? '\\' : '/'
  const defaultWorkingDir = homeDir
    ? `${homeDir.replace(/[\\/]+$/, '')}${sep}.aic${sep}projects${sep}${slug}${sep}work`
    : `~/.aic/projects/${slug}/work`

  const browse = async (path?: string) => {
    if (!api) return
    setError('')
    try {
      const listing = await api.listFolders(path)
      setFolderPath(listing.path)
      setFolderParent(listing.parent)
      setDirs(listing.dirs)
    } catch (caught) {
      setError(messageOf(caught))
    }
  }

  const finish = async (project: Project) => {
    await useApp.getState().refreshProjects()
    await useApp.getState().openProject(project.id)
    await useApp.getState().refreshDetail()
    onOpenChange(false)
    setError('')
  }

  const submit = async () => {
    if (!api) return
    setBusy(true)
    setError('')
    try {
      const project =
        tab === 'new'
          ? await api.createProject({
              name: name.trim(),
              ...(group.trim() && { group: group.trim() }),
              ...(workingDir.trim() && {
                working_dir: workingDir.trim(),
              }),
              git,
              ...(remote.trim() && { remote: remote.trim() }),
            })
          : tab === 'local'
            ? await api.importProject({ path: localPath.trim() })
            : await api.importProject({
                url: url.trim(),
                ...(dest.trim() && { dest: dest.trim() }),
              })
      await finish(project)
    } catch (caught) {
      setError(messageOf(caught))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) {
          setError('')
          onOpenChange(next)
        }
      }}
    >
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>
            Add a project
          </DialogTitle>
          <DialogDescription>
            Create a project, open a local folder, or clone a git repository.
          </DialogDescription>
        </DialogHeader>
        <Tabs value={tab} onValueChange={setTab}>
          <TabsList className="w-full">
            <TabsTrigger value="new">
              <Plus />
              New
            </TabsTrigger>
            <TabsTrigger value="local">
              <Folder />
              Local folder
            </TabsTrigger>
            <TabsTrigger value="git">
              <GitFork />
              Git repository
            </TabsTrigger>
          </TabsList>
          <TabsContent value="new" className="space-y-3 pt-2">
            <div className="space-y-1">
              <Label htmlFor="project-name">
                Name
              </Label>
              <Input
                id="project-name"
                value={name}
                onChange={(event) => setName(event.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="project-group">
                Group
              </Label>
              <Input
                id="project-group"
                value={group}
                onChange={(event) => setGroup(event.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="project-dir">
                Working folder (optional)
              </Label>
              <div className="flex gap-2">
                <Input
                  id="project-dir"
                  value={workingDir}
                  placeholder={defaultWorkingDir}
                  onChange={(event) => setWorkingDir(event.target.value)}
                />
                <Button
                  type="button"
                  variant="outline"
                  onClick={() => setPickerTarget('new')}
                >
                  Browse
                </Button>
              </div>
              <p className="text-xs text-muted-foreground">
                Leave empty to use {defaultWorkingDir}
              </p>
            </div>
            <div className="flex items-center justify-between">
              <Label htmlFor="project-git">
                Initialize git
              </Label>
              <Switch
                id="project-git"
                checked={git}
                onCheckedChange={setGit}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="project-remote">
                Remote address (optional)
              </Label>
              <Input
                id="project-remote"
                value={remote}
                onChange={(event) => setRemote(event.target.value)}
              />
            </div>
          </TabsContent>
          <TabsContent value="local" className="space-y-3 pt-2">
            <div className="space-y-1">
              <Label htmlFor="local-path">
                Folder path
              </Label>
              <div className="flex gap-2">
                <Input
                  id="local-path"
                  value={localPath}
                  onChange={(event) => setLocalPath(event.target.value)}
                />
                <Button
                  type="button"
                  variant="outline"
                  onClick={() => setPickerTarget('local')}
                >
                  Browse
                </Button>
              </div>
            </div>
            {(folderPath || dirs.length > 0) && (
              <div className="rounded-lg border p-2">
                <div className="mb-2 flex items-center gap-2 text-xs text-muted-foreground">
                  <Button
                    size="xs"
                    variant="outline"
                    disabled={!folderParent}
                    onClick={() => {
                      void browse(folderParent ?? undefined)
                    }}
                  >
                    Up
                  </Button>
                  <span className="truncate">
                    {folderPath}
                  </span>
                </div>
                <ScrollArea className="h-36">
                  <Command>
                    <CommandList>
                      <CommandEmpty>
                        No folders
                      </CommandEmpty>
                      <CommandGroup>
                        {dirs.map((dir) => (
                          <CommandItem
                            key={dir}
                            value={dir}
                            onSelect={() => {
                              const separator = folderPath.endsWith('\\')
                                ? ''
                                : '\\'
                              const next = `${folderPath}${separator}${dir}`
                              setLocalPath(next)
                              void browse(next)
                            }}
                          >
                            <Folder />
                            {dir}
                          </CommandItem>
                        ))}
                      </CommandGroup>
                    </CommandList>
                  </Command>
                </ScrollArea>
              </div>
            )}
          </TabsContent>
          <TabsContent value="git" className="space-y-3 pt-2">
            <div className="space-y-1">
              <Label htmlFor="git-url">
                Git repository
              </Label>
              <Input
                id="git-url"
                value={url}
                onChange={(event) => setUrl(event.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="git-dest">
                Destination (optional)
              </Label>
              <Input
                id="git-dest"
                value={dest}
                onChange={(event) => setDest(event.target.value)}
              />
            </div>
          </TabsContent>
        </Tabs>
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
            onClick={() => onOpenChange(false)}
            disabled={busy}
          >
            Cancel
          </Button>
          <Button
            onClick={() => void submit()}
            disabled={
              busy ||
              (tab === 'new'
                ? !name.trim()
                : tab === 'local'
                  ? !localPath.trim()
                  : !url.trim())
            }
          >
            {busy && <Loader2 className="animate-spin" />}
            Add
          </Button>
        </DialogFooter>
      </DialogContent>
      <FolderPickerDialog
        open={pickerTarget !== null}
        onOpenChange={(next) => {
          if (!next) setPickerTarget(null)
        }}
        initialPath={pickerTarget === 'local' ? localPath : workingDir}
        title={pickerTarget === 'local' ? 'Open project folder' : 'Select working folder'}
        onSelect={(selectedDir) => {
          if (pickerTarget === 'local') setLocalPath(selectedDir)
          else setWorkingDir(selectedDir)
        }}
      />
    </Dialog>
  )
}
