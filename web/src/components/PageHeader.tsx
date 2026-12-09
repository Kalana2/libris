import { ChevronRight } from 'lucide-react'
import { Fragment, type ReactNode } from 'react'

/**
 * The 48px bar at the top of every page: a breadcrumb on the left and the
 * page's actions (buttons) on the right.
 */
export function PageHeader({ crumbs, children }: { crumbs: string[]; children?: ReactNode }) {
  return (
    <header className="flex h-12 shrink-0 items-center gap-1.5 border-b border-line pr-3 pl-5">
      <nav aria-label="Breadcrumb" className="flex flex-1 items-center gap-1.5 text-[13px]">
        {crumbs.map((crumb, i) => {
          const last = i === crumbs.length - 1
          return (
            <Fragment key={crumb}>
              {i > 0 && <ChevronRight size={14} className="text-fg-subtle" />}
              <span className={last ? 'font-medium text-fg' : 'text-fg-subtle'}>{crumb}</span>
            </Fragment>
          )
        })}
      </nav>
      <div className="flex items-center gap-2">{children}</div>
    </header>
  )
}
