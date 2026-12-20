import { FileAudio, FileImage, FileVideo } from 'lucide-react'
import { Badge } from '@/components/ui/badge'

export type ResourceKind = 'image' | 'audio' | 'video'

export interface ResourceCardProps {
  title: string
  kind: ResourceKind
  /** Path relative to the project folder, served by `/api/projects/{p}/resources/{path}`. */
  src: string
}

/**
 * Workflow media/resource card capable of previewing images or playing audio and video.
 */
export function ResourceCard({ title, kind, src }: ResourceCardProps) {
  const Icon =
    kind === 'image' ? FileImage : kind === 'audio' ? FileAudio : FileVideo

  return (
    <div className="w-72 overflow-hidden rounded-lg border bg-card p-3 shadow-sm">
      <div className="mb-2 flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <Icon className="size-4 shrink-0 text-primary" />
          <span className="truncate text-sm font-medium">{title}</span>
        </div>
        <Badge variant="outline" className="text-[10px]">
          {kind}
        </Badge>
      </div>
      {kind === 'image' && (
        <img
          src={src}
          alt={title}
          className="max-h-48 w-full rounded border object-contain bg-muted/30"
        />
      )}
      {kind === 'audio' && (
        <audio controls src={src} className="w-full" />
      )}
      {kind === 'video' && (
        <video
          controls
          src={src}
          className="max-h-48 w-full rounded border bg-black"
        />
      )}
    </div>
  )
}
