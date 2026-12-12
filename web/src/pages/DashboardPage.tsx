import { ArrowLeftRight, CheckCircle2, Plus } from 'lucide-react'
import { type ReactNode, useMemo, useState } from 'react'
import { Link, useNavigate } from 'react-router'

import type { Book, Loan, Member } from '../api/types'
import { AddBookDialog } from '../components/AddBookDialog'
import { Avatar } from '../components/Avatar'
import { Button } from '../components/Button'
import { LendDialog } from '../components/LendDialog'
import { PageHeader } from '../components/PageHeader'
import { ReturnButton } from '../components/ReturnButton'
import { useBooks, useEvents, useLoans, useMembers, useOverdue } from '../hooks/queries'
import { timeAgo, verb } from '../lib/activity'
import { VIEWS, countByView } from '../lib/books'
import { daysBetween, formatDate, todayIso } from '../lib/format'

/** How far ahead "Due this week" looks. */
const DUE_SOON_DAYS = 7

/** How many changes the Recent activity card shows. */
const ACTIVITY_SHOWN = 8

function greeting(hour: number): string {
  if (hour < 12) return 'Good morning'
  if (hour < 18) return 'Good afternoon'
  return 'Good evening'
}

/**
 * The start page (Figma v2: Dashboard). It answers one question first, "what
 * needs my attention?", then gives the numbers. Everything comes from the
 * same cached queries the other pages use.
 */
export function DashboardPage() {
  const books = useBooks()
  const loans = useLoans()
  const overdue = useOverdue()
  const members = useMembers()
  const events = useEvents(ACTIVITY_SHOWN)
  const navigate = useNavigate()
  const [dialog, setDialog] = useState<'add' | 'lend' | null>(null)

  // Read the clock once, when the page opens. Rendering must be pure: calling
  // `new Date()` during every render could give different answers each time.
  const [now] = useState(() => new Date())
  const today = todayIso(now)
  const bookById = useMemo(() => new Map((books.data ?? []).map((b) => [b.id, b])), [books.data])
  const memberById = useMemo(() => new Map((members.data ?? []).map((m) => [m.id, m])), [members.data])
  const counts = countByView(books.data ?? [])
  const open = (loans.data ?? []).filter((l) => l.return_date === null)
  const overdueIds = new Set((overdue.data ?? []).map((o) => o.id))
  const dueSoon = open
    .filter((l) => !overdueIds.has(l.id) && daysBetween(today, l.due_date) <= DUE_SOON_DAYS)
    .sort((a, b) => a.due_date.localeCompare(b.due_date))
  const lateCount = overdue.data?.length ?? 0
  const borrowers = new Set(open.map((l) => l.member_id)).size
  const total = books.data?.length ?? 0

  const dateLine = now.toLocaleDateString('en', { weekday: 'long', month: 'long', day: 'numeric' })

  return (
    <>
      <PageHeader crumbs={['Dashboard']}>
        <Button icon={Plus} onClick={() => setDialog('add')}>
          Add book
        </Button>
        <Button variant="primary" icon={ArrowLeftRight} onClick={() => setDialog('lend')}>
          Lend book
        </Button>
      </PageHeader>

      <div className="flex-1 overflow-y-auto px-8 pt-7 pb-8">
        <h1 className="text-[22px] font-semibold tracking-tight">{greeting(now.getHours())}</h1>
        <p className="mt-1 text-[13px] text-fg-muted">
          {dateLine} ·{' '}
          {lateCount > 0
            ? `${lateCount} ${lateCount === 1 ? 'loan needs' : 'loans need'} your attention`
            : 'every loan is on time'}
        </p>

        <section
          aria-label="Key numbers"
          className="mt-6 grid grid-cols-4 overflow-hidden rounded-[10px] border border-line"
        >
          <Metric label="Total books" value={books.data && total} caption={`${counts.available} available`} />
          <Metric
            label="On loan"
            value={loans.data && open.length}
            caption={total ? `${Math.round((open.length / total) * 100)}% of the collection` : '—'}
          />
          <Metric
            label="Overdue"
            value={overdue.data && lateCount}
            caption={lateCount ? 'need follow-up' : 'all on time'}
            danger={lateCount > 0}
          />
          <Metric label="Members" value={members.data?.length} caption={`${borrowers} borrowing now`} />
        </section>

        <div className="mt-6 grid grid-cols-[1fr_340px] items-start gap-6">
          <div className="flex flex-col gap-6">
            <Card title="Overdue" count={lateCount} danger link="/overdue">
              {(overdue.data ?? []).length === 0 ? (
                <Empty>Nothing is overdue.</Empty>
              ) : (
                (overdue.data ?? []).map((loan) => (
                  <LoanItem
                    key={loan.id}
                    loan={loan}
                    book={bookById.get(loan.book_id)}
                    member={memberById.get(loan.member_id)}
                    note={<span className="text-danger">{loan.days_overdue} days late</span>}
                  />
                ))
              )}
            </Card>
            <Card title="Due this week" count={dueSoon.length} link="/loans">
              {dueSoon.length === 0 ? (
                <Empty>No loans are due in the next {DUE_SOON_DAYS} days.</Empty>
              ) : (
                dueSoon.map((loan) => {
                  const days = daysBetween(today, loan.due_date)
                  return (
                    <LoanItem
                      key={loan.id}
                      loan={loan}
                      book={bookById.get(loan.book_id)}
                      member={memberById.get(loan.member_id)}
                      note={
                        <span className="text-warning">
                          {days === 0 ? 'due today' : `in ${days} ${days === 1 ? 'day' : 'days'}`}
                        </span>
                      }
                    />
                  )
                })
              )}
            </Card>
          </div>

          <div className="flex flex-col gap-6">
            <Card title="Collection" count={total} link="/books">
              <ul className="flex flex-col gap-3 px-5 py-4">
                {VIEWS.filter((v) => v.id !== 'all').map(({ id, label }) => (
                  <li key={id}>
                    <Link to={`/books?view=${id}`} className="group flex flex-col gap-1.5">
                      <span className="flex justify-between text-[13px]">
                        <span className="text-fg-muted group-hover:text-fg">{label}</span>
                        <span className="font-mono text-fg">{counts[id]}</span>
                      </span>
                      <span className="h-1.5 overflow-hidden rounded-full bg-subtle">
                        <span
                          className="block h-full rounded-full bg-fg/70"
                          style={{ width: total ? `${(counts[id] / total) * 100}%` : 0 }}
                        />
                      </span>
                    </Link>
                  </li>
                ))}
              </ul>
            </Card>

            <Card title="Recent activity" count={events.data?.length ?? 0}>
              {events.isError ? (
                <Empty>Activity is unavailable right now.</Empty>
              ) : (events.data ?? []).length === 0 ? (
                <Empty>No changes yet.</Empty>
              ) : (
                <ol className="flex flex-col">
                  {(events.data ?? []).map((event, index) => (
                    <li
                      key={`${event.at}-${index}`}
                      className="flex gap-2.5 border-b border-line px-5 py-2.5 last:border-b-0"
                    >
                      <Avatar name={event.actor} size={20} />
                      <div className="flex min-w-0 flex-col gap-0.5">
                        <p className="text-[13px] leading-snug">
                          <span className="font-medium">{event.actor}</span> {verb(event.action)}{' '}
                          <span className="text-fg-muted">{event.subject}</span>
                        </p>
                        <time dateTime={event.at} className="text-xs text-fg-subtle">
                          {timeAgo(event.at, now)}
                        </time>
                      </div>
                    </li>
                  ))}
                </ol>
              )}
            </Card>
          </div>
        </div>
      </div>

      {dialog === 'add' && (
        <AddBookDialog
          nextId={Math.max(0, ...(books.data ?? []).map((b) => b.id)) + 1}
          onClose={() => setDialog(null)}
          onAdded={(book) => navigate(`/books?book=${book.id}`)}
        />
      )}
      {dialog === 'lend' && <LendDialog onClose={() => setDialog(null)} />}
    </>
  )
}

function Metric({
  label,
  value,
  caption,
  danger = false,
}: {
  label: string
  value?: number
  caption: string
  danger?: boolean
}) {
  return (
    <div className="flex flex-col gap-1.5 border-l border-line px-5 py-[18px] first:border-l-0">
      <span className="text-[13px] font-medium text-fg-muted">{label}</span>
      <span
        className={`text-[28px] leading-[34px] font-semibold tracking-tight ${danger ? 'text-danger' : ''}`}
      >
        {value ?? '–'}
      </span>
      <span className="text-xs text-fg-subtle">{value === undefined ? ' ' : caption}</span>
    </div>
  )
}

function Card({
  title,
  count,
  danger = false,
  link,
  children,
}: {
  title: string
  count: number
  danger?: boolean
  /** Where "View all" goes; leave out for a card without a full page. */
  link?: string
  children: ReactNode
}) {
  return (
    <section aria-label={title} className="overflow-hidden rounded-[10px] border border-line">
      <header className="flex items-center gap-2 border-b border-line py-2.5 pr-3 pl-5">
        <h2 className="text-sm font-semibold">{title}</h2>
        <span
          className={`rounded-md px-1.5 font-mono text-xs ${danger && count ? 'bg-danger-bg text-danger' : 'bg-neutral-bg text-neutral'}`}
        >
          {count}
        </span>
        {link && (
          <Link
            to={link}
            className="ml-auto rounded-md px-3 py-1.5 text-[13px] text-fg-muted hover:bg-hover hover:text-fg"
          >
            View all
          </Link>
        )}
      </header>
      {children}
    </section>
  )
}

function LoanItem({
  loan,
  book,
  member,
  note,
}: {
  loan: Loan
  book?: Book
  member?: Member
  note: ReactNode
}) {
  const title = book?.title ?? `Book #${loan.book_id}`
  const name = member?.name ?? `Member #${loan.member_id}`
  return (
    <div className="flex items-center gap-3 border-b border-line px-5 py-3 last:border-b-0">
      <Avatar name={name} size={28} />
      <div className="flex min-w-0 flex-1 flex-col">
        <Link to={`/books?book=${loan.book_id}`} className="truncate text-[13px] font-medium hover:underline">
          {title}
        </Link>
        <span className="truncate text-xs text-fg-muted">
          {name} · due {formatDate(loan.due_date)}
        </span>
      </div>
      <span className="text-xs font-medium">{note}</span>
      <ReturnButton loanId={loan.id} title={title} />
    </div>
  )
}

function Empty({ children }: { children: ReactNode }) {
  return (
    <p className="flex items-center gap-2 px-5 py-4 text-[13px] text-fg-muted">
      <CheckCircle2 size={16} className="text-success" aria-hidden />
      {children}
    </p>
  )
}
