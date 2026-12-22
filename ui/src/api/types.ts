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
  replace_system_prompt: boolean
  created_by: string
  position?: CardPosition | null
  depends_on?: string[]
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
  | { type: 'user_message'; text: string }
  | { type: 'text_delta'; text: string }
  | { type: 'thinking_delta'; text: string }
  | { type: 'assistant_message'; text: string }
  | { type: 'tool_started'; call_id: string; name: string; args: unknown }
  | { type: 'tool_output'; call_id: string; text: string }
  | { type: 'tool_finished'; call_id: string; is_error: boolean; text: string; duration_ms: number | null }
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

export interface ProjectChatMessage {
  role: 'user' | 'assistant' | string
  text: string
  thinking?: string | null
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
