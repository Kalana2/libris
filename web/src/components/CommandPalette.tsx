import { Command } from 'cmdk'
import {
  ArrowLeftRight,
  BookOpen,
  Clock,
  LayoutDashboard,
  type LucideIcon,
  Moon,
  Plus,
  Search,
  Sun,
  UserPlus,
  Users,
} from 'lucide-react'
import { type ReactNode, useRef } from 'react'
import { useNavigate } from 'react-router'

import { useBooks, useMembers } from '../hooks/queries'
import { useOverlay } from '../hooks/useOverlay'
import { useTheme } from '../hooks/useTheme'
import { StatusBadge } from './StatusBadge'

/** Things the palette can ask the app shell to open. */
export type PaletteAction = 'add-book' | 'lend' | 'add-member'

/**
 * The ⌘K menu (Figma v2: Command palette): jump to any page, open any book
 * by typing part of its title or author, or start an action, all from the
 * keyboard. cmdk does the fuzzy filtering and arrow-key selection.
 */
export function CommandPalette({
  onClose,
  onAction,
}: {
  onClose: () => void
  onAction: (a: PaletteAction) => void
}) {
  const panel = useRef<HTMLDivElement>(null)
  useOverlay(panel, onClose)
  const navigate = useNavigate()
  const books = useBooks()
  const members = useMembers()
  const { theme, toggle } = useTheme()

  /** Closes the palette, then does `then`. */
  const run = (then: () => void) => () => {
    onClose()
    then()
  }

  return (
    <div className="fixed inset-0 z-50 flex justify-center px-4 pt-[14vh]">
      <div className="absolute inset-0 bg-overlay/50" onClick={onClose} aria-hidden />
      <div
        ref={panel}
        role="dialog"
        aria-modal="true"
        aria-label="Command menu"
        className="relative h-fit w-[620px] max-w-full overflow-hidden rounded-xl border border-line-strong bg-surface shadow-2xl"
      >
        <Command label="Command menu" loop>
          <div className="flex items-center gap-2.5 border-b border-line px-4">
            <Search size={16} className="text-fg-subtle" aria-hidden />
            <Command.Input
              autoFocus
              placeholder="Search books, members and actions…"
              className="h-12 flex-1 bg-transparent text-[15px] outline-none placeholder:text-fg-subtle"
            />
            <Kbd>Esc</Kbd>
          </div>

          <Command.List className="max-h-[360px] overflow-y-auto p-2">
            <Command.Empty className="px-3 py-6 text-center text-[13px] text-fg-muted">
              No results.
            </Command.Empty>

            <Group heading="Go to">
              <Item icon={LayoutDashboard} onSelect={run(() => navigate('/'))}>
                Dashboard
              </Item>
              <Item icon={BookOpen} onSelect={run(() => navigate('/books'))}>
                Books
              </Item>
              <Item icon={Users} onSelect={run(() => navigate('/members'))}>
                Members
              </Item>
              <Item icon={ArrowLeftRight} onSelect={run(() => navigate('/loans'))}>
                Loans
              </Item>
              <Item icon={Clock} onSelect={run(() => navigate('/overdue'))}>
                Overdue
              </Item>
            </Group>

            <Group heading="Actions">
              <Item icon={Plus} onSelect={run(() => onAction('add-book'))}>
                Add a book
              </Item>
              <Item icon={ArrowLeftRight} onSelect={run(() => onAction('lend'))}>
                Lend a book
              </Item>
              <Item icon={UserPlus} onSelect={run(() => onAction('add-member'))}>
                Add a member
              </Item>
              <Item icon={theme === 'dark' ? Sun : Moon} onSelect={run(toggle)}>
                Switch to {theme === 'dark' ? 'light' : 'dark'} mode
              </Item>
            </Group>

            <Group heading="Books">
              {(books.data ?? []).map((book) => (
                <Item
                  key={book.id}
                  // `value` is what cmdk matches the typed text against.
                  value={`book ${book.id} ${book.title} ${book.author}`}
                  icon={BookOpen}
                  meta={<StatusBadge status={book.status} />}
                  onSelect={run(() => navigate(`/books?book=${book.id}`))}
                >
                  {book.title} <span className="text-fg-subtle">{book.author}</span>
                </Item>
              ))}
            </Group>

            <Group heading="Members">
              {(members.data ?? []).map((member) => (
                <Item
                  key={member.id}
                  value={`member ${member.id} ${member.name} ${member.email}`}
                  icon={Users}
                  onSelect={run(() => navigate('/members'))}
                >
                  {member.name} <span className="text-fg-subtle">{member.email}</span>
                </Item>
              ))}
            </Group>
          </Command.List>

          <footer className="flex items-center gap-4 border-t border-line bg-subtle px-4 py-2.5 text-xs text-fg-subtle">
            <span className="flex items-center gap-1.5">
              <Kbd>↑↓</Kbd> Navigate
            </span>
            <span className="flex items-center gap-1.5">
              <Kbd>↵</Kbd> Open
            </span>
            <span className="flex items-center gap-1.5">
              <Kbd>Esc</Kbd> Close
            </span>
          </footer>
        </Command>
      </div>
    </div>
  )
}

function Group({ heading, children }: { heading: string; children: ReactNode }) {
  return (
    <Command.Group
      heading={heading}
      className="[&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:pt-2 [&_[cmdk-group-heading]]:pb-1 [&_[cmdk-group-heading]]:text-xs [&_[cmdk-group-heading]]:font-medium [&_[cmdk-group-heading]]:text-fg-subtle"
    >
      {children}
    </Command.Group>
  )
}

function Item({
  icon: Icon,
  value,
  meta,
  onSelect,
  children,
}: {
  icon: LucideIcon
  value?: string
  meta?: ReactNode
  onSelect: () => void
  children: ReactNode
}) {
  return (
    <Command.Item
      value={value}
      onSelect={onSelect}
      className="flex cursor-pointer items-center gap-2.5 rounded-lg px-2.5 py-2 text-sm data-[selected=true]:bg-hover"
    >
      <Icon size={16} className="text-fg-muted" aria-hidden />
      <span className="flex-1 truncate">{children}</span>
      {meta}
    </Command.Item>
  )
}

function Kbd({ children }: { children: ReactNode }) {
  return (
    <kbd className="rounded border border-line bg-subtle px-1.5 font-mono text-[11px] text-fg-muted">
      {children}
    </kbd>
  )
}
