// The shapes the server sends and accepts. See context/flows/server-api.md.

export type CardState = 'stopped' | 'idle' | 'running' | 'failed'

export interface Limits {
  max_cards: number
  max_running: number
}

export interface Device {
  id: string
  host: string
  os: string
  engine_command?: string[] | null
}

export interface CardPosition {
  x: number
  y: number
}

export interface Card {
  id: string
  name: string
  engine: string
  device: string
  working_dir: string | null
  model: string | null
  tools: string[] | null
  thinking: string | null
  parent: string | null
  created_by: string
  position?: CardPosition | null
  depends_on?: string[]
}

export type PromptSectionKey =
  | 'ask_first'
  | 'memory'
  | 'notes'
  | 'scripts'
  | 'user_chat'
  | 'tools'
  | 'safety'
  | 'worker_limits'
  | 'handoff'
  | 'devices'
  | 'new_cards'
  | 'user_chat_actions'

export type PromptSource = 'default' | 'global' | 'project'

export interface PromptSection {
  key: PromptSectionKey
  title: string
  help: string
  editable: boolean
  placeholders: string[]
  default_text: string
  global_text: string | null
  project_text: string | null
  source: PromptSource
  text: string
}

export interface PromptCatalog {
  sections: PromptSection[]
}

export interface Project {
  id: string
  name: string
  group: string | null
  working_dir: string | null
  media_dir?: string | null
  remote: string | null
  lead_can_add_cards: boolean
  limits: Limits
  devices: Device[]
  cards: Card[]
}

export interface CardSummary {
  id: string
  name: string
  parent: string | null
  model: string | null
  state: CardState
}

export interface ProjectSummary {
  id: string
  name: string
  group: string | null
  running: boolean
  cards: CardSummary[]
}

export interface RunningTool {
  call_id: string
  name: string
  args: unknown
  started_ms: number
}

export type RunningSource = 'ai' | 'runner'
export type RunningResult = 'success' | 'error' | 'stopped'

export interface RunningShell {
  id: string
  source: RunningSource
  project_id: string
  project_name: string
  card_id: string
  card_name: string
  device_id: string
  command: string
  started_ms: number
  output_tail: string
  state: string
}

export interface RunningBackground {
  id: string
  name: string
  pid: number
  child_count: number
  cpu_percent: number | null
  memory_bytes: number | null
  started_ms: number
  project_id: string
  project_name: string
  card_id: string
  card_name: string
}

export interface RunningEngine {
  id: string
  state: string
  pid: number
  tracking: boolean
  cpu_percent: number | null
  memory_bytes: number | null
  started_ms: number
  project_id: string
  project_name: string
  card_id: string
  card_name: string
}

export interface RunningRecent {
  id: string
  source: RunningSource
  result: RunningResult
  project_id: string
  project_name: string
  card_id: string
  card_name: string
  device_id: string
  command: string
  started_ms: number
  finished_ms: number
  duration_ms: number
  output_tail: string
}

export interface RunningSnapshot {
  generated_ms: number
  shells: RunningShell[]
  background: RunningBackground[]
  engines: RunningEngine[]
  recent: RunningRecent[]
}

export interface CardStatus {
  state: CardState
  action: string | null
  cost: number
  input_tokens: number
  output_tokens: number
  tokens_per_sec?: number
  running_tools: RunningTool[]
  last_reply: string | null
  last_seq: number
  detail: string | null
  /** What the provider said when the model call of the last run failed; null once the next run starts. */
  last_error: string | null
}

export type AssignmentStatus = 'sent' | 'reported' | 'failed'

export interface Assignment {
  id: number
  project: string
  lead: string
  worker: string
  task: string
  status: AssignmentStatus
  created_ms: number
  finished_ms: number | null
}

export interface ProjectDetail {
  project: Project
  status: Record<string, CardStatus>
  assignments: Assignment[]
}

export type PlanItemState = 'todo' | 'doing' | 'done'

export interface PlanItem {
  text: string
  state: PlanItemState
}

export interface Plan {
  text: string
  items: PlanItem[]
}

export interface Script {
  name: string
  description: string
  path: string
  shared: boolean
}

export interface ModelInfo {
  provider: string
  id: string
  name: string
}

export interface ChangedFile {
  path: string
  state: string
}

export interface GitStatus {
  available: boolean
  is_repo: boolean
  branch: string | null
  remote: string | null
  changed: ChangedFile[]
  ahead: number | null
  behind: number | null
}

export interface FolderListing {
  path: string
  parent: string | null
  dirs: string[]
}

/** One event in a card's log: the agent's own events plus the three the runtime adds. */
export type AgentEvent =
  | { type: 'run_started' }
  | { type: 'group_changed'; group: TaskGroup }
  | { type: 'groups_changed'; groups: TaskGroup[] }
  | { type: 'tasks_changed'; tasks: Task[]; task_id?: string }
  | { type: 'question_changed'; question: unknown; task_id?: string | null }
  | { type: 'user_message'; text: string }
  | { type: 'text_delta'; text: string }
  | { type: 'thinking_delta'; text: string }
  | { type: 'assistant_message'; text: string }
  | { type: 'tool_started'; call_id: string; name: string; args: unknown }
  | { type: 'tool_output'; call_id: string; text: string }
  | { type: 'tool_finished'; call_id: string; is_error: boolean; text: string; duration_ms: number | null }
  | { type: 'runner_output'; source: 'runner'; task_id: string; stream?: string; text: string }
  | { type: 'runner_finished'; source: 'runner'; task_id: string; exit_code: number | null; timed_out: boolean; stopped: boolean; duration_ms: number | null; output_tail: string }
  | { type: 'usage'; input_tokens: number; output_tokens: number; cost: number }
  | { type: 'run_settled'; aborted: boolean }
  | { type: 'notice'; text: string }
  | { type: 'model_error'; text: string }
  | { type: 'exited'; code: number | null; detail: string }
  | { type: 'state'; state: CardState; detail?: string | null }
  | { type: 'plan'; text: string; items: PlanItem[] }
  | { type: 'assignment'; id: number; lead: string; worker: string; task: string; status: AssignmentStatus }
  | { type: 'session_reset' }

export interface StoredEvent {
  seq: number
  at_ms: number
  event: AgentEvent
}

export interface Envelope extends StoredEvent {
  project: string
  card: string
}

export type TaskState =
  | 'blocked'
  | 'ready'
  | 'running'
  | 'waiting_answer'
  | 'done'
  | 'failed'
  | 'skipped'

export type TaskKind = 'ai' | 'command'
export type TaskSource = 'page' | 'cli' | 'ai'

export interface TaskCommand {
  line: string | null
  script: string | null
  working_dir: string | null
  timeout_seconds: number | null
}

export interface Task {
  id: string
  group_id: string
  title: string
  details: string
  kind: TaskKind
  target: string | null
  state: TaskState
  depends_on: string[]
  related: string[]
  order: number
  created_at_ms: number
  updated_at_ms: number
  started_at_ms: number | null
  answered_at_ms: number | null
  finished_at_ms: number | null
  result: string | null
  error: string | null
  session_id: string
  card_id: string | null
  attempt_no: number
  source: TaskSource
  source_lead_id: string | null
  command: TaskCommand | null
  waiting_detail: string | null
}

export interface TaskProgress {
  done: number
  skipped: number
  total: number
}

export interface TaskGroup {
  id: string
  name: string
  order: number
  archive_after_hours: number
  created_at_ms: number
  updated_at_ms: number
  archived_at_ms: number | null
  restored_at_ms: number | null
  progress: TaskProgress
  tasks: Task[]
}

export interface CreateTaskGroupBody {
  name: string
  archive_after_hours?: number
}

export interface CreateTaskBody {
  group_id: string
  title: string
  details: string
  kind: TaskKind
  target?: string | null
  depends_on?: string[]
  related?: string[]
  order?: number
  command?: TaskCommand | null
  sequence?: boolean
  source: TaskSource
  source_lead_id?: string | null
  session_id?: string | null
}

export interface EditTaskBody {
  title?: string
  details?: string
  target?: string | null
  depends_on?: string[]
  related?: string[]
  order?: number
  command?: TaskCommand | null
}

/** What checking a device found: whether the engine answered there, and what it said. */
export interface DeviceCheck {
  ok: boolean
  engine: string | null
  error: string | null
}

/** Whether other devices on the network can reach the server, and the addresses to open. */
export interface ServerInfo {
  lan: boolean
  port: number
  local_url: string
  /** Addresses for other devices, without the token. Empty while network access is off. */
  lan_urls: string[]
}

/** One snapshot of the machine's resource use, from `GET /api/system/resources`. */
export interface SystemResources {
  cpu_percent: number
  ram_used_bytes: number
  ram_total_bytes: number
  disk_used_bytes: number
  disk_total_bytes: number
  net_rx_bytes_per_sec: number
  net_tx_bytes_per_sec: number
}

export type CardFileName = 'prompt' | 'notes' | 'notes-detail' | 'plan'

export type ApprovalMode = 'auto' | 'assisted' | 'manual'
export type ApprovalRisk = 'low' | 'high'

export interface PendingApproval {
  id: number
  project: string
  card: string
  action: string
  pattern: string
  risk: ApprovalRisk
  preview: string | null
  created_ms: number
}

export interface ApprovalsResponse {
  mode: ApprovalMode
  items: PendingApproval[]
}

export type ApprovalDecisionBody =
  | { decision: 'allow' }
  | { decision: 'allow_similar' }
  | { decision: 'reject'; reason?: string }

export type MediaKind = 'image' | 'audio' | 'video' | 'pdf' | 'html' | 'text'

export interface MediaItem {
  name: string
  path: string
  kind: MediaKind
  size_bytes: number
}

export interface MediaListing {
  dir: string
  items: MediaItem[]
}

export interface AttachmentInfo {
  name: string
  path: string
  mime: string
  size_bytes: number
}

export interface NodeStatus {
  ok: boolean
  version: string | null
  minimum: string
  error: string | null
}

export interface EngineStatus {
  state: 'missing' | 'installing' | 'ready' | 'outdated' | 'failed'
  required_version: string
  installed_version: string | null
  node: NodeStatus
  error: string | null
}

export interface ProviderStatus {
  kind?: 'builtin' | 'gateway'
  id: string
  name: string
  address?: string | null
  signed_in: boolean
  model_count?: number | null
}

export type ProjectChatOutcome = 'completed' | 'failed' | 'timed_out' | 'stopped'

export interface ProjectChatMessage {
  role: 'user' | 'assistant' | string
  text: string
  thinking?: string | null
  outcome?: ProjectChatOutcome
  at_ms: number
}

export interface ProjectChat {
  id: string
  title: string
  model?: string | null
  thinking?: string | null
  created_ms: number
  updated_ms: number
  messages: ProjectChatMessage[]
}

export interface ProjectChatSummary {
  id: string
  title: string
  model?: string | null
  thinking?: string | null
  created_ms: number
  updated_ms: number
  message_count: number
}
