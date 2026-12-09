import type { LucideIcon } from 'lucide-react'
import type { ReactNode } from 'react'

/**
 * The building blocks shared by the Books, Loans and Members tables, so all
 * three look and behave the same (Figma: Table header, Book Row).
 */

/** A scrolling table with a sticky header row. */
export function Table({ head, children }: { head: ReactNode; children: ReactNode }) {
  return (
    <div className="min-h-0 flex-1 overflow-auto">
      <table className="w-full border-collapse text-[13px]">
        <thead className="sticky top-0 z-10 bg-subtle text-xs font-medium text-fg-muted">
          <tr className="border-b border-line">{head}</tr>
        </thead>
        <tbody>{children}</tbody>
      </table>
    </div>
  )
}

export function Th({ children, className = '' }: { children?: ReactNode; className?: string }) {
  return <th className={`px-2 py-2 text-left font-medium ${className}`}>{children}</th>
}

/** Pulsing placeholder rows while data loads. */
export function SkeletonRows({ cols }: { cols: number }) {
  return Array.from({ length: 6 }, (_, i) => (
    <tr key={i} className="h-11 border-b border-line" aria-hidden>
      <td colSpan={cols} className="px-5">
        <div className="h-3 w-2/3 animate-pulse rounded bg-subtle" />
      </td>
    </tr>
  ))
}

/** One full-width row for empty, no-match and error states. */
export function TableMessage({
  cols,
  icon: Icon,
  title,
  children,
}: {
  cols: number
  icon: LucideIcon
  title: string
  children?: ReactNode
}) {
  return (
    <tr>
      <td colSpan={cols} className="px-5 py-16 text-center">
        <div className="flex flex-col items-center gap-1.5">
          <Icon size={20} className="text-fg-subtle" aria-hidden />
          <p className="text-sm font-semibold">{title}</p>
          {children && <div className="text-[13px] text-fg-muted">{children}</div>}
        </div>
      </td>
    </tr>
  )
}

/** Underlined tabs with counts, above a table (Figma: saved views). */
export function ViewTabs<T extends string>({
  views,
  active,
  counts,
  onChange,
}: {
  views: { id: T; label: string }[]
  active: T
  counts?: Record<T, number>
  onChange: (id: T) => void
}) {
  return (
    <nav aria-label="Views" className="flex gap-5">
      {views.map(({ id, label }) => (
        <button
          key={id}
          type="button"
          onClick={() => onChange(id)}
          aria-pressed={active === id}
          className={`-mb-px flex items-center gap-1.5 border-b-2 pt-0.5 pb-2.5 text-[13px] font-medium ${
            active === id ? 'border-fg text-fg' : 'border-transparent text-fg-muted hover:text-fg'
          }`}
        >
          {label}
          {counts && <span className="font-mono text-xs font-normal text-fg-subtle">{counts[id]}</span>}
        </button>
      ))}
    </nav>
  )
}

/** The page title above the tabs: "Books 10". */
export function PageTitle({
  title,
  count,
  children,
}: {
  title: string
  count?: number
  children?: ReactNode
}) {
  return (
    // Without tabs underneath, the title needs its own bottom padding.
    <div className={`flex flex-col gap-3 border-b border-line px-5 pt-5 ${children ? '' : 'pb-4'}`}>
      <div className="flex items-baseline gap-2">
        <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
        <span className="font-mono text-sm text-fg-subtle">{count}</span>
      </div>
      {children}
    </div>
  )
}
