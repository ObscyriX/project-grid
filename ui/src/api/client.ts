import type {
  ApprovalDecisionBody,
  ApprovalMode,
  ApprovalsResponse,
  AttachmentInfo,
  Card,
  CardFileName,
  CardPosition,
  CardStatus,
  DeviceCheck,
  EngineStatus,
  Envelope,
  FolderListing,
  GitStatus,
  Limits,
  MediaListing,
  ModelInfo,
  Plan,
  Project,
  ProjectChat,
  ProjectChatOutcome,
  ProjectChatSummary,
  ProjectDetail,
  ProjectSummary,
  PromptCatalog,
  PromptSection,
  PromptSectionKey,
  ProviderStatus,
  RunningSnapshot,
  Script,
  ServerInfo,
  StoredEvent,
  SystemResources,
  CreateTaskBody,
  CreateTaskGroupBody,
  EditTaskBody,
  Task,
  TaskGroup,
} from './types'

/** A call the server refused. `status` is the HTTP status; `message` is the server's `error` text. */
export class ApiError extends Error {
  readonly status: number
  readonly outcome?: ProjectChatOutcome
  readonly chat?: ProjectChat

  constructor(status: number, message: string, outcome?: ProjectChatOutcome, chat?: ProjectChat) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.outcome = outcome
    this.chat = chat
  }
}

export type NewProject = { name: string; group?: string; working_dir?: string; git?: boolean; remote?: string }
export type ImportProject = { path: string } | { url: string; dest?: string }
export type ProjectPatch = Partial<
  Pick<Project, 'name' | 'group' | 'working_dir' | 'remote' | 'lead_can_add_cards' | 'limits'>
>
export type NewCard = { name: string; model?: string; tools?: string[]; thinking?: string | null; parent?: string; device?: string }
export type DeviceBody = { host: string; os: 'linux' | 'windows'; engine_command?: string[] | null }
export type GatewayBody = { name: string; address: string; token: string }
export type CardPatch = Partial<
  Pick<Card, 'name' | 'model' | 'tools' | 'parent' | 'working_dir' | 'device'>
>
export type GitAction = 'init' | 'push' | 'fetch' | 'pull'

/** Everything the page can ask of the server. The only code that calls it. */
export interface Api {
  createTaskGroup(project: string, body: CreateTaskGroupBody): Promise<TaskGroup>
  taskGroups(project: string, archived?: boolean): Promise<TaskGroup[]>
  taskGroup(project: string, group: string): Promise<TaskGroup>
  archiveTaskGroup(project: string, group: string): Promise<TaskGroup>
  restoreTaskGroup(project: string, group: string): Promise<TaskGroup>
  tasks(project: string, options?: { group_id?: string; state?: string; archived?: boolean }): Promise<Task[]>
  createTask(project: string, body: CreateTaskBody): Promise<Task>
  task(project: string, task: string): Promise<Task>
  editTask(project: string, task: string, body: EditTaskBody): Promise<Task>
  linkTask(project: string, task: string, dependsOn: string): Promise<Task>
  unlinkTask(project: string, task: string, dependsOn: string): Promise<Task>
  doneTask(project: string, task: string, result?: string | null): Promise<Task>
  retryTask(project: string, task: string): Promise<Task>
  skipTask(project: string, task: string): Promise<Task>
  cancelTask(project: string, task: string): Promise<Task>
  health(): Promise<void>
  serverInfo(): Promise<ServerInfo>
  /** Switches access from other devices on the network on or off. */
  setLan(lan: boolean): Promise<ServerInfo>
  recommendedLimits(): Promise<Limits>
  listFolders(path?: string): Promise<FolderListing>
  /** One snapshot of the machine's CPU, RAM, disk and network use. */
  systemResources(): Promise<SystemResources>
  /** One all-project view of active shells, background processes, engines and recent commands. */
  getRunning(metrics?: boolean): Promise<RunningSnapshot>
  /** Stops a Grid-tracked background process by its opaque registry ID. */
  stopBackgroundProcess(id: string): Promise<void>
  engineStatus(): Promise<EngineStatus>
  installEngine(): Promise<EngineStatus>
  removeEngine(): Promise<void>
  providers(): Promise<ProviderStatus[]>
  saveProviderToken(id: string, token: string): Promise<ProviderStatus>
  removeProviderToken(id: string): Promise<void>
  createGateway(body: GatewayBody): Promise<ProviderStatus>
  updateGateway(id: string, body: GatewayBody): Promise<ProviderStatus>
  refreshGateway(id: string): Promise<ProviderStatus>
  removeGateway(id: string): Promise<void>
  /** Pending human-in-the-loop approvals across all projects plus the global mode. */
  approvals(): Promise<ApprovalsResponse>
  decideApproval(id: number, body: ApprovalDecisionBody): Promise<void>
  setApprovalMode(mode: ApprovalMode): Promise<ApprovalMode>
  /** Shared project memory (`memory.md`). */
  projectMemory(project: string): Promise<string>
  promoteMemory(project: string, text: string, sourceCard?: string): Promise<string>
  /** Lists image, audio, video and PDF files in a folder. */
  listMedia(project: string, dir?: string): Promise<MediaListing>
  /** Saves the project's Media Viewer folder path on the server. */
  setMediaDir(project: string, dir: string | null): Promise<string | null>
  /** Authenticated URL for streaming a media file into <img>, <audio>, <video> or <iframe>. */
  mediaFileUrl(project: string, path: string): string
  /** Deletes a media file inside the project's allowed folders. */
  deleteMediaFile(project: string, path: string): Promise<void>
  /** Uploads a base64-encoded attachment into the project's `work/attachments/` folder. */
  uploadAttachment(project: string, card: string, name: string, contentBase64: string): Promise<AttachmentInfo>
  /** Project-scoped multi-thread assistant chats (VS Code style, separate from canvas cards). */
  projectChats(project: string): Promise<ProjectChatSummary[]>
  createProjectChat(project: string, title?: string): Promise<ProjectChat>
  projectChat(project: string, chatId: string, size?: number): Promise<ProjectChat>
  renameProjectChat(project: string, chatId: string, title: string): Promise<ProjectChat>
  setProjectChatModel(project: string, chatId: string, model: string | null): Promise<ProjectChat>
  setProjectChatThinking(project: string, chatId: string, thinking: string | null): Promise<ProjectChat>
  abortProjectChat(project: string, chatId: string): Promise<{ aborted: boolean }>
  projectChatContext(project: string, chatId: string): Promise<{ system_prompt: string; snapshot: unknown }>
  deleteProjectChat(project: string, chatId: string): Promise<void>
  sendProjectChatMessage(
    project: string,
    chatId: string,
    text: string,
    options?: { retry?: boolean },
  ): Promise<ProjectChat>
  sendProjectChatMessageStream(
    project: string,
    chatId: string,
    text: string,
    handlers: {
      onThinkingDelta?: (text: string) => void
      onTextDelta?: (text: string) => void
      retry?: boolean
    },
    signal?: AbortSignal,
  ): Promise<{ chat: ProjectChat; outcome: ProjectChatOutcome; aborted: boolean }>

  projects(): Promise<ProjectSummary[]>
  createProject(body: NewProject): Promise<Project>
  importProject(body: ImportProject): Promise<Project>
  project(id: string): Promise<ProjectDetail>
  updateProject(id: string, patch: ProjectPatch): Promise<Project>
  /** Deletes the whole project. Irreversible; the server stops its cards first. */
  deleteProject(id: string): Promise<void>
  /** Clones a project's cards, prompts, positions and dependencies without chat/notes. */
  cloneTemplate(project: string, name: string): Promise<Project>
  setCardPosition(project: string, card: string, position: CardPosition): Promise<Card>

  /** Adds a device to a project, or replaces the one with the same ID. */
  setDevice(project: string, id: string, body: DeviceBody): Promise<Project>
  removeDevice(project: string, id: string): Promise<void>
  /** Checks that the engine answers on a device. `id` may be 'local'. */
  checkDevice(project: string, id: string): Promise<DeviceCheck>
  /** Clears stopped/failed/aborted status and stale open assignments on non-running cards. */
  resetProjectStatus(project: string): Promise<{ ok: boolean; cards: string[] }>
  /** Starts a fresh chat session on every card in the project (keeps notes, plan and scripts). */
  resetProjectChats(project: string): Promise<{ ok: boolean; cards: string[] }>

  globalPrompts(): Promise<PromptCatalog>
  projectPrompts(project: string): Promise<PromptCatalog>
  saveGlobalPrompt(key: PromptSectionKey, text: string): Promise<PromptSection>
  resetGlobalPrompt(key: PromptSectionKey): Promise<PromptSection>
  saveProjectPrompt(project: string, key: string, text: string): Promise<PromptSection>
  resetProjectPrompt(project: string, key: string): Promise<PromptSection>

  addCard(project: string, body: NewCard): Promise<Card>
  updateCard(project: string, card: string, patch: CardPatch): Promise<Card>
  removeCard(project: string, card: string): Promise<void>
  startCard(project: string, card: string): Promise<CardStatus>
  stopCard(project: string, card: string): Promise<CardStatus>
  abortCard(project: string, card: string): Promise<CardStatus>
  /** Stops the card and starts it on a fresh chat session; its notes, plan and scripts stay. */
  newSession(project: string, card: string): Promise<CardStatus>
  sendMessage(project: string, card: string, text: string): Promise<void>
  status(project: string, card: string): Promise<CardStatus>
  /** The logged events after number `since`. `includeDeltas` omits streaming deltas when false. */
  events(project: string, card: string, since: number, includeDeltas?: boolean, limit?: number): Promise<StoredEvent[]>

  cardFile(project: string, card: string, name: CardFileName): Promise<string>
  setPrompt(project: string, card: string, text: string): Promise<void>
  systemPrompt(project: string, card: string): Promise<string>
  plan(project: string, card: string): Promise<Plan>
  scripts(project: string, card: string): Promise<Script[]>
  models(project: string, card: string): Promise<ModelInfo[]>
  setModel(project: string, card: string, provider: string, id: string): Promise<void>
  setThinking(project: string, card: string, thinking: string | null): Promise<void>

  git(project: string): Promise<GitStatus>
  gitAction(project: string, action: GitAction): Promise<GitStatus>
  /** Returns the new commit's short hash. */
  gitCommit(project: string, message: string): Promise<string>

  /**
   * Opens the live event stream. `onStatus` is called with true each time it connects and false
   * each time it drops; it reconnects every two seconds. Returns a function that closes it for good.
   */
  connect(onEvent: (event: Envelope) => void, onStatus: (connected: boolean) => void): () => void
}

export interface ApiOptions {
  /** The server's address without a trailing slash, or '' for the page's own address. */
  base: string
  token: string
  /** Stand-ins for tests. */
  fetch?: typeof fetch
  WebSocket?: typeof WebSocket
}

export function createApi(_options: ApiOptions): Api {
  const fetchImpl = _options.fetch ?? globalThis.fetch
  const base = _options.base.replace(/\/+$/, '')

  function httpBase(): string {
    if (base) return base
    if (typeof window !== 'undefined' && window.location) {
      return window.location.origin
    }
    return ''
  }

  function wsBase(): string {
    if (base) {
      return base.replace(/^http:/, 'ws:').replace(/^https:/, 'wss:')
    }
    if (typeof window !== 'undefined' && window.location) {
      return `${window.location.protocol === 'https:' ? 'wss:' : 'ws:'}//${window.location.host}`
    }
    return 'ws://127.0.0.1:8790'
  }

  function part(value: string): string {
    return encodeURIComponent(value)
  }

  function cardPath(project: string, card: string): string {
    return `/api/projects/${part(project)}/cards/${part(card)}`
  }

  function errorMessage(status: number, body: string): string {
    if (body) {
      try {
        const parsed = JSON.parse(body) as unknown
        if (typeof parsed === 'object' && parsed !== null && 'error' in parsed) {
          const text = (parsed as { error?: unknown }).error
          if (typeof text === 'string' && text) return text
        }
      } catch {
        // A non-JSON 500 response still needs a useful error.
      }
    }
    if (status) return `Request failed with status ${status}`
    return body || 'Request failed'
  }

  async function request<T>(path: string, init?: RequestInit): Promise<T> {
    const headers = new Headers(init?.headers)
    headers.set('Authorization', `Bearer ${_options.token}`)
    if (init?.body !== undefined) headers.set('Content-Type', 'application/json')

    let response: Response
    try {
      response = await fetchImpl(`${httpBase()}${path}`, { ...init, headers })
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      throw new ApiError(0, message || 'Request failed')
    }

    if (response.status === 204) return undefined as T

    const text = await response.text()
    if (!response.ok) {
      throw new ApiError(response.status, errorMessage(response.status, text))
    }
    if (!text.trim()) return undefined as T
    return JSON.parse(text) as T
  }

  function get<T>(path: string): Promise<T> {
    return request<T>(path)
  }

  function send<T>(path: string, method: 'POST' | 'PATCH' | 'PUT' | 'DELETE', body?: unknown): Promise<T> {
    const init: RequestInit = { method }
    if (body !== undefined) init.body = JSON.stringify(body)
    return request<T>(path, init)
  }

  const api: Api = {
    health: () => get<void>('/api/health'),
    serverInfo: () => get<ServerInfo>('/api/server'),
    setLan: (lan) => send<ServerInfo>('/api/server', 'PUT', { lan }),
    recommendedLimits: () => get<Limits>('/api/limits/recommended'),
    listFolders: (path) => get<FolderListing>(path === undefined ? '/api/fs' : `/api/fs?path=${encodeURIComponent(path)}`),
    systemResources: () => get<SystemResources>('/api/system/resources'),
    getRunning: (metrics) =>
      get<RunningSnapshot>(metrics ? '/api/running?metrics=true' : '/api/running'),
    stopBackgroundProcess: (id) =>
      send<void>(`/api/running/processes/${part(id)}/stop`, 'POST'),
    engineStatus: () => get<EngineStatus>('/api/engine'),
    installEngine: () => send<EngineStatus>('/api/engine/install', 'POST'),
    removeEngine: () => send<void>('/api/engine', 'DELETE'),
    providers: () => get<ProviderStatus[]>('/api/providers'),
    saveProviderToken: (id, token) =>
      send<ProviderStatus>(`/api/providers/${part(id)}/credential`, 'PUT', { token }),
    removeProviderToken: (id) =>
      send<void>(`/api/providers/${part(id)}/credential`, 'DELETE'),
    createGateway: (body) => send<ProviderStatus>('/api/providers/gateways', 'POST', body),
    updateGateway: (id, body) =>
      send<ProviderStatus>(`/api/providers/gateways/${part(id)}`, 'PUT', body),
    refreshGateway: (id) =>
      send<ProviderStatus>(`/api/providers/gateways/${part(id)}/refresh`, 'POST'),
    removeGateway: (id) =>
      send<void>(`/api/providers/gateways/${part(id)}`, 'DELETE'),
    approvals: () => get<ApprovalsResponse>('/api/approvals'),
    decideApproval: (id, body) =>
      send<void>(`/api/approvals/${encodeURIComponent(String(id))}/decide`, 'POST', body),
    setApprovalMode: (mode) =>
      send<{ mode: ApprovalMode }>('/api/settings/approval-mode', 'PUT', { mode }).then(
        (answer) => answer.mode,
      ),
    projectMemory: (project) =>
      get<{ text: string }>(`/api/projects/${part(project)}/memory`).then((answer) => answer.text),
    promoteMemory: (project, text, sourceCard) =>
      send<{ text: string }>(`/api/projects/${part(project)}/memory/promote`, 'POST', {
        text,
        source_card: sourceCard,
      }).then((answer) => answer.text),
    listMedia: (project, dir) => {
      const path =
        dir && dir.trim()
          ? `/api/projects/${part(project)}/media?dir=${encodeURIComponent(dir.trim())}`
          : `/api/projects/${part(project)}/media`
      return get<MediaListing>(path)
    },
    setMediaDir: (project, dir) =>
      send<{ dir: string | null }>(`/api/projects/${part(project)}/media-dir`, 'PUT', { dir }).then(
        (answer) => answer.dir,
      ),
    mediaFileUrl: (project, filePath) =>
      `${httpBase()}/api/projects/${part(project)}/media/file?path=${encodeURIComponent(filePath)}&token=${encodeURIComponent(_options.token)}`,
    deleteMediaFile: (project, filePath) =>
      send<void>(
        `/api/projects/${part(project)}/media/file?path=${encodeURIComponent(filePath)}`,
        'DELETE',
      ),
    uploadAttachment: (project, card, name, contentBase64) =>
      send<AttachmentInfo>(`${cardPath(project, card)}/attachments`, 'POST', {
        name,
        content_base64: contentBase64,
      }),
    projectChats: (project) => get<ProjectChatSummary[]>(`/api/projects/${part(project)}/chats`),
    createProjectChat: (project, title) =>
      send<ProjectChat>(`/api/projects/${part(project)}/chats`, 'POST', title ? { title } : {}),
    projectChat: (project, chatId, size) =>
      get<ProjectChat>(
        `/api/projects/${part(project)}/chats/${part(chatId)}${size === undefined ? '' : `?limit=${encodeURIComponent(String(size))}`}`,
      ),
    renameProjectChat: (project, chatId, title) =>
      send<ProjectChat>(`/api/projects/${part(project)}/chats/${part(chatId)}`, 'PATCH', { title }),
    setProjectChatModel: (project, chatId, model) =>
      send<ProjectChat>(`/api/projects/${part(project)}/chats/${part(chatId)}`, 'PATCH', { model }),
    setProjectChatThinking: (project, chatId, thinking) =>
      send<ProjectChat>(`/api/projects/${part(project)}/chats/${part(chatId)}`, 'PATCH', { thinking }),
    abortProjectChat: (project, chatId) =>
      send<{ aborted: boolean }>(`/api/projects/${part(project)}/chats/${part(chatId)}/abort`, 'POST'),
    projectChatContext: (project, chatId) =>
      get<{ system_prompt: string; snapshot: unknown }>(
        `/api/projects/${part(project)}/chats/${part(chatId)}/context`,
      ),
    deleteProjectChat: (project, chatId) =>
      send<void>(`/api/projects/${part(project)}/chats/${part(chatId)}`, 'DELETE'),
    sendProjectChatMessage: (project, chatId, text, options) =>
      send<ProjectChat>(
        `/api/projects/${part(project)}/chats/${part(chatId)}/messages`,
        'POST',
        options?.retry === true ? { text, retry: true } : { text },
      ),
    sendProjectChatMessageStream: async (project, chatId, text, handlers, signal) => {
      let response: Response
      try {
        response = await fetchImpl(
          `${httpBase()}/api/projects/${part(project)}/chats/${part(chatId)}/messages/stream`,
          {
            method: 'POST',
            headers: {
              Authorization: `Bearer ${_options.token}`,
              'Content-Type': 'application/json',
            },
            body: JSON.stringify(handlers.retry === true ? { text, retry: true } : { text }),
            signal,
          },
        )
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error)
        throw new ApiError(0, message || 'Streaming request failed')
      }
      if (!response.ok) {
        let message = response.statusText || `HTTP ${response.status}`
        try {
          const parsed = (await response.json()) as { error?: unknown }
          if (typeof parsed.error === 'string' && parsed.error.length > 0) {
            message = parsed.error
          }
        } catch {
          // ignore invalid error body
        }
        throw new ApiError(response.status, message)
      }
      if (!response.body) {
        throw new ApiError(500, 'Streaming response body missing')
      }

      const reader = response.body.getReader()
      const decoder = new TextDecoder()
      let buffer = ''
      let doneResult: {
        chat: ProjectChat
        outcome: ProjectChatOutcome
        aborted: boolean
      } | null = null

      const outcomeFrom = (value: unknown): ProjectChatOutcome | undefined => {
        return value === 'completed' ||
          value === 'failed' ||
          value === 'timed_out' ||
          value === 'stopped'
          ? value
          : undefined
      }

      const handleRecord = (record: string) => {
        let eventName: string | undefined
        const data: string[] = []
        for (const line of record.split(/\r?\n/)) {
          if (line.startsWith('event:')) eventName = line.slice(6).trim()
          if (line.startsWith('data:')) data.push(line.slice(5).trim())
        }
        if (data.length === 0) return

        let payload: {
          type?: string
          text?: string
          error?: string
          aborted?: boolean
          outcome?: string
          chat?: ProjectChat
        }
        try {
          payload = JSON.parse(data.join('\n')) as typeof payload
        } catch {
          throw new ApiError(500, 'Invalid stream record')
        }

        const recordName = eventName || payload.type
        if (recordName === 'thinking_delta' && typeof payload.text === 'string') {
          handlers.onThinkingDelta?.(payload.text)
        } else if (recordName === 'text_delta' && typeof payload.text === 'string') {
          handlers.onTextDelta?.(payload.text)
        } else if (recordName === 'done' && payload.chat) {
          const outcome =
            outcomeFrom(payload.outcome) ??
            (payload.aborted ? 'stopped' : 'completed')
          doneResult = {
            chat: payload.chat,
            outcome,
            aborted: outcome === 'stopped' || Boolean(payload.aborted),
          }
        } else if (recordName === 'error') {
          const outcome = outcomeFrom(payload.outcome)
          throw new ApiError(
            500,
            payload.error ?? 'Streaming error',
            outcome === 'timed_out' ? 'timed_out' : 'failed',
            payload.chat,
          )
        } else if (
          recordName === 'thinking_delta' ||
          recordName === 'text_delta' ||
          recordName === 'done'
        ) {
          throw new ApiError(500, 'Invalid stream record')
        }
      }

      while (true) {
        const { done, value } = await reader.read()
        if (done) break
        buffer += decoder.decode(value, { stream: true })
        const parts = buffer.split(/\r?\n\r?\n/)
        buffer = parts.pop() ?? ''
        for (const record of parts) handleRecord(record)
      }
      if (buffer.trim()) {
        handleRecord(buffer)
      }
      if (!doneResult) {
        throw new ApiError(500, 'Stream ended before completion')
      }
      return doneResult
    },

    createTaskGroup: (project, body) =>
      send<TaskGroup>(`/api/projects/${part(project)}/task-groups`, 'POST', body),
    taskGroups: (project, archived) =>
      get<{ groups: TaskGroup[] }>(
        `/api/projects/${part(project)}/task-groups${archived ? '?archived=true' : ''}`,
      ).then((answer) => answer.groups),
    taskGroup: (project, group) =>
      get<TaskGroup>(`/api/projects/${part(project)}/task-groups/${part(group)}`),
    archiveTaskGroup: (project, group) =>
      send<TaskGroup>(`/api/projects/${part(project)}/task-groups/${part(group)}/archive`, 'POST'),
    restoreTaskGroup: (project, group) =>
      send<TaskGroup>(`/api/projects/${part(project)}/task-groups/${part(group)}/restore`, 'POST'),
    tasks: (project, options) => {
      const params = new URLSearchParams()
      if (options?.group_id) params.set('group_id', options.group_id)
      if (options?.state) params.set('state', options.state)
      if (options?.archived) params.set('archived', 'true')
      const query = params.size > 0 ? `?${params.toString()}` : ''
      return get<{ tasks: Task[] }>(`/api/projects/${part(project)}/tasks${query}`).then(
        (answer) => answer.tasks,
      )
    },
    createTask: (project, body) =>
      send<Task>(`/api/projects/${part(project)}/tasks`, 'POST', body),
    task: (project, task) =>
      get<Task>(`/api/projects/${part(project)}/tasks/${part(task)}`),
    editTask: (project, task, body) =>
      send<Task>(`/api/projects/${part(project)}/tasks/${part(task)}`, 'PATCH', body),
    linkTask: (project, task, dependsOn) =>
      send<Task>(
        `/api/projects/${part(project)}/tasks/${part(task)}/dependencies/${part(dependsOn)}`,
        'POST',
      ),
    unlinkTask: (project, task, dependsOn) =>
      send<Task>(
        `/api/projects/${part(project)}/tasks/${part(task)}/dependencies/${part(dependsOn)}`,
        'DELETE',
      ),
    doneTask: (project, task, result) =>
      send<Task>(`/api/projects/${part(project)}/tasks/${part(task)}/done`, 'POST', { result: result ?? null }),
    retryTask: (project, task) =>
      send<Task>(`/api/projects/${part(project)}/tasks/${part(task)}/retry`, 'POST'),
    skipTask: (project, task) =>
      send<Task>(`/api/projects/${part(project)}/tasks/${part(task)}/skip`, 'POST'),
    cancelTask: (project, task) =>
      send<Task>(`/api/projects/${part(project)}/tasks/${part(task)}/cancel`, 'POST'),

    projects: () => get<ProjectSummary[]>('/api/projects'),
    createProject: (body) => send<Project>('/api/projects', 'POST', body),
    importProject: (body) => send<Project>('/api/projects/import', 'POST', body),
    project: (id) => get<ProjectDetail>(`/api/projects/${part(id)}`),
    updateProject: (id, patch) => send<Project>(`/api/projects/${part(id)}`, 'PATCH', patch),
    deleteProject: (id) => send<void>(`/api/projects/${part(id)}`, 'DELETE'),
    cloneTemplate: (project, name) =>
      send<Project>(`/api/projects/${part(project)}/clone-template`, 'POST', { name }),
    setCardPosition: (project, card, position) =>
      send<Card>(`${cardPath(project, card)}/position`, 'PUT', position),
    setDevice: (project, id, body) =>
      send<Project>(`/api/projects/${part(project)}/devices/${part(id)}`, 'PUT', body),
    removeDevice: (project, id) =>
      send<void>(`/api/projects/${part(project)}/devices/${part(id)}`, 'DELETE'),
    checkDevice: (project, id) =>
      send<DeviceCheck>(`/api/projects/${part(project)}/devices/${part(id)}/check`, 'POST'),
    resetProjectStatus: (project) =>
      send<{ ok: boolean; cards: string[] }>(`/api/projects/${part(project)}/reset-status`, 'POST'),
    resetProjectChats: (project) =>
      send<{ ok: boolean; cards: string[] }>(`/api/projects/${part(project)}/reset-chats`, 'POST'),

    globalPrompts: () => get<PromptCatalog>('/api/prompts'),
    projectPrompts: (project) =>
      get<PromptCatalog>(`/api/projects/${part(project)}/prompts`),
    saveGlobalPrompt: (key, text) =>
      send<PromptSection>(`/api/prompts/${part(key)}`, 'PUT', { text }),
    resetGlobalPrompt: (key) =>
      send<PromptSection>(`/api/prompts/${part(key)}`, 'DELETE'),
    saveProjectPrompt: (project, key, text) =>
      send<PromptSection>(
        `/api/projects/${part(project)}/prompts/${part(key)}`,
        'PUT',
        { text },
      ),
    resetProjectPrompt: (project, key) =>
      send<PromptSection>(
        `/api/projects/${part(project)}/prompts/${part(key)}`,
        'DELETE',
      ),

    addCard: (project, body) => send<Card>(`/api/projects/${part(project)}/cards`, 'POST', body),
    updateCard: (project, card, patch) => send<Card>(`${cardPath(project, card)}`, 'PATCH', patch),
    removeCard: (project, card) => send<void>(cardPath(project, card), 'DELETE'),
    startCard: (project, card) => send<CardStatus>(`${cardPath(project, card)}/start`, 'POST'),
    stopCard: (project, card) => send<CardStatus>(`${cardPath(project, card)}/stop`, 'POST'),
    abortCard: (project, card) => send<CardStatus>(`${cardPath(project, card)}/abort`, 'POST'),
    newSession: (project, card) => send<CardStatus>(`${cardPath(project, card)}/new-session`, 'POST'),
    sendMessage: (project, card, text) => send<void>(`${cardPath(project, card)}/message`, 'POST', { text }),
    status: (project, card) => get<CardStatus>(`${cardPath(project, card)}/status`),
    events: (project, card, since, includeDeltas, limit) => {
      let path = `${cardPath(project, card)}/events?since=${encodeURIComponent(String(since))}`
      if (includeDeltas !== undefined) path += `&include_deltas=${includeDeltas}`
      if (limit !== undefined) path += `&limit=${encodeURIComponent(String(limit))}`
      return get<StoredEvent[]>(path)
    },

    cardFile: (project, card, name) => {
      return get<{ text: string }>(`${cardPath(project, card)}/files/${part(name)}`).then((answer) => answer.text)
    },
    setPrompt: (project, card, text) =>
      send<void>(`${cardPath(project, card)}/files/prompt`, 'PUT', { text }),
    systemPrompt: (project, card) =>
      get<{ text: string }>(`${cardPath(project, card)}/system-prompt`).then((answer) => answer.text),
    plan: (project, card) => get<Plan>(`${cardPath(project, card)}/plan`),
    scripts: (project, card) => get<Script[]>(`${cardPath(project, card)}/scripts`),
    models: (project, card) => get<ModelInfo[]>(`${cardPath(project, card)}/models`),
    setModel: (project, card, provider, id) =>
      send<void>(`${cardPath(project, card)}/model`, 'PUT', { provider, id }),
    setThinking: (project, card, thinking) =>
      send<void>(`${cardPath(project, card)}/thinking`, 'PUT', { thinking }),

    git: (project) => get<GitStatus>(`/api/projects/${part(project)}/git`),
    gitAction: (project, action) =>
      send<GitStatus>(`/api/projects/${part(project)}/git/${part(action)}`, 'POST'),
    gitCommit: (project, message) =>
      send<{ hash: string }>(`/api/projects/${part(project)}/git/commit`, 'POST', { message }).then(
        (answer) => answer.hash,
      ),

    connect: (onEvent, onStatus) => {
      const Socket = _options.WebSocket ?? (typeof WebSocket !== 'undefined' ? WebSocket : undefined)
      if (!Socket) return () => {}

      let stopped = false
      let socket: WebSocket | null = null
      let reconnect: ReturnType<typeof setTimeout> | null = null

      const scheduleReconnect = () => {
        if (stopped || reconnect !== null) return
        reconnect = setTimeout(() => {
          reconnect = null
          openSocket()
        }, 2000)
      }

      const openSocket = () => {
        if (stopped) return
        const url = `${wsBase()}/api/ws?token=${encodeURIComponent(_options.token)}`
        socket = new Socket(url)
        socket.onopen = () => {
          if (!stopped) onStatus(true)
        }
        socket.onmessage = (message) => {
          try {
            onEvent(JSON.parse(String(message.data)) as Envelope)
          } catch {
            // Ignore malformed live messages.
          }
        }
        socket.onclose = () => {
          if (stopped) return
          onStatus(false)
          scheduleReconnect()
        }
        socket.onerror = () => {
          if (stopped) return
          onStatus(false)
          scheduleReconnect()
        }
      }

      openSocket()
      return () => {
        if (stopped) return
        stopped = true
        if (reconnect !== null) {
          clearTimeout(reconnect)
          reconnect = null
        }
        socket?.close()
      }
    },
  }

  return api
}
