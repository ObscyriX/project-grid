import type { EngineStatus, NodeStatus } from '../api/types'

export type EngineAction = 'download' | 'remove' | 'reinstall'

function neutralText(value: string): string {
  return value
    .replace(/@earendil-works\/pi-coding-agent|pi-coding-agent|\bpi\b/gi, 'the engine')
    .replace(/\bthe engine\s+the engine\b/gi, 'the engine')
    .trim()
}

export function engineView(status: EngineStatus): {
  label: string
  message: string | null
  installedVersion: string | null
} {
  const labels = {
    missing: 'Not downloaded',
    installing: 'Downloading',
    ready: 'Ready',
    outdated: 'Update available',
    failed: 'Download failed',
  } as const

  let message: string | null = null
  if (status.state === 'missing') {
    message = 'The agent engine is not downloaded.'
  } else if (status.state === 'installing') {
    message = 'The agent engine is downloading.'
  } else if (status.state === 'ready') {
    message = status.installed_version
      ? `Agent engine ${status.installed_version} is ready.`
      : 'The agent engine is ready.'
  } else if (status.state === 'outdated') {
    message = `A newer agent engine version (${status.required_version}) is available.`
  } else {
    message = engineErrorText(status.error) ?? 'The agent engine download did not finish.'
  }

  return {
    label: labels[status.state],
    message,
    installedVersion: status.installed_version,
  }
}

export function engineNodeMessage(node: NodeStatus): string {
  if (node.ok) {
    return node.version
      ? `Node.js ${node.version} is available.`
      : 'Node.js is available.'
  }

  const detail = neutralText(node.error ?? '')
  if (detail) return /\bnode\.?js\b/i.test(detail) ? detail : `Node.js: ${detail}`
  return `Node.js ${node.minimum} or newer is required.`
}

export function engineActions(status: EngineStatus): EngineAction[] {
  if (status.state === 'installing') return []
  if (status.state === 'ready' || status.state === 'outdated') {
    return status.node.ok ? ['remove', 'reinstall'] : ['remove']
  }
  return status.node.ok ? ['download'] : []
}

export function engineErrorText(error: unknown): string | null {
  const raw =
    error instanceof Error
      ? error.message
      : typeof error === 'string'
        ? error
        : null
  if (!raw || !raw.trim()) return null
  return neutralText(raw) || null
}

export function shouldPollEngine(status: EngineStatus): boolean {
  return status.state === 'installing'
}
