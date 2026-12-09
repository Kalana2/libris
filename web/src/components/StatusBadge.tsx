import type { BookStatus } from '../api/types'

/** Book states plus the two loan states the UI also shows as badges. */
export type BadgeStatus = BookStatus | 'overdue' | 'returned'

// `Record<BadgeStatus, …>` must have a key for every status, so adding a
// status to the union is a compile error here until it gets a style: the
// TypeScript version of an exhaustive `match`.
const STYLES: Record<BadgeStatus, { label: string; className: string }> = {
  available: { label: 'Available', className: 'bg-success-bg text-success' },
  borrowed: { label: 'Borrowed', className: 'bg-accent-subtle text-accent-fg' },
  overdue: { label: 'Overdue', className: 'bg-danger-bg text-danger' },
  damaged: { label: 'Damaged', className: 'bg-warning-bg text-warning' },
  lost: { label: 'Lost', className: 'bg-neutral-bg text-neutral' },
  returned: { label: 'Returned', className: 'bg-neutral-bg text-neutral' },
}

export function StatusBadge({ status }: { status: BadgeStatus }) {
  const { label, className } = STYLES[status]
  return (
    <span
      className={`inline-flex items-center gap-1.5 rounded-md px-2 py-0.5 text-xs font-medium ${className}`}
    >
      <span aria-hidden className="size-1.5 rounded-full bg-current" />
      {label}
    </span>
  )
}
