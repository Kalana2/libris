import { AlertTriangle, SearchX, Trash2, X } from 'lucide-react'
import { type LucideIcon } from 'lucide-react'
import { useState } from 'react'

import type { Book } from '../api/types'
import { type BulkAction, useBulkBookAction } from '../hooks/mutations'
import { useToast } from '../hooks/useToast'

const DONE: Record<BulkAction, string> = {
  markDamaged: 'marked as damaged',
  markLost: 'marked as lost',
  removeBook: 'removed',
}

/**
 * The floating bar that appears when books are selected (Figma v2: Bulk
 * actions). Each book still goes through the server's rules; anything it
 * refuses is reported by title and reason.
 */
export function BulkBar({ books, onDone }: { books: Book[]; onDone: () => void }) {
  const bulk = useBulkBookAction()
  const toast = useToast()
  const [confirmingRemove, setConfirmingRemove] = useState(false)
  const n = books.length

  async function run(action: BulkAction) {
    setConfirmingRemove(false)
    const { done, failed } = await bulk.mutateAsync({ action, ids: books.map((b) => b.id) })
    const title = (id: number) => books.find((b) => b.id === id)?.title ?? `Book #${id}`
    const summary = `${done} ${done === 1 ? 'book' : 'books'} ${DONE[action]}`
    toast(
      failed.length === 0
        ? summary
        : `${summary}; ${failed.length} refused: ${failed.map((f) => `${title(f.id)} (${f.message})`).join(', ')}`,
    )
    onDone()
  }

  return (
    <div
      role="toolbar"
      aria-label="Bulk actions"
      className="fixed bottom-8 left-[calc(50%+116px)] z-30 flex -translate-x-1/2 items-center gap-1 rounded-[10px] bg-primary py-1.5 pr-1.5 pl-3.5 text-[13px] font-medium text-on-primary shadow-2xl"
    >
      {confirmingRemove ? (
        <>
          <span className="px-1">
            Remove {n} {n === 1 ? 'book' : 'books'} for good?
          </span>
          <BarButton onClick={() => setConfirmingRemove(false)}>Cancel</BarButton>
          <BarButton icon={Trash2} danger onClick={() => run('removeBook')}>
            Remove
          </BarButton>
        </>
      ) : (
        <>
          <span>{n} selected</span>
          <span aria-hidden className="mx-2 h-[18px] w-px bg-on-primary/25" />
          <BarButton icon={AlertTriangle} disabled={bulk.isPending} onClick={() => run('markDamaged')}>
            Mark damaged
          </BarButton>
          <BarButton icon={SearchX} disabled={bulk.isPending} onClick={() => run('markLost')}>
            Mark lost
          </BarButton>
          <BarButton icon={Trash2} danger disabled={bulk.isPending} onClick={() => setConfirmingRemove(true)}>
            Remove
          </BarButton>
          <button
            type="button"
            onClick={onDone}
            aria-label="Clear selection"
            className="grid size-7 place-items-center rounded-md opacity-70 hover:bg-on-primary/10 hover:opacity-100"
          >
            <X size={16} />
          </button>
        </>
      )}
    </div>
  )
}

function BarButton({
  icon: Icon,
  danger = false,
  disabled,
  onClick,
  children,
}: {
  icon?: LucideIcon
  danger?: boolean
  disabled?: boolean
  onClick: () => void
  children: string
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      // On the dark bar the light-theme red is too dark, so danger uses a
      // fixed light red that reads on both themes' bars.
      className={`flex items-center gap-1.5 rounded-md px-2.5 py-1.5 hover:bg-on-primary/10 disabled:opacity-50 ${
        danger ? 'text-red-400 dark:text-red-600' : ''
      }`}
    >
      {Icon && <Icon size={16} aria-hidden className="opacity-85" />}
      {children}
    </button>
  )
}
