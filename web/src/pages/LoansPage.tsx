import { AlertTriangle, ArrowLeftRight, Inbox } from 'lucide-react'
import { type ReactNode, useMemo, useState } from 'react'
import { Link, useSearchParams } from 'react-router'

import type { Book, Loan, Member } from '../api/types'
import { Avatar } from '../components/Avatar'
import { Button } from '../components/Button'
import { LendDialog } from '../components/LendDialog'
import { PageHeader } from '../components/PageHeader'
import { ReturnButton } from '../components/ReturnButton'
import { StatusBadge } from '../components/StatusBadge'
import { PageTitle, SkeletonRows, Table, TableMessage, Th, ViewTabs } from '../components/Table'
import { useBooks, useLoans, useMembers, useOverdue } from '../hooks/queries'
import { formatDate } from '../lib/format'
import {
  LOAN_VIEWS,
  type LoanState,
  type LoanView,
  compareLoans,
  countLoanViews,
  inLoanView,
  loanState,
  parseLoanView,
} from '../lib/loans'

const COLS = 7

/**
 * Every loan, with tabs for open, overdue and returned ones. The sidebar's
 * "Overdue" entry is the same page opened on the Overdue tab.
 */
export function LoansPage({ defaultView, title }: { defaultView: LoanView; title: string }) {
  const [params, setParams] = useSearchParams()
  const view = parseLoanView(params.get('view'), defaultView)
  const [lending, setLending] = useState(false)

  const loans = useLoans()
  const overdue = useOverdue()
  const books = useBooks()
  const members = useMembers()

  const daysLate = useMemo(
    () => new Map((overdue.data ?? []).map((o) => [o.id, o.days_overdue])),
    [overdue.data],
  )
  const overdueIds = useMemo(() => new Set(daysLate.keys()), [daysLate])
  const bookById = useMemo(() => new Map((books.data ?? []).map((b) => [b.id, b])), [books.data])
  const memberById = useMemo(() => new Map((members.data ?? []).map((m) => [m.id, m])), [members.data])

  const all = useMemo(
    () => (loans.data ?? []).map((loan) => ({ loan, state: loanState(loan, overdueIds) })),
    [loans.data, overdueIds],
  )
  const counts = useMemo(() => countLoanViews(all.map((x) => x.state)), [all])
  const rows = all.filter((x) => inLoanView(x.state, view)).sort((a, b) => compareLoans(a.loan, b.loan))

  function setView(id: LoanView) {
    setParams(id === defaultView ? {} : { view: id }, { replace: true })
  }

  let body: ReactNode
  if (loans.isPending) {
    body = <SkeletonRows cols={COLS} />
  } else if (loans.isError) {
    body = (
      <TableMessage cols={COLS} icon={AlertTriangle} title="Couldn't load loans">
        {loans.error.message}
      </TableMessage>
    )
  } else if (rows.length === 0) {
    body = (
      <TableMessage
        cols={COLS}
        icon={Inbox}
        title={view === 'overdue' ? 'Nothing is overdue' : 'No loans here'}
      >
        {view === 'overdue' ? 'Every open loan is within its due date.' : 'Lent books will appear here.'}
      </TableMessage>
    )
  } else {
    body = rows.map(({ loan, state }) => (
      <LoanRow
        key={loan.id}
        loan={loan}
        state={state}
        daysLate={daysLate.get(loan.id)}
        book={bookById.get(loan.book_id)}
        member={memberById.get(loan.member_id)}
      />
    ))
  }

  return (
    <>
      <PageHeader crumbs={['Library', title]}>
        <Button variant="primary" icon={ArrowLeftRight} onClick={() => setLending(true)}>
          Lend book
        </Button>
      </PageHeader>

      <PageTitle title={title} count={loans.data ? counts[view] : undefined}>
        <ViewTabs
          views={LOAN_VIEWS}
          active={view}
          counts={loans.data && overdue.data ? counts : undefined}
          onChange={setView}
        />
      </PageTitle>

      <Table
        head={
          <>
            <Th className="w-[76px] pl-5">Loan</Th>
            <Th>Book</Th>
            <Th className="w-[200px]">Member</Th>
            <Th className="w-[120px]">Lent</Th>
            <Th className="w-[170px]">Due</Th>
            <Th className="w-[120px]">Status</Th>
            <Th className="w-[120px] pr-5" />
          </>
        }
      >
        {body}
      </Table>

      {lending && <LendDialog onClose={() => setLending(false)} />}
    </>
  )
}

function LoanRow({
  loan,
  state,
  daysLate,
  book,
  member,
}: {
  loan: Loan
  state: LoanState
  daysLate?: number
  book?: Book
  member?: Member
}) {
  const title = book?.title ?? `Book #${loan.book_id}`
  const name = member?.name ?? `Member #${loan.member_id}`
  return (
    <tr className="h-11 border-b border-line hover:bg-hover">
      <td className="px-2 pl-5 font-mono text-xs text-fg-subtle">#{loan.id}</td>
      <td className="max-w-0 truncate px-2 font-medium">
        <Link to={`/books?book=${loan.book_id}`} className="hover:underline">
          {title}
        </Link>
      </td>
      <td className="px-2">
        <span className="flex items-center gap-2 text-fg-muted">
          <Avatar name={name} />
          {name}
        </span>
      </td>
      <td className="px-2 text-fg-muted">{formatDate(loan.loan_date)}</td>
      <td className="px-2 text-fg-muted">
        {formatDate(loan.due_date)}
        {daysLate !== undefined && (
          <span className="ml-2 text-xs font-medium text-danger">{daysLate}d late</span>
        )}
      </td>
      <td className="px-2">
        <StatusBadge status={state} />
      </td>
      <td className="px-2 pr-5 text-right">
        {state !== 'returned' && <ReturnButton loanId={loan.id} title={title} />}
        {loan.return_date && <span className="text-xs text-fg-subtle">{formatDate(loan.return_date)}</span>}
      </td>
    </tr>
  )
}
