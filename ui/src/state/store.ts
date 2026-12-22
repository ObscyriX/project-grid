import { create } from 'zustand'

import type { Api } from '../api/client'
import type { CardStatus, Envelope, ProjectDetail, ProjectSummary } from '../api/types'
import { applyEvent, applyEvents, emptyCardView, type CardView } from './events'
import { createModelPrefs, type ModelPrefs, type PrefsStorage } from './modelPrefs'

/** All the page's data. Views read it with `useApp(selector)` and call its actions. */
export interface AppState {
  api: Api | null
  /** True once the first project list has loaded. */
  ready: boolean
  /** Why the server could not be reached, when it could not. */
  error: string | null
  /** Whether the live event stream is connected. */
  connected: boolean
  projects: ProjectSummary[]
  /** The open project, or null. */
  openId: string | null
  detail: ProjectDetail | null
  /** One view per card of the open project, by card ID. */
  views: Record<string, CardView>
  /** The card shown expanded, or null. */
  expanded: string | null
  /** This browser's model picker favourites, recents and failures. */
  modelPrefs: ModelPrefs

  /** Keeps the API, loads the project list, opens the project last open (or the first) and connects the live stream. */
  init(api: Api): Promise<void>
  refreshProjects(): Promise<void>
  /** Loads a project's detail and every card's events from the start, and remembers it as last open. */
  openProject(id: string): Promise<void>
  /** Reloads the open project's detail and the project list, keeping the card views. */
  refreshDetail(): Promise<void>
  /** Folds one live event in. Public so tests can call it. */
  handleEvent(event: Envelope): void
  expand(card: string | null): void
}

export const useApp = create<AppState>()((set, get) => {
  let stopStream: (() => void) | null = null
  let loadingProjectId: string | null = null
  let reloadTimer: ReturnType<typeof setTimeout> | null = null
  let lastReloadAt = 0
  let pendingDetailReload = false
  let pendingProjectsReload = false
  const liveBuffer = new Map<string, Envelope[]>()
  const fullLoadedCards = new Set<string>()
  let prefsStorage: PrefsStorage
  if (typeof window !== 'undefined') {
    try {
      prefsStorage = window.localStorage
    } catch {
      prefsStorage = {
        getItem: () => null,
        setItem: () => {},
      }
    }
  } else {
    prefsStorage = {
      getItem: () => null,
      setItem: () => {},
    }
  }
  const modelPrefs = createModelPrefs(prefsStorage)

  function bufferKey(project: string, card: string): string {
    return `${project}:${card}`
  }

  function readError(error: unknown): string {
    return error instanceof Error ? error.message : String(error)
  }

  function readStorage(key: string): string | null {
    if (typeof window === 'undefined') return null
    try {
      return window.localStorage.getItem(key)
    } catch {
      return null
    }
  }

  function writeStorage(key: string, value: string): void {
    if (typeof window === 'undefined') return
    try {
      window.localStorage.setItem(key, value)
    } catch {
      // Storage can be unavailable in private or restricted browser contexts.
    }
  }

  function removeStorage(key: string): void {
    if (typeof window === 'undefined') return
    try {
      window.localStorage.removeItem(key)
    } catch {
      // Storage can be unavailable in private or restricted browser contexts.
    }
  }

  function cardIds(detail: ProjectDetail): string[] {
    const ids = new Set<string>()
    for (const card of detail.project.cards) ids.add(card.id)
    for (const id of Object.keys(detail.status)) ids.add(id)
    return [...ids]
  }

  function statusView(status: CardStatus | undefined, events: CardView): CardView {
    if (!status) return events
    return {
      ...events,
      state: status.state,
      detail: status.detail,
      running: status.state === 'running',
      cost: status.cost,
      input_tokens: status.input_tokens,
      output_tokens: status.output_tokens,
    }
  }

  async function refreshProjects(): Promise<void> {
    const api = get().api
    if (!api) return
    try {
      const projects = await api.projects()
      const openId = get().openId
      if (openId && !projects.some((project) => project.id === openId)) {
        removeStorage('aic.lastProject')
        set({ projects, ready: true, error: null, openId: null, detail: null, views: {}, expanded: null })
      } else {
        set({ projects, ready: true, error: null })
      }
    } catch (error) {
      set({ error: readError(error) })
    }
  }

  async function openProject(id: string): Promise<void> {
    const api = get().api
    if (!api) return

    loadingProjectId = id
    fullLoadedCards.clear()
    try {
      const detail = await api.project(id)
      const ids = cardIds(detail)
      const entries = await Promise.all(
        ids.map(async (card) => ({
          card,
          events: await api.events(id, card, 0, false, 100),
        })),
      )

      const views: Record<string, CardView> = {}
      for (const entry of entries) {
        let view = statusView(detail.status[entry.card], applyEvents(emptyCardView(), entry.events))
        const buffered = liveBuffer.get(bufferKey(id, entry.card)) ?? []
        for (const envelope of buffered) {
          view = applyEvent(view, {
            seq: envelope.seq,
            at_ms: envelope.at_ms,
            event: envelope.event,
          })
        }
        views[entry.card] = view
      }

      for (const [key, envelopes] of liveBuffer) {
        if (!key.startsWith(`${id}:`) || envelopes.length === 0) continue
        const card = key.slice(id.length + 1)
        if (!(card in views)) {
          let view = statusView(detail.status[card], emptyCardView())
          for (const envelope of envelopes) {
            view = applyEvent(view, {
              seq: envelope.seq,
              at_ms: envelope.at_ms,
              event: envelope.event,
            })
          }
          views[card] = view
        }
      }

      for (const key of [...liveBuffer.keys()]) {
        if (key.startsWith(`${id}:`)) liveBuffer.delete(key)
      }

      writeStorage('aic.lastProject', id)
      loadingProjectId = null
      set({
        openId: id,
        detail,
        views,
        expanded: null,
        ready: true,
        error: null,
      })
    } catch (error) {
      loadingProjectId = null
      for (const key of [...liveBuffer.keys()]) {
        if (key.startsWith(`${id}:`)) liveBuffer.delete(key)
      }
      set({ error: readError(error) })
    }
  }

  async function refreshDetail(): Promise<void> {
    const state = get()
    if (!state.openId) {
      await refreshProjects()
      return
    }
    const api = state.api
    if (!api) return

    try {
      const [detail, projects] = await Promise.all([api.project(state.openId), api.projects()])
      const currentState = get()
      const missing = cardIds(detail).filter((card) => !(card in currentState.views))
      const additions: Record<string, CardView> = {}
      if (missing.length > 0) {
        const entries = await Promise.all(
          missing.map(async (card) => ({
            card,
            events: await api.events(state.openId as string, card, 0),
          })),
        )
        for (const entry of entries) {
          let view = statusView(detail.status[entry.card], applyEvents(emptyCardView(), entry.events))
          const buffered = liveBuffer.get(bufferKey(state.openId as string, entry.card)) ?? []
          for (const envelope of buffered) {
            view = applyEvent(view, {
              seq: envelope.seq,
              at_ms: envelope.at_ms,
              event: envelope.event,
            })
          }
          additions[entry.card] = view
          liveBuffer.delete(bufferKey(state.openId as string, entry.card))
        }
      }

      const latest = get()
      const views = { ...latest.views, ...additions }
      const expanded =
        latest.expanded &&
        detail.project.cards.some((card) => card.id === latest.expanded)
          ? latest.expanded
          : null
      if (missing.length > 0) {
        set({
          detail,
          projects,
          views,
          expanded,
          ready: true,
          error: null,
        })
      } else {
        set({ detail, projects, expanded, ready: true, error: null })
      }
    } catch (error) {
      set({ error: readError(error) })
    }
  }

  function runScheduledReload(): void {
    reloadTimer = null
    const detail = pendingDetailReload
    const projects = pendingProjectsReload
    pendingDetailReload = false
    pendingProjectsReload = false
    lastReloadAt = Date.now()

    if (detail) void refreshDetail()
    else if (projects) void refreshProjects()
  }

  function scheduleReload(detail: boolean, projects: boolean): void {
    pendingDetailReload ||= detail
    pendingProjectsReload ||= projects
    if (reloadTimer !== null) return

    const elapsed = lastReloadAt === 0 ? 300 : Date.now() - lastReloadAt
    if (elapsed >= 300) {
      runScheduledReload()
    } else {
      reloadTimer = setTimeout(runScheduledReload, 300 - elapsed)
    }
  }

  async function catchUpAfterReconnect(): Promise<void> {
    const state = get()
    if (!state.openId || !state.detail || !state.api) return
    const openId = state.openId
    const api = state.api
    try {
      const entries = await Promise.all(
        cardIds(state.detail).map(async (card) => ({
          card,
          events: await api.events(openId, card, state.views[card]?.seq ?? 0),
        })),
      )
      let views = { ...get().views }
      for (const entry of entries) {
        const current = views[entry.card] ?? emptyCardView()
        views = {
          ...views,
          [entry.card]: applyEvents(current, entry.events),
        }
      }
      set({ views })
    } catch (error) {
      set({ error: readError(error) })
    }
  }

  function handleEvent(event: Envelope): void {
    if (loadingProjectId === event.project) {
      const key = bufferKey(event.project, event.card)
      const existing = liveBuffer.get(key) ?? []
      liveBuffer.set(key, [...existing, event])
    }

    const state = get()
    if (event.project === state.openId && state.detail) {
      const card = state.detail.project.cards.find((item) => item.id === event.card)
      if (card?.model) {
        if (event.event.type === 'model_error') {
          modelPrefs.noteFailed(card.model, event.event.text, event.at_ms)
        } else if (event.event.type === 'assistant_message') {
          modelPrefs.clearFailed(card.model)
        }
      }
    }
    if (loadingProjectId === event.project && event.project !== state.openId) return
    if (event.project !== state.openId) {
      const reloadType = event.event.type
      scheduleReload(false, true)
      if (reloadType === 'state' || reloadType === 'run_settled' || reloadType === 'exited' || reloadType === 'assignment') {
        void reloadType
      }
      return
    }

    const current = state.views[event.card]
    if (!current) {
      const key = bufferKey(event.project, event.card)
      const existing = liveBuffer.get(key) ?? []
      liveBuffer.set(key, [...existing, event])
      const reloadDetail = true
      const reloadProjects =
        event.event.type === 'state' ||
        event.event.type === 'run_settled' ||
        event.event.type === 'exited' ||
        event.event.type === 'assignment'
      scheduleReload(reloadDetail, reloadProjects)
      return
    }

    const next = applyEvent(current, {
      seq: event.seq,
      at_ms: event.at_ms,
      event: event.event,
    })
    set({ views: { ...state.views, [event.card]: next } })

    const reloadBoth =
      event.event.type === 'state' ||
      event.event.type === 'run_settled' ||
      event.event.type === 'exited' ||
      event.event.type === 'assignment'
    if (reloadBoth) scheduleReload(true, true)
  }

  let streamDropped = false

  return {
    api: null,
    ready: false,
    error: null,
    connected: false,
    projects: [],
    openId: null,
    detail: null,
    views: {},
    expanded: null,
    modelPrefs,

    init: async (api) => {
      stopStream?.()
      stopStream = null
      streamDropped = false
      set({ api })

      await refreshProjects()
      const state = get()
      if (state.projects.length === 0) {
        set({ openId: null, detail: null, views: {}, expanded: null })
        removeStorage('aic.lastProject')
      } else {
        const remembered = readStorage('aic.lastProject')
        const rememberedExists = remembered
          ? state.projects.some((project) => project.id === remembered)
          : false
        const selected = rememberedExists
          ? remembered as string
          : state.projects[0].id
        await openProject(selected)
        if (get().openId !== selected) {
          await openProject(state.projects[0].id)
        }
      }

      stopStream = api.connect(
        (event) => handleEvent(event),
        (connected) => {
          set({ connected })
          if (!connected) {
            streamDropped = true
            return
          }
          if (streamDropped) {
            streamDropped = false
            void catchUpAfterReconnect()
          }
        },
      )
    },
    refreshProjects,
    openProject,
    refreshDetail,
    handleEvent,
    expand: (card) => {
      set({ expanded: card })
      if (!card) return
      const state = get()
      const api = state.api
      const projectId = state.openId
      if (!api || !projectId) return
      const key = bufferKey(projectId, card)
      if (fullLoadedCards.has(key)) return
      fullLoadedCards.add(key)
      void api
        .events(projectId, card, 0, true)
        .then(async (events) => {
          let view = applyEvents(emptyCardView(), events)
          const latestBeforeTail = get()
          if (latestBeforeTail.openId !== projectId) return
          const current = latestBeforeTail.views[card]
          if (current && current.seq > view.seq) {
            const tail = await api.events(projectId, card, view.seq, true)
            view = applyEvents(view, tail)
          }
          const latest = get()
          if (latest.openId !== projectId) return
          const status = latest.detail?.status[card]
          const next = statusView(status, view)
          set({
            views: {
              ...latest.views,
              [card]: next,
            },
          })
        })
        .catch(() => {
          fullLoadedCards.delete(key)
        })
    },
  }
})
