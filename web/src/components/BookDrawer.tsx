import { AlertTriangle, ArrowLeftRight, SearchX, Trash2, Wrench } from 'lucide-react'
import { type ReactNode, useState } from 'react'

import type { Book, Loan, Member } from '../api/types'
import { useMarkDamaged, useMarkLost, useRemoveBook, useRepair } from '../hooks/mutations'
import { useBooks, useLoans, useMembers } from '../hooks/queries'
import { useToast } from '../hooks/useToast'
import { formatDate } from '../lib/format'
import { Avatar } from './Avatar'
import { Button } from './Button'
import { Callout } from './Callout'
import { LendDialog } from './LendDialog'
import { Drawer } from './Overlay'
import { ReturnButton } from './ReturnButton'
import { StatusBadge } from './StatusBadge'

/**
 * Details, loan history and actions for one book (Figma: Book detail).
 *
 * The buttons offered depend on the book's status, as a convenience. The
 * rules themselves are enforced by the server: if it refuses an action, its
 * message is shown here.
 */
export function BookDrawer({ bookId, onClose }: { bookId: number; onClose: () => void }) {
  const books = useBooks()
  const loans = useLoans()
  const members = useMembers()
  const toast = useToast()
  const repair = useRepair()
  const markLost = useMarkLost()
  const markDamaged = useMarkDamaged()
  const remove = useRemoveBook()
  const [error, setError] = useState<string | null>(null)
  const [confirmingRemove, setConfirmingRemove] = useState(false)
  const [lending, setLending] = useState(false)

  const book = books.data?.find((b) => b.id === bookId)
  const busy = repair.isPending || markLost.isPending || markDamaged.isPending || remove.isPending

  /** Runs one write; shows a toast on success or the server's message on failure. */
  async function run(write: (id: number) => Promise<unknown>, done: string) {
    setError(null)
    try {
      await write(bookId)
      toast(done)
      return true
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      return false
    }
  }

  if (!book) {
    return (
      <Drawer
        title={books.isPending ? 'Loading…' : 'Book not found'}
        eyebrow={`Book #${bookId}`}
        onClose={onClose}
      >
        {!books.isPending && <p className="mt-2 text-sm text-fg-muted">It may have been removed.</p>}
      </Drawer>
    )
  }

  const history = (loans.data ?? [])
    .filter((loan) => loan.book_id === bookId)
    .sort((a, b) => b.loan_date.localeCompare(a.loan_date))
  const openLoan = history.find((loan) => loan.return_date === null)
  const memberById = new Map((members.data ?? []).map((m) => [m.id, m]))
  const canRepair = book.status === 'damaged'
  const canDamage = book.status === 'available'
  const canLose = book.status === 'available' || book.status === 'damaged'
  const canLend = book.status === 'available'

  const footer = confirmingRemove ? (
    <>
      <span className="flex-1 text-[13px] text-fg-muted">Remove “{book.title}” for good?</span>
      <Button onClick={() => setConfirmingRemove(false)}>Cancel</Button>
      <Button
        variant="danger"
        icon={Trash2}
        disabled={busy}
        onClick={async () => {
          setConfirmingRemove(false)
          if (await run(remove.mutateAsync, `Removed ${book.title}`)) onClose()
        }}
      >
        Remove
      </Button>
    </>
  ) : (
    <Button variant="danger" icon={Trash2} disabled={busy} onClick={() => setConfirmingRemove(true)}>
      Remove book
    </Button>
  )

  return (
    <Drawer
      title={book.title}
      eyebrow={
        <>
          Book <span className="font-mono text-xs text-fg-subtle">#{book.id}</span>
        </>
      }
      onClose={onClose}
      footer={footer}
    >
      <p className="mt-1 text-sm text-fg-muted">
        {book.author} · {book.year} · {book.pages} pages
      </p>

      {(canRepair || canDamage || canLose || canLend || openLoan) && (
        <div className="mt-5 flex flex-wrap gap-2">
          {canLend && (
            <Button variant="primary" icon={ArrowLeftRight} disabled={busy} onClick={() => setLending(true)}>
              Lend
            </Button>
          )}
          {openLoan && <ReturnButton loanId={openLoan.id} title={book.title} variant="primary" />}
          {canRepair && (
            <Button
              variant="primary"
              icon={Wrench}
              disabled={busy}
              onClick={() => run(repair.mutateAsync, `${book.title} repaired`)}
            >
              Repair
            </Button>
          )}
          {canDamage && (
            <Button
              icon={AlertTriangle}
              disabled={busy}
              onClick={() => run(markDamaged.mutateAsync, `${book.title} marked as damaged`)}
            >
              Mark damaged
            </Button>
          )}
          {canLose && (
            <Button
              icon={SearchX}
              disabled={busy}
              onClick={() => run(markLost.mutateAsync, `${book.title} marked as lost`)}
            >
              Mark lost
            </Button>
          )}
        </div>
      )}

      {/* Only when there is something to say: an empty box would leave a gap. */}
      {(error || book.status !== 'available') && (
        <div className="mt-5 flex flex-col gap-3">
          {error && (
            <Callout tone="danger" title="That didn't work">
              {error}
            </Callout>
          )}
          <StatusCallout
            book={book}
            openLoan={openLoan}
            member={openLoan && memberById.get(openLoan.member_id)}
          />
        </div>
      )}

      <section className="mt-6">
        <h3 className="mb-2.5 text-[13px] font-semibold">Details</h3>
        <dl className="overflow-hidden rounded-lg border border-line text-[13px]">
          <DetailRow label="ID">
            <span className="font-mono">#{book.id}</span>
          </DetailRow>
          <DetailRow label="Author">{book.author}</DetailRow>
          <DetailRow label="Year">
            <span className="font-mono">{book.year}</span>
          </DetailRow>
          <DetailRow label="Pages">
            <span className="font-mono">{book.pages}</span>
          </DetailRow>
          <DetailRow label="Status">
            <StatusBadge status={book.status} />
          </DetailRow>
        </dl>
      </section>

      <section className="mt-6">
        <h3 className="mb-2.5 text-[13px] font-semibold">
          Loan history <span className="font-normal text-fg-subtle">{history.length}</span>
        </h3>
        {history.length === 0 ? (
          <p className="text-[13px] text-fg-muted">This book has never been lent.</p>
        ) : (
          <ul className="flex flex-col gap-1">
            {history.map((loan) => (
              <LoanItem key={loan.id} loan={loan} member={memberById.get(loan.member_id)} />
            ))}
          </ul>
        )}
      </section>
      {lending && <LendDialog bookId={book.id} onClose={() => setLending(false)} />}
    </Drawer>
  )
}

/** Explains why some actions are missing for the book's current state. */
function StatusCallout({ book, openLoan, member }: { book: Book; openLoan?: Loan; member?: Member }) {
  switch (book.status) {
    case 'borrowed':
      return (
        <Callout tone="info" title={`On loan${member ? ` to ${member.name}` : ''}`}>
          {openLoan && `Due ${formatDate(openLoan.due_date)}. `}It must be returned before its condition can
          change.
        </Callout>
      )
    case 'damaged':
      return (
        <Callout tone="warning" title="Not available for lending">
          This book is damaged. Repair it to make it available again.
        </Callout>
      )
    case 'lost':
      return (
        <Callout tone="warning" title="Marked as lost">
          It can't be lent. Remove it if it won't be found.
        </Callout>
      )
    case 'available':
      return null
  }
}

function DetailRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-3 border-b border-line px-3.5 py-2.5 last:border-b-0">
      <dt className="w-28 shrink-0 text-fg-muted">{label}</dt>
      <dd>{children}</dd>
    </div>
  )
}

function LoanItem({ loan, member }: { loan: Loan; member?: Member }) {
  const name = member?.name ?? `Member #${loan.member_id}`
  const range = loan.return_date
    ? `${formatDate(loan.loan_date)} – ${formatDate(loan.return_date)}`
    : `Since ${formatDate(loan.loan_date)} · due ${formatDate(loan.due_date)}`
  return (
    <li className="flex items-center gap-2.5 py-1.5">
      <Avatar name={name} size={28} />
      <div className="flex flex-1 flex-col">
        <span className="text-[13px] font-medium">{name}</span>
        <span className="text-xs text-fg-muted">{range}</span>
      </div>
      <StatusBadge status={loan.return_date ? 'returned' : 'borrowed'} />
    </li>
  )
}
