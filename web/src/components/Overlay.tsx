import { X } from 'lucide-react'
import { type ReactNode, useId, useRef } from 'react'

import { useOverlay } from '../hooks/useOverlay'

interface OverlayProps {
  title: string
  /** Small text shown before the title, such as "Book #6". */
  eyebrow?: ReactNode
  onClose: () => void
  children: ReactNode
  footer?: ReactNode
}

function CloseButton({ onClose }: { onClose: () => void }) {
  return (
    <button
      type="button"
      onClick={onClose}
      aria-label="Close"
      className="grid size-7 place-items-center rounded-md text-fg-muted hover:bg-hover hover:text-fg"
    >
      <X size={16} />
    </button>
  )
}

/** A panel that slides in from the right, over a dimmed page (Figma: book detail). */
export function Drawer({ title, eyebrow, onClose, children, footer }: OverlayProps) {
  const panel = useRef<HTMLDivElement>(null)
  const titleId = useId()
  useOverlay(panel, onClose)

  return (
    <div className="fixed inset-0 z-40">
      <div className="absolute inset-0 bg-overlay/20" onClick={onClose} aria-hidden />
      <div
        ref={panel}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        className="absolute top-2 right-2 bottom-2 flex w-[480px] max-w-[calc(100vw-16px)] flex-col overflow-hidden rounded-xl border border-line bg-surface shadow-2xl outline-none"
      >
        <header className="flex h-12 shrink-0 items-center gap-2 border-b border-line pr-3 pl-5">
          <span className="flex-1 text-[13px] text-fg-muted">{eyebrow}</span>
          <CloseButton onClose={onClose} />
        </header>
        <div className="flex-1 overflow-y-auto px-6 py-6">
          <h2 id={titleId} className="text-[22px] font-semibold tracking-tight">
            {title}
          </h2>
          {children}
        </div>
        {footer && (
          <footer className="flex items-center gap-2 border-t border-line px-4 py-3">{footer}</footer>
        )}
      </div>
    </div>
  )
}

/** A centred modal for short forms (Figma v1: Add book). */
export function Dialog({ title, eyebrow, onClose, children, footer }: OverlayProps) {
  const panel = useRef<HTMLDivElement>(null)
  const titleId = useId()
  useOverlay(panel, onClose)

  return (
    <div className="fixed inset-0 z-40 grid place-items-center p-4">
      <div className="absolute inset-0 bg-overlay/40" onClick={onClose} aria-hidden />
      <div
        ref={panel}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        className="relative flex w-[480px] max-w-full flex-col rounded-xl border border-line bg-surface shadow-2xl outline-none"
      >
        <header className="flex items-start gap-3 px-6 pt-6">
          <div className="flex-1">
            <h2 id={titleId} className="text-lg font-semibold tracking-tight">
              {title}
            </h2>
            {eyebrow && <p className="mt-1 text-sm text-fg-muted">{eyebrow}</p>}
          </div>
          <CloseButton onClose={onClose} />
        </header>
        <div className="px-6 py-5">{children}</div>
        {footer && <footer className="flex justify-end gap-2 px-6 pb-6">{footer}</footer>}
      </div>
    </div>
  )
}
