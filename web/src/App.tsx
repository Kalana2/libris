import { BookOpen, Moon, Sun } from 'lucide-react'
import { useState } from 'react'

import { type BadgeStatus, StatusBadge } from './components/StatusBadge'

const STATUSES: BadgeStatus[] = ['available', 'borrowed', 'overdue', 'damaged', 'lost', 'returned']

/**
 * A temporary page that shows the design tokens in light and dark. Lesson 21
 * replaces it with the app shell.
 */
export default function App() {
  const [dark, setDark] = useState(false)

  function toggleTheme() {
    const next = !dark
    document.documentElement.classList.toggle('dark', next)
    setDark(next)
  }

  return (
    <main className="mx-auto flex max-w-2xl flex-col gap-8 px-6 py-16">
      <header className="flex items-center gap-3">
        <span className="grid size-8 place-items-center rounded-md bg-primary text-on-primary">
          <BookOpen size={18} />
        </span>
        <h1 className="flex-1 text-xl font-semibold tracking-tight">Libris</h1>
        <button
          type="button"
          onClick={toggleTheme}
          className="inline-flex items-center gap-2 rounded-md border border-line bg-surface px-3 py-1.5 text-sm font-medium shadow-xs hover:bg-hover"
        >
          {dark ? <Sun size={16} /> : <Moon size={16} />}
          {dark ? 'Light' : 'Dark'}
        </button>
      </header>

      <section className="rounded-xl border border-line bg-surface p-6">
        <h2 className="text-sm font-semibold">Design tokens</h2>
        <p className="mt-1 text-sm text-fg-muted">
          Colors, fonts and status badges from the Figma v2 design.
        </p>
        <div className="mt-4 flex flex-wrap gap-2">
          {STATUSES.map((status) => (
            <StatusBadge key={status} status={status} />
          ))}
        </div>
        <p className="mt-4 font-mono text-xs text-fg-subtle">#1 · 1965 · 412 pages</p>
      </section>
    </main>
  )
}
