import { AlertTriangle, BookOpen, Plus, Search, X } from 'lucide-react'
import { type ReactNode, useCallback, useEffect, useMemo, useState } from 'react'
import { useSearchParams } from 'react-router'

import type { Book, Member } from '../api/types'
import { AddBookDialog } from '../components/AddBookDialog'
import { Avatar } from '../components/Avatar'
import { BookDrawer } from '../components/BookDrawer'
import { Button } from '../components/Button'
import { PageHeader } from '../components/PageHeader'
import { StatusBadge } from '../components/StatusBadge'
import { useBooks, useLoans, useMembers } from '../hooks/queries'
import { useDebouncedValue } from '../hooks/useDebouncedValue'
import { VIEWS, type ViewId, borrowerByBook, countByView, inView, parseView } from '../lib/books'

/**
 * The books table. The view (tab) and search text live in the URL
 * (`/books?view=on-loan&q=dune`), so a filtered list can be bookmarked or
 * shared, and the browser's back button works.
 */
export function BooksPage() {
  const [params, setParams] = useSearchParams()
  const view = parseView(params.get('view'))

  // `text` follows every keystroke; `q` follows it 250 ms later and drives
  // the request, so typing does not send a request per letter.
  const [text, setText] = useState(params.get('q') ?? '')
  const q = useDebouncedValue(text.trim())

  function setView(id: ViewId) {
    setParams(
      (prev) => {
        const next = new URLSearchParams(prev)
        if (id === 'all') next.delete('view')
        else next.set('view', id)
        return next
      },
      { replace: true },
    )
  }

  // Mirror the debounced search into the URL. It only writes when the value
  // differs, so updating the URL here cannot trigger an endless loop.
  useEffect(() => {
    if ((params.get('q') ?? '') === q) return
    setParams(
      (prev) => {
        const next = new URLSearchParams(prev)
        if (q) next.set('q', q)
        else next.delete('q')
        return next
      },
      { replace: true },
    )
  }, [q, params, setParams])

  const books = useBooks(q)
  // The whole library, for the totals. Already cached by the sidebar, so this
  // costs no extra request.
  const library = useBooks()
  const total = library.data?.length
  const loans = useLoans()
  const members = useMembers()

  const all = useMemo(() => books.data ?? [], [books.data])
  const counts = useMemo(() => countByView(all), [all])
  const rows = useMemo(() => all.filter((book) => inView(book, view)), [all, view])
  const borrowers = useMemo(
    () => borrowerByBook(loans.data ?? [], members.data ?? []),
    [loans.data, members.data],
  )

  // The open book lives in the URL too (`?book=6`), so the drawer can be
  // linked to, and the browser's Back button closes it.
  const openId = Number(params.get('book')) || null
  const openBook = (id: number) =>
    setParams((prev) => {
      const next = new URLSearchParams(prev)
      next.set('book', String(id))
      return next
    })
  const closeBook = useCallback(
    () =>
      setParams(
        (prev) => {
          const next = new URLSearchParams(prev)
          next.delete('book')
          return next
        },
        { replace: true },
      ),
    [setParams],
  )

  const [adding, setAdding] = useState(false)
  const nextId = Math.max(0, ...(library.data ?? []).map((b) => b.id)) + 1

  function clearFilters() {
    setText('')
    setParams(new URLSearchParams(), { replace: true })
  }

  let body: ReactNode
  if (books.isPending) {
    body = <SkeletonRows />
  } else if (books.isError) {
    body = (
      <Message icon={AlertTriangle} title="Couldn't load books">
        {books.error.message}
      </Message>
    )
  } else if (all.length === 0 && !q) {
    body = (
      <Message icon={BookOpen} title="No books yet">
        Books you add will appear here.
      </Message>
    )
  } else if (rows.length === 0) {
    body = (
      <Message icon={Search} title={q ? `No books match "${q}"` : 'No books in this view'}>
        <button type="button" onClick={clearFilters} className="text-accent-fg hover:underline">
          Clear filters
        </button>
      </Message>
    )
  } else {
    body = rows.map((book) => (
      <BookRow key={book.id} book={book} borrower={borrowers.get(book.id)} onOpen={() => openBook(book.id)} />
    ))
  }

  return (
    <>
      <PageHeader crumbs={['Library', 'Books']}>
        <Button variant="primary" icon={Plus} onClick={() => setAdding(true)}>
          Add book
        </Button>
      </PageHeader>

      <div className="flex flex-col gap-3 border-b border-line px-5 pt-5">
        <div className="flex items-baseline gap-2">
          <h1 className="text-xl font-semibold tracking-tight">Books</h1>
          <span className="font-mono text-sm text-fg-subtle">{total}</span>
        </div>
        <nav aria-label="Views" className="flex gap-5">
          {VIEWS.map(({ id, label }) => (
            <ViewTab
              key={id}
              label={label}
              count={books.data ? counts[id] : undefined}
              active={view === id}
              onClick={() => setView(id)}
            />
          ))}
        </nav>
      </div>

      <div className="flex items-center gap-2 border-b border-line px-5 py-2.5">
        <label className="flex w-72 items-center gap-2 rounded-md border border-line bg-surface px-2.5 py-1.5 focus-within:border-accent focus-within:ring-3 focus-within:ring-accent/15">
          <Search size={16} className="text-fg-subtle" aria-hidden />
          <input
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder="Filter by title or author…"
            aria-label="Filter by title or author"
            className="min-w-0 flex-1 bg-transparent text-[13px] outline-none placeholder:text-fg-subtle"
          />
          {text && (
            <button
              type="button"
              onClick={() => setText('')}
              aria-label="Clear search"
              className="text-fg-subtle hover:text-fg"
            >
              <X size={14} />
            </button>
          )}
        </label>
      </div>

      <div className="min-h-0 flex-1 overflow-auto">
        <table className="w-full border-collapse text-[13px]">
          <thead className="sticky top-0 z-10 bg-subtle text-xs font-medium text-fg-muted">
            <tr className="border-b border-line">
              <Th className="w-[76px] pl-5">ID</Th>
              <Th>Title</Th>
              <Th className="w-[220px]">Author</Th>
              <Th className="w-[80px] text-right">Year</Th>
              <Th className="w-[80px] text-right">Pages</Th>
              <Th className="w-[136px]">Status</Th>
              <Th className="w-[200px] pr-5">Borrower</Th>
            </tr>
          </thead>
          <tbody>{body}</tbody>
        </table>
      </div>

      {books.data && total !== undefined && (
        <footer className="border-t border-line px-5 py-2.5 text-xs text-fg-subtle">
          Showing {rows.length} of {total}
        </footer>
      )}

      {openId !== null && <BookDrawer bookId={openId} onClose={closeBook} />}
      {adding && (
        <AddBookDialog
          nextId={nextId}
          onClose={() => setAdding(false)}
          onAdded={(book) => {
            setAdding(false)
            openBook(book.id)
          }}
        />
      )}
    </>
  )
}

function ViewTab({
  label,
  count,
  active,
  onClick,
}: {
  label: string
  count?: number
  active: boolean
  onClick: () => void
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      className={`-mb-px flex items-center gap-1.5 border-b-2 pt-0.5 pb-2.5 text-[13px] font-medium ${
        active ? 'border-fg text-fg' : 'border-transparent text-fg-muted hover:text-fg'
      }`}
    >
      {label}
      {count !== undefined && <span className="font-mono text-xs font-normal text-fg-subtle">{count}</span>}
    </button>
  )
}

function Th({ children, className = '' }: { children: ReactNode; className?: string }) {
  return <th className={`px-2 py-2 text-left font-medium ${className}`}>{children}</th>
}

function BookRow({ book, borrower, onOpen }: { book: Book; borrower?: Member; onOpen: () => void }) {
  return (
    <tr onClick={onOpen} className="h-11 cursor-pointer border-b border-line hover:bg-hover">
      <td className="px-2 pl-5 font-mono text-xs text-fg-subtle">#{book.id}</td>
      <td className="max-w-0 truncate px-2 font-medium">
        {/* A real button, so the row can be opened with the keyboard too. */}
        <button type="button" onClick={onOpen} className="max-w-full truncate text-left hover:underline">
          {book.title}
        </button>
      </td>
      <td className="truncate px-2 text-fg-muted">{book.author}</td>
      <td className="px-2 text-right font-mono text-fg-muted">{book.year}</td>
      <td className="px-2 text-right font-mono text-fg-muted">{book.pages}</td>
      <td className="px-2">
        <StatusBadge status={book.status} />
      </td>
      <td className="px-2 pr-5">
        {borrower ? (
          <span className="flex items-center gap-2 text-fg-muted">
            <Avatar name={borrower.name} />
            {borrower.name}
          </span>
        ) : (
          <span className="text-fg-subtle">—</span>
        )}
      </td>
    </tr>
  )
}

function SkeletonRows() {
  return Array.from({ length: 6 }, (_, i) => (
    <tr key={i} className="h-11 border-b border-line" aria-hidden>
      <td colSpan={7} className="px-5">
        <div className="h-3 w-2/3 animate-pulse rounded bg-subtle" />
      </td>
    </tr>
  ))
}

function Message({
  icon: Icon,
  title,
  children,
}: {
  icon: typeof Search
  title: string
  children: ReactNode
}) {
  return (
    <tr>
      <td colSpan={7} className="px-5 py-16 text-center">
        <div className="flex flex-col items-center gap-1.5">
          <Icon size={20} className="text-fg-subtle" aria-hidden />
          <p className="text-sm font-semibold">{title}</p>
          <div className="text-[13px] text-fg-muted">{children}</div>
        </div>
      </td>
    </tr>
  )
}
