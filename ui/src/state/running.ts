import type {
  RunningEngine,
  RunningRecent,
  RunningShell,
  RunningSnapshot,
} from '../api/types'

export type RunningEngineAction =
  | { kind: 'card'; project: string; card: string }
  | { kind: 'chat'; project: string; chat: string }

export function runningEngineAction(
  engine: Pick<RunningEngine, 'project_id' | 'card_id'>,
): RunningEngineAction {
  if (engine.card_id.startsWith('chat:')) {
    return {
      kind: 'chat',
      project: engine.project_id,
      chat: engine.card_id.slice('chat:'.length),
    }
  }
  return {
    kind: 'card',
    project: engine.project_id,
    card: engine.card_id,
  }
}

export type RunningViewState = RunningSnapshot & {
  loading: boolean
  stale: boolean
  last_sequence: Record<string, number>
  has_snapshot: boolean
}

type RunningEnvelope = {
  project: string
  card: string
  seq: number
  at_ms: number
  event: unknown
}

const OUTPUT_MAX_BYTES = 8 * 1024
const OUTPUT_MAX_LINES = 20
const COMMAND_MAX_BYTES = 4 * 1024
const RECENT_MAX = 100

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

function boundedUtf8(text: string, maxBytes: number): string {
  if (!text) return ''
  const encoder = new TextEncoder()
  if (encoder.encode(text).byteLength <= maxBytes) return text
  let output = ''
  let bytes = 0
  for (const char of text) {
    const size = encoder.encode(char).byteLength
    if (bytes + size > maxBytes) break
    output += char
    bytes += size
  }
  return output
}

export function boundedRunningOutput(text: string): string {
  if (!text) return ''
  const lines = text.split('\n')
  const lineBounded = lines.slice(-OUTPUT_MAX_LINES).join('\n')
  if (new TextEncoder().encode(lineBounded).byteLength <= OUTPUT_MAX_BYTES) {
    return lineBounded
  }

  const bytes = new TextEncoder().encode(lineBounded)
  const decoder = new TextDecoder()
  return decoder.decode(bytes.slice(-OUTPUT_MAX_BYTES)).replace(/^\uFFFD/, '')
}

function boundedCommand(text: string): string {
  return boundedUtf8(text, COMMAND_MAX_BYTES)
}

export function emptyRunningView(): RunningViewState {
  return {
    generated_ms: 0,
    shells: [],
    background: [],
    engines: [],
    recent: [],
    loading: false,
    stale: false,
    last_sequence: {},
    has_snapshot: false,
  }
}

export function applyRunningSnapshot(
  current: RunningViewState,
  snapshot: RunningSnapshot,
): RunningViewState {
  const recent = snapshot.recent
    .map((row) => ({
      ...row,
      command: boundedCommand(row.command),
      output_tail: boundedRunningOutput(row.output_tail),
    }))
    .sort((a, b) => b.finished_ms - a.finished_ms)
    .slice(0, RECENT_MAX)

  return {
    ...current,
    generated_ms: snapshot.generated_ms,
    shells: snapshot.shells.map((row) => ({
      ...row,
      command: boundedCommand(row.command),
      output_tail: boundedRunningOutput(row.output_tail),
    })),
    background: snapshot.background.map((row) => ({ ...row })),
    engines: snapshot.engines.map((row) => ({ ...row })),
    recent,
    loading: false,
    stale: false,
    has_snapshot: true,
  }
}

export function activeRunningCount(view: RunningViewState): number {
  return view.shells.length + view.background.length + view.engines.length
}

export function runningElapsed(startedMs: number, nowMs: number): number {
  return Math.max(0, nowMs - startedMs)
}

export type RunningFetchReason =
  | 'open'
  | 'retry'
  | 'after-stop'
  | 'poll'

export function runningFetchDecision({
  reason,
  hidden,
}: {
  reason: RunningFetchReason
  hidden: boolean
}): boolean {
  return reason !== 'poll' || !hidden
}

export type RunningSection = 'shells' | 'background' | 'engines' | 'recent'

export function runningSectionEmptyText(
  view: RunningViewState,
  section: RunningSection,
): string {
  if (!view.has_snapshot) return 'Loading Running snapshot…'
  if (section === 'shells') return 'No active shells.'
  if (section === 'background') return 'No tracked background processes.'
  if (section === 'engines') return 'No tracked engines.'
  return 'No finished commands.'
}

export type RunningRowKind = 'shell' | 'background' | 'engine'

export function runningRowKey(kind: RunningRowKind, rowId: string): string {
  return `${kind}:${rowId}`
}

export function pruneRunningRowErrors(
  errors: Record<string, string>,
  view: RunningViewState,
): Record<string, string> {
  const present = new Set<string>()
  for (const shell of view.shells) {
    present.add(runningRowKey('shell', shell.id))
  }
  for (const background of view.background) {
    present.add(runningRowKey('background', background.id))
  }
  for (const engine of view.engines) {
    present.add(runningRowKey('engine', engine.id))
  }

  let changed = false
  const next: Record<string, string> = {}
  for (const [key, message] of Object.entries(errors)) {
    if (present.has(key)) {
      next[key] = message
    } else {
      changed = true
    }
  }
  if (!changed && Object.keys(next).length === Object.keys(errors).length) {
    return errors
  }
  return next
}

function sequenceKey(project: string, card: string): string {
  return `${project}:${card}`
}

function findShell(view: RunningViewState, project: string, card: string, id: string): RunningShell | undefined {
  return view.shells.find((shell) =>
    shell.project_id === project &&
    shell.card_id === card &&
    shell.id === `ai:${project}:${card}:${id}`,
  )
}

function namesFromView(
  view: RunningViewState,
  project: string,
  card: string,
): { projectName: string; cardName: string } {
  const row =
    view.shells.find((item) => item.project_id === project && item.card_id === card) ??
    view.background.find((item) => item.project_id === project && item.card_id === card) ??
    view.engines.find((item) => item.project_id === project && item.card_id === card) ??
    view.recent.find((item) => item.project_id === project && item.card_id === card)
  return {
    projectName: row?.project_name ?? project,
    cardName: row?.card_name ?? card,
  }
}

function deviceFromView(
  view: RunningViewState,
  project: string,
  card: string,
): string {
  const row =
    view.shells.find((item) => item.project_id === project && item.card_id === card) ??
    view.recent.find((item) => item.project_id === project && item.card_id === card)
  return row?.device_id ?? ''
}

function newestRecent(recent: RunningRecent[]): RunningRecent[] {
  return recent
    .sort((a, b) => b.finished_ms - a.finished_ms)
    .slice(0, RECENT_MAX)
}

function commandFromArgs(args: unknown): string | null {
  if (!isRecord(args)) return null
  for (const key of ['command', 'cmd']) {
    const value = args[key]
    if (typeof value === 'string' && value.trim()) {
      return boundedCommand(value)
    }
  }
  return null
}

export function applyRunningEvent(
  current: RunningViewState,
  envelope: RunningEnvelope,
): RunningViewState {
  if (!isRecord(envelope.event)) return current
  const event = envelope.event
  const key = sequenceKey(envelope.project, envelope.card)
  const previousSequence = current.last_sequence[key] ?? 0
  if (envelope.seq <= previousSequence) return current

  if (event.type === 'tool_started') {
    if (typeof event.call_id !== 'string') return current
    const args = event.args
    const command = commandFromArgs(args)
    if (!command) return current
    const id = `ai:${envelope.project}:${envelope.card}:${event.call_id}`
    if (current.shells.some((shell) => shell.id === id)) return current
    const names = namesFromView(current, envelope.project, envelope.card)
    const deviceId = deviceFromView(current, envelope.project, envelope.card)
    const shell: RunningShell = {
      id,
      source: 'ai',
      project_id: envelope.project,
      project_name: names.projectName,
      card_id: envelope.card,
      card_name: names.cardName,
      device_id: deviceId,
      command,
      started_ms: envelope.at_ms,
      output_tail: '',
      state: 'running',
    }
    return {
      ...current,
      shells: [...current.shells, shell],
      last_sequence: { ...current.last_sequence, [key]: envelope.seq },
    }
  }

  if (event.type === 'tool_output') {
    if (typeof event.call_id !== 'string' || typeof event.text !== 'string') return current
    const text = event.text
    const shell = findShell(current, envelope.project, envelope.card, event.call_id)
    if (!shell) return current
    const shells = current.shells.map((row) =>
      row === shell
        ? { ...row, output_tail: boundedRunningOutput(text) }
        : row,
    )
    return {
      ...current,
      shells,
      last_sequence: { ...current.last_sequence, [key]: envelope.seq },
    }
  }

  if (event.type === 'tool_finished') {
    if (typeof event.call_id !== 'string') return current
    const shell = findShell(current, envelope.project, envelope.card, event.call_id)
    if (!shell) return current
    const finishedMs = envelope.at_ms
    const duration =
      typeof event.duration_ms === 'number'
        ? event.duration_ms
        : Math.max(0, finishedMs - shell.started_ms)
    const recent: RunningRecent = {
      id: shell.id,
      source: 'ai',
      result: event.is_error === true ? 'error' : 'success',
      project_id: shell.project_id,
      project_name: shell.project_name,
      card_id: shell.card_id,
      card_name: shell.card_name,
      device_id: shell.device_id,
      command: shell.command,
      started_ms: shell.started_ms,
      finished_ms: finishedMs,
      duration_ms: duration,
      output_tail: boundedRunningOutput(
        typeof event.text === 'string' ? event.text : shell.output_tail,
      ),
    }
    return {
      ...current,
      shells: current.shells.filter((row) => row !== shell),
      recent: newestRecent([recent, ...current.recent]),
      last_sequence: { ...current.last_sequence, [key]: envelope.seq },
    }
  }

  if (event.type === 'run_settled' && event.aborted === true) {
    const matching = current.shells.filter((shell) =>
      shell.project_id === envelope.project &&
      shell.card_id === envelope.card &&
      shell.source === 'ai',
    )
    if (matching.length === 0) return current
    const stopped: RunningRecent[] = matching.map((shell) => ({
      id: shell.id,
      source: 'ai',
      result: 'stopped',
      project_id: shell.project_id,
      project_name: shell.project_name,
      card_id: shell.card_id,
      card_name: shell.card_name,
      device_id: shell.device_id,
      command: shell.command,
      started_ms: shell.started_ms,
      finished_ms: envelope.at_ms,
      duration_ms: Math.max(0, envelope.at_ms - shell.started_ms),
      output_tail: boundedRunningOutput(shell.output_tail),
    }))
    return {
      ...current,
      shells: current.shells.filter((shell) => !matching.includes(shell)),
      recent: newestRecent([...stopped, ...current.recent]),
      last_sequence: { ...current.last_sequence, [key]: envelope.seq },
    }
  }

  if (event.type === 'runner_output') {
    if (typeof event.task_id !== 'string' || typeof event.text !== 'string') return current
    const text = event.text
    const id = `runner:${envelope.project}:${envelope.card}:${event.task_id}`
    const shell = current.shells.find((row) => row.id === id)
    if (!shell) return current
    const shells = current.shells.map((row) =>
      row === shell
        ? {
            ...row,
            output_tail: boundedRunningOutput(row.output_tail + text),
          }
        : row,
    )
    return {
      ...current,
      shells,
      last_sequence: { ...current.last_sequence, [key]: envelope.seq },
    }
  }

  if (event.type === 'runner_finished') {
    if (typeof event.task_id !== 'string') return current
    const id = `runner:${envelope.project}:${envelope.card}:${event.task_id}`
    const shell = current.shells.find((row) => row.id === id)
    if (!shell) return current
    const duration =
      typeof event.duration_ms === 'number'
        ? event.duration_ms
        : Math.max(0, envelope.at_ms - shell.started_ms)
    let result: RunningRecent['result'] = 'error'
    if (event.stopped === true) {
      result = 'stopped'
    } else if (event.exit_code === 0 && event.timed_out !== true) {
      result = 'success'
    }
    const recent: RunningRecent = {
      id: shell.id,
      source: 'runner',
      result,
      project_id: shell.project_id,
      project_name: shell.project_name,
      card_id: shell.card_id,
      card_name: shell.card_name,
      device_id: shell.device_id,
      command: shell.command,
      started_ms: shell.started_ms,
      finished_ms: envelope.at_ms,
      duration_ms: duration,
      output_tail: boundedRunningOutput(
        typeof event.output_tail === 'string' ? event.output_tail : shell.output_tail,
      ),
    }
    return {
      ...current,
      shells: current.shells.filter((row) => row !== shell),
      recent: newestRecent([recent, ...current.recent]),
      last_sequence: { ...current.last_sequence, [key]: envelope.seq },
    }
  }

  return current
}
