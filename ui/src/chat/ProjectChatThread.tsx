import { createContext, useContext, useMemo, type PropsWithChildren } from 'react'
import {
  ActionBarPrimitive,
  AssistantRuntimeProvider,
  MessagePrimitive,
  groupPartByType,
  useAuiState,
  useExternalStoreRuntime,
  type ExternalStoreAdapter,
  type ThreadMessageLike,
} from '@assistant-ui/react'
import { Check, Copy, Loader2, RefreshCw, Square } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { TooltipIconButton } from '@/components/assistant-ui/elements/tooltip-icon-button'
import { MarkdownText } from '@/components/assistant-ui/elements/markdown-text'
import {
  Reasoning,
  ReasoningContent,
  ReasoningRoot,
  ReasoningText,
  ReasoningTrigger,
} from '@/components/assistant-ui/elements/reasoning.aui'
import { Thread } from '@/components/assistant-ui/elements/thread.aui'

import type { ProjectChatMessage, ProjectChatOutcome } from '../api/types'
import {
  EMPTY_STATE_COPY,
  QUICK_PROMPTS,
  type ProjectChatStreamView,
} from '../state/projectChat'
import { formatElapsed } from '../state/elapsed'
import { formatTokensPerSec } from '../state/format'

type ThreadProps = {
  messages: ProjectChatMessage[]
  pendingUserText: string | null
  stream: ProjectChatStreamView
  sending: boolean
  stopping: boolean
  elapsedText: string
  speedText: string
  messageStats: Record<string, { rate: number; elapsedMs: number }>
  errors: string[]
  hasEarlier: boolean
  loadingEarlier: boolean
  retryAvailable: boolean
  onEarlier: () => void
  onPrompt: (text: string) => void
  onRetry: () => void
  onStop: () => void
}

type RowMetadata = {
  kind: 'user' | 'assistant' | 'terminal' | 'notice'
  timestamp?: number
  outcome?: ProjectChatOutcome
  live?: boolean
  elapsedText?: string
  speedText?: string
  retryable?: boolean
}

type RowActions = {
  sending: boolean
  stopping: boolean
  onRetry: () => void
  onStop: () => void
}

const RowActionsContext = createContext<RowActions>({
  sending: false,
  stopping: false,
  onRetry: () => undefined,
  onStop: () => undefined,
})

const ThreadInfoContext = createContext<{
  errors: string[]
  hasEarlier: boolean
  loadingEarlier: boolean
  onEarlier: () => void
  onPrompt: (text: string) => void
}>({
  errors: [],
  hasEarlier: false,
  loadingEarlier: false,
  onEarlier: () => undefined,
  onPrompt: () => undefined,
})

const textPart = (text: string) => ({ type: 'text' as const, text })
const reasoningPart = (text: string) => ({ type: 'reasoning' as const, text })

function formatTime(atMs?: number): string {
  if (!atMs) return ''
  try {
    return new Date(atMs).toLocaleTimeString([], {
      hour: '2-digit',
      minute: '2-digit',
    })
  } catch {
    return ''
  }
}

function outcomeLabel(outcome?: ProjectChatOutcome): string {
  if (outcome === 'failed') return 'Failed'
  if (outcome === 'timed_out') return 'Timed out'
  if (outcome === 'stopped') return 'Stopped'
  return ''
}

function terminalText(outcome: ProjectChatOutcome, error: string | null): string {
  if (error) return error
  if (outcome === 'stopped') return 'The turn was stopped.'
  if (outcome === 'timed_out') return 'The turn timed out.'
  return 'The turn failed.'
}

function threadMessages({
  messages,
  pendingUserText,
  stream,
  sending,
  elapsedText,
  speedText,
  messageStats,
  retryAvailable,
}: ThreadProps): ThreadMessageLike[] {
  const result: ThreadMessageLike[] = messages.map((message, index) => {
    const metadata: RowMetadata = {
      kind: message.role === 'user' ? 'user' : 'assistant',
      timestamp: message.at_ms,
      ...(message.outcome && { outcome: message.outcome }),
      ...(index === messages.length - 1 &&
        retryAvailable &&
        (message.outcome === 'failed' || message.outcome === 'timed_out') && {
          retryable: true,
        }),
      ...((messageStats[`${message.at_ms}-${index}`]) && {
        elapsedText: formatElapsed(messageStats[`${message.at_ms}-${index}`].elapsedMs),
        speedText: formatTokensPerSec(messageStats[`${message.at_ms}-${index}`].rate),
      }),
    }
    return {
      id: `saved-${message.at_ms}-${index}`,
      role: message.role === 'user' ? 'system' : 'assistant',
      content: [
        ...(message.role === 'assistant' && message.thinking
          ? [reasoningPart(message.thinking)]
          : []),
        textPart(message.text),
      ],
      metadata: { custom: metadata },
    }
  })

  if (pendingUserText) {
    result.push({
      id: 'pending-user',
      role: 'system',
      content: [textPart(pendingUserText)],
      metadata: { custom: { kind: 'user', live: true } satisfies RowMetadata },
    })
  }

  if (sending) {
    const content = [
      ...(stream.thinking ? [reasoningPart(stream.thinking)] : []),
      textPart(stream.text),
    ]
    result.push({
      id: 'live-assistant',
      role: 'assistant',
      content,
      status: { type: 'running' },
      metadata: {
        custom: {
          kind: 'assistant',
          live: true,
          elapsedText,
          speedText,
        } satisfies RowMetadata,
      },
    })
  } else if (stream.terminal && stream.outcome) {
    const latestSaved = messages[messages.length - 1]
    const savedTerminal =
      latestSaved?.role === 'assistant' && latestSaved.outcome === stream.outcome
    if (!savedTerminal && stream.outcome !== 'completed') {
      result.push({
        id: 'stream-terminal',
        role: 'system',
        content: [textPart(terminalText(stream.outcome, stream.error))],
        metadata: {
          custom: {
            kind: 'terminal',
            outcome: stream.outcome,
            ...(retryAvailable &&
              (stream.outcome === 'failed' || stream.outcome === 'timed_out') && {
                retryable: true,
              }),
          } satisfies RowMetadata,
        },
      })
    }
  }

  return result
}

const groupBy = groupPartByType({
  reasoning: ['group-reasoning'],
})

function MessageHeader() {
  const custom = useAuiState(
    (state) => state.message.metadata.custom as RowMetadata | undefined,
  )
  const label =
    custom?.kind === 'user'
      ? 'You'
      : custom?.kind === 'terminal'
        ? outcomeLabel(custom.outcome) || 'Turn'
        : 'Assistant'
  const outcome = outcomeLabel(custom?.outcome)
  const timestamp = formatTime(custom?.timestamp)

  return (
    <div className="mb-1.5 flex min-w-0 flex-wrap items-center gap-1.5 text-[10px] font-medium uppercase tracking-wide text-muted-foreground">
      <span>{label}</span>
      {timestamp && <span className="font-normal normal-case">{timestamp}</span>}
      {custom?.kind === 'assistant' && outcome && (
        <span className="text-destructive normal-case">{outcome}</span>
      )}
      {custom?.elapsedText && (
        <span className="font-normal normal-case tabular-nums">
          · {custom.elapsedText}
          {custom.speedText ? ` · ${custom.speedText}` : ''}
        </span>
      )}
    </div>
  )
}

function MessageParts() {
  return (
    <MessagePrimitive.GroupedParts groupBy={groupBy}>
      {({ part, children }) => {
        if (part.type === 'group-reasoning') {
          const running = part.status.type === 'running'
          return (
            <ReasoningRoot streaming={running}>
              <ReasoningTrigger active={running} />
              <ReasoningContent aria-busy={running}>
                <ReasoningText>{children}</ReasoningText>
              </ReasoningContent>
            </ReasoningRoot>
          )
        }
        if (part.type === 'text') return <MarkdownText />
        if (part.type === 'reasoning') return <Reasoning {...part} />
        return null
      }}
    </MessagePrimitive.GroupedParts>
  )
}

function CopyAction() {
  return (
    <ActionBarPrimitive.Root hideWhenRunning className="flex items-center">
      <ActionBarPrimitive.Copy asChild>
        <TooltipIconButton tooltip="Copy message">
          <AuiCopiedIcon />
        </TooltipIconButton>
      </ActionBarPrimitive.Copy>
    </ActionBarPrimitive.Root>
  )
}

function AuiCopiedIcon() {
  const copied = useAuiState((state) => state.message.isCopied)
  return copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />
}

function RowFrame({
  children,
  user,
  live = false,
}: PropsWithChildren<{ user?: boolean; live?: boolean }>) {
  const custom = useAuiState(
    (state) => state.message.metadata.custom as RowMetadata | undefined,
  )
  const actions = useContext(RowActionsContext)
  const retryable =
    custom?.retryable === true

  return (
    <MessagePrimitive.Root
      className={
        user
          ? 'ml-6 min-w-0 rounded-lg bg-primary/15 px-3 py-2'
          : `mr-2 min-w-0 rounded-lg border bg-muted/30 px-3 py-2${live ? ' opacity-100' : ''}`
      }
    >
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0 flex-1">
          <MessageHeader />
          <div className="min-w-0 text-xs leading-relaxed wrap-break-word">
            {children}
          </div>
        </div>
        {!live && <CopyAction />}
      </div>
      {live && custom?.kind === 'assistant' && (
        <div className="mt-2 flex justify-end">
          <Button
            type="button"
            size="xs"
            variant="outline"
            disabled={actions.stopping}
            aria-label={actions.stopping ? 'Waiting for the stopped result' : 'Stop this turn'}
            onClick={actions.onStop}
          >
            {actions.stopping ? (
              <Loader2 className="size-3 animate-spin" />
            ) : (
              <Square className="size-3" />
            )}
            Stop
          </Button>
        </div>
      )}
      {retryable && (
        <div className="mt-2 flex justify-end">
          <Button
            type="button"
            size="xs"
            variant="outline"
            disabled={actions.sending}
            onClick={actions.onRetry}
          >
            <RefreshCw className="size-3" />
            Retry
          </Button>
        </div>
      )}
    </MessagePrimitive.Root>
  )
}

function AssistantRow() {
  const custom = useAuiState(
    (state) => state.message.metadata.custom as RowMetadata | undefined,
  )
  const text = useAuiState((state) =>
    state.message.content
      .filter((part) => part.type === 'text')
      .map((part) => part.text)
      .join(''),
  )
  return (
    <RowFrame live={custom?.live}>
      {custom?.live && !text && (
        <span className="mb-2 inline-flex items-center gap-2 text-muted-foreground">
          <Loader2 className="size-3.5 animate-spin" />
          Thinking…
        </span>
      )}
      <MessageParts />
    </RowFrame>
  )
}

function SystemRow() {
  const custom = useAuiState(
    (state) => state.message.metadata.custom as RowMetadata | undefined,
  )
  if (custom?.kind === 'user') {
    return (
      <RowFrame user live={custom.live}>
        <MessageParts />
      </RowFrame>
    )
  }
  const outcome = custom?.outcome
  return (
    <MessagePrimitive.Root>
      <Alert
        variant={outcome === 'stopped' ? 'default' : 'destructive'}
        className="mx-1"
      >
        <AlertDescription className="min-w-0">
          <MessageHeader />
          <div className="text-xs leading-relaxed wrap-break-word">
            <MessageParts />
          </div>
          <div className="mt-1 flex justify-end">
            <CopyAction />
          </div>
          <TerminalRetry />
        </AlertDescription>
      </Alert>
    </MessagePrimitive.Root>
  )
}

function TerminalRetry() {
  const custom = useAuiState(
    (state) => state.message.metadata.custom as RowMetadata | undefined,
  )
  const actions = useContext(RowActionsContext)
  if (
    !custom?.retryable
  ) {
    return null
  }
  return (
    <div className="mt-2 flex justify-end">
      <Button
        type="button"
        size="xs"
        variant="outline"
        disabled={actions.sending}
        onClick={actions.onRetry}
      >
        <RefreshCw className="size-3" />
        Retry
      </Button>
    </div>
  )
}

function Welcome() {
  const info = useContext(ThreadInfoContext)
  return (
    <div className="space-y-3 py-6 text-center text-xs text-muted-foreground">
      <p className="font-medium text-foreground">User Chat</p>
      <p>{EMPTY_STATE_COPY}</p>
      <div className="flex flex-wrap justify-center gap-1.5 pt-1">
        {QUICK_PROMPTS.map((prompt) => (
          <Button
            key={prompt}
            type="button"
            size="xs"
            variant="outline"
            className="text-[11px]"
            onClick={() => info.onPrompt(prompt)}
          >
            {prompt}
          </Button>
        ))}
      </div>
    </div>
  )
}

function ThreadNotices() {
  const info = useContext(ThreadInfoContext)
  return (
    <div className="space-y-2">
      {info.hasEarlier && (
        <div className="flex justify-center pt-1">
          <Button
            type="button"
            size="xs"
            variant="outline"
            disabled={info.loadingEarlier}
            onClick={info.onEarlier}
          >
            {info.loadingEarlier && <Loader2 className="size-3 animate-spin" />}
            Show earlier messages
          </Button>
        </div>
      )}
      {info.errors.map((error, index) => (
        <Alert key={`${error}-${index}`} variant="destructive" className="text-left">
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      ))}
    </div>
  )
}

function BeforeComposer() {
  return <ThreadNotices />
}

const components = {
  AssistantMessage: AssistantRow,
  SystemMessage: SystemRow,
  Welcome,
  BeforeComposer,
}

export function ProjectChatThread(props: ThreadProps) {
  const messages = useMemo(
    () => threadMessages(props),
    [props],
  )
  const adapter = useMemo<ExternalStoreAdapter<ThreadMessageLike>>(
    () => ({
      messages,
      isRunning: props.sending,
      convertMessage: (message) => message,
      onNew: async () => {
        throw new Error('Use the User Chat composer')
      },
      onCancel: async () => {
        props.onStop()
      },
    }),
    [messages, props],
  )
  const runtime = useExternalStoreRuntime(adapter)
  const actions = useMemo(
    () => ({
      sending: props.sending,
      stopping: props.stopping,
      onRetry: props.onRetry,
      onStop: props.onStop,
    }),
    [
      props.onRetry,
      props.onStop,
      props.sending,
      props.stopping,
    ],
  )
  const info = useMemo(
    () => ({
      errors: props.errors,
      hasEarlier: props.hasEarlier,
      loadingEarlier: props.loadingEarlier,
      onEarlier: props.onEarlier,
      onPrompt: props.onPrompt,
    }),
    [
      props.errors,
      props.hasEarlier,
      props.loadingEarlier,
      props.onEarlier,
      props.onPrompt,
    ],
  )

  return (
    <RowActionsContext.Provider value={actions}>
      <ThreadInfoContext.Provider value={info}>
        <AssistantRuntimeProvider runtime={runtime}>
          <div className="h-full min-h-0 [&_[data-slot=aui\\_composer-shell]]:hidden [&_[data-slot=aui\\_thread-viewport-footer]]:hidden">
            <Thread autoFocus={false} components={components} />
          </div>
        </AssistantRuntimeProvider>
      </ThreadInfoContext.Provider>
    </RowActionsContext.Provider>
  )
}

