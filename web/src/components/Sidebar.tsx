import {
  ArrowLeftRight,
  BookOpen,
  Clock,
  LayoutDashboard,
  LogOut,
  type LucideIcon,
  Moon,
  Search,
  Sun,
  Users,
} from 'lucide-react'
import { NavLink } from 'react-router'

import { useLogout } from '../hooks/mutations'
import { useBooks, useHealth, useLoans, useMe, useMembers, useOverdue } from '../hooks/queries'
import { useTheme } from '../hooks/useTheme'
import { Avatar } from './Avatar'

function NavItem({
  to,
  icon: Icon,
  label,
  count,
}: {
  to: string
  icon: LucideIcon
  label: string
  count?: number
}) {
  return (
    <NavLink
      to={to}
      end={to === '/'}
      className={({ isActive }) =>
        `group flex h-[30px] items-center gap-2 rounded-md px-2 text-[13px] font-medium ${
          isActive ? 'bg-line text-fg' : 'text-fg-muted hover:bg-hover hover:text-fg'
        }`
      }
    >
      <Icon size={16} className="text-fg-subtle group-aria-[current=page]:text-fg" />
      <span className="flex-1">{label}</span>
      {count !== undefined && <span className="font-mono text-xs text-fg-subtle">{count}</span>}
    </NavLink>
  )
}

export function Sidebar({ onSearch }: { onSearch: () => void }) {
  const books = useBooks()
  const members = useMembers()
  const loans = useLoans()
  const overdue = useOverdue()
  const health = useHealth()
  const me = useMe()
  const logout = useLogout()
  const { theme, toggle } = useTheme()

  const openLoans = loans.data?.filter((loan) => loan.return_date === null).length

  return (
    <aside className="flex w-60 shrink-0 flex-col gap-4 px-2 py-3">
      <div className="flex items-center gap-2 px-2 py-1.5">
        <span className="grid size-6 place-items-center rounded-md bg-primary text-on-primary">
          <BookOpen size={14} />
        </span>
        <span className="text-sm font-semibold tracking-tight">Libris</span>
      </div>

      <button
        type="button"
        onClick={onSearch}
        aria-label="Search (⌘K)"
        className="flex items-center gap-2 rounded-md border border-line bg-surface px-2 py-1 text-[13px] text-fg-subtle hover:border-line-strong hover:text-fg-muted"
      >
        <Search size={16} />
        <span className="flex-1 text-left">Search</span>
        <kbd className="rounded border border-line bg-subtle px-1 font-mono text-[11px] text-fg-muted">
          ⌘K
        </kbd>
      </button>

      <nav className="flex flex-col gap-px">
        <NavItem to="/" icon={LayoutDashboard} label="Dashboard" />
      </nav>

      <nav className="flex flex-col gap-px" aria-label="Library">
        <p className="px-2 pb-1 text-xs font-medium text-fg-subtle">Library</p>
        <NavItem to="/books" icon={BookOpen} label="Books" count={books.data?.length} />
        <NavItem to="/members" icon={Users} label="Members" count={members.data?.length} />
        <NavItem to="/loans" icon={ArrowLeftRight} label="Loans" count={openLoans} />
        <NavItem to="/overdue" icon={Clock} label="Overdue" count={overdue.data?.length} />
      </nav>

      <div className="mt-auto flex flex-col gap-2">
        <button
          type="button"
          onClick={toggle}
          className="flex h-[30px] items-center gap-2 rounded-md px-2 text-[13px] font-medium text-fg-muted hover:bg-hover hover:text-fg"
        >
          {theme === 'dark' ? <Sun size={16} /> : <Moon size={16} />}
          {theme === 'dark' ? 'Light mode' : 'Dark mode'}
        </button>
        {me.data && (
          <div className="flex items-center gap-2 rounded-md px-2 py-1.5">
            <Avatar name={me.data.username} size={24} />
            <div className="flex min-w-0 flex-1 flex-col">
              <span className="truncate text-[13px] font-medium">{me.data.username}</span>
              <span className="text-xs text-fg-subtle">Librarian</span>
            </div>
            <button
              type="button"
              onClick={() => logout.mutate()}
              disabled={logout.isPending}
              aria-label="Sign out"
              title="Sign out"
              className="grid size-7 place-items-center rounded-md text-fg-muted hover:bg-hover hover:text-fg disabled:opacity-50"
            >
              <LogOut size={16} aria-hidden />
            </button>
          </div>
        )}
        <div className="flex items-center gap-2 px-2 py-1.5 text-xs text-fg-subtle">
          <span
            className={`size-2 rounded-full ${health.isError ? 'bg-danger' : health.data ? 'bg-success' : 'bg-line-strong'}`}
          />
          {health.isError
            ? 'Server offline'
            : health.data
              ? `Connected · v${health.data.version}`
              : 'Connecting…'}
        </div>
      </div>
    </aside>
  )
}
