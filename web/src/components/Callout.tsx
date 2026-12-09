import { AlertTriangle, Info } from 'lucide-react'
import type { ReactNode } from 'react'

type Tone = 'info' | 'warning' | 'danger'

const TONES: Record<Tone, string> = {
  info: 'bg-accent-subtle text-accent-fg',
  warning: 'bg-warning-bg text-warning',
  danger: 'bg-danger-bg text-danger',
}

/** A tinted note with a short title, for rules and errors (Figma: drawer callout). */
export function Callout({ tone, title, children }: { tone: Tone; title: string; children?: ReactNode }) {
  const Icon = tone === 'info' ? Info : AlertTriangle
  return (
    <div
      role={tone === 'danger' ? 'alert' : undefined}
      className={`flex gap-2.5 rounded-lg p-3 ${TONES[tone]}`}
    >
      <Icon size={16} aria-hidden className="mt-0.5 shrink-0" />
      <div className="flex flex-col gap-0.5">
        <p className="text-[13px] font-semibold">{title}</p>
        {children && <div className="text-[13px] text-fg-muted">{children}</div>}
      </div>
    </div>
  )
}
