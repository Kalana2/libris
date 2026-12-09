import { useEffect, useState } from 'react'
import { Outlet, useNavigate } from 'react-router'

import { useBooks, useHealth, useMembers } from '../hooks/queries'
import { AddBookDialog } from './AddBookDialog'
import { AddMemberDialog } from './AddMemberDialog'
import { CommandPalette, type PaletteAction } from './CommandPalette'
import { LendDialog } from './LendDialog'
import { Sidebar } from './Sidebar'
import { ThemeProvider } from './ThemeProvider'
import { Toaster } from './Toaster'

/** One past the highest ID, the default for a new book or member. */
const nextId = (items?: { id: number }[]) => Math.max(0, ...(items ?? []).map((i) => i.id)) + 1

/**
 * The frame around every page: the sidebar on the app background, and the
 * page in a bordered panel inset by 8px (the Figma v2 layout). It also owns
 * the app-wide pieces: theme, toasts, and the ⌘K palette with its dialogs.
 */
export function AppShell() {
  const health = useHealth()
  const books = useBooks()
  const members = useMembers()
  const navigate = useNavigate()
  const [paletteOpen, setPaletteOpen] = useState(false)
  const [action, setAction] = useState<PaletteAction | null>(null)

  // ⌘K on a Mac, Ctrl+K elsewhere, from anywhere in the app.
  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (event.key.toLowerCase() === 'k' && (event.metaKey || event.ctrlKey)) {
        event.preventDefault()
        setPaletteOpen((open) => !open)
      }
    }
    document.addEventListener('keydown', onKey)
    return () => document.removeEventListener('keydown', onKey)
  }, [])

  const closeAction = () => setAction(null)

  return (
    <ThemeProvider>
      <Toaster>
        <div className="flex h-screen bg-app">
          <Sidebar onSearch={() => setPaletteOpen(true)} />
          <div className="flex min-w-0 flex-1 flex-col py-2 pr-2">
            <main className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-line bg-surface shadow-xs">
              {health.isError && (
                <div
                  role="alert"
                  className="border-b border-line bg-danger-bg px-5 py-2 text-[13px] text-danger"
                >
                  Can't reach the Libris server. Start it with{' '}
                  <code className="font-mono">cargo run -- serve</code>.
                </div>
              )}
              <Outlet />
            </main>
          </div>
        </div>

        {paletteOpen && <CommandPalette onClose={() => setPaletteOpen(false)} onAction={setAction} />}
        {action === 'add-book' && (
          <AddBookDialog
            nextId={nextId(books.data)}
            onClose={closeAction}
            onAdded={(book) => {
              closeAction()
              navigate(`/books?book=${book.id}`)
            }}
          />
        )}
        {action === 'lend' && <LendDialog onClose={closeAction} />}
        {action === 'add-member' && <AddMemberDialog nextId={nextId(members.data)} onClose={closeAction} />}
      </Toaster>
    </ThemeProvider>
  )
}
