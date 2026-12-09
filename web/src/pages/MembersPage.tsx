import { AlertTriangle, UserPlus, Users } from 'lucide-react'
import { type ReactNode, useMemo, useState } from 'react'
import { Link } from 'react-router'

import type { Member } from '../api/types'
import { AddMemberDialog } from '../components/AddMemberDialog'
import { Avatar } from '../components/Avatar'
import { Button } from '../components/Button'
import { PageHeader } from '../components/PageHeader'
import { PageTitle, SkeletonRows, Table, TableMessage, Th } from '../components/Table'
import { useLoans, useMembers, useOverdue } from '../hooks/queries'

const COLS = 5

/** Everyone who can borrow, with what they have out right now. */
export function MembersPage() {
  const members = useMembers()
  const loans = useLoans()
  const overdue = useOverdue()
  const [adding, setAdding] = useState(false)

  // Open and overdue loans per member, from the lists the API already sent.
  const onLoan = useMemo(
    () => countBy((loans.data ?? []).filter((l) => l.return_date === null)),
    [loans.data],
  )
  const late = useMemo(() => countBy(overdue.data ?? []), [overdue.data])
  const nextId = Math.max(0, ...(members.data ?? []).map((m) => m.id)) + 1

  let body: ReactNode
  if (members.isPending) {
    body = <SkeletonRows cols={COLS} />
  } else if (members.isError) {
    body = (
      <TableMessage cols={COLS} icon={AlertTriangle} title="Couldn't load members">
        {members.error.message}
      </TableMessage>
    )
  } else if (members.data.length === 0) {
    body = (
      <TableMessage cols={COLS} icon={Users} title="No members yet">
        Register someone to start lending books.
      </TableMessage>
    )
  } else {
    body = members.data.map((member) => (
      <MemberRow
        key={member.id}
        member={member}
        onLoan={onLoan.get(member.id) ?? 0}
        overdue={late.get(member.id) ?? 0}
      />
    ))
  }

  return (
    <>
      <PageHeader crumbs={['Library', 'Members']}>
        <Button variant="primary" icon={UserPlus} onClick={() => setAdding(true)}>
          Add member
        </Button>
      </PageHeader>
      <PageTitle title="Members" count={members.data?.length} />
      <Table
        head={
          <>
            <Th className="w-[76px] pl-5">ID</Th>
            <Th>Name</Th>
            <Th className="w-[280px]">Email</Th>
            <Th className="w-[160px]">On loan</Th>
            <Th className="w-[140px] pr-5">Overdue</Th>
          </>
        }
      >
        {body}
      </Table>
      {adding && <AddMemberDialog nextId={nextId} onClose={() => setAdding(false)} />}
    </>
  )
}

function countBy(loans: { member_id: number }[]): Map<number, number> {
  const counts = new Map<number, number>()
  for (const loan of loans) counts.set(loan.member_id, (counts.get(loan.member_id) ?? 0) + 1)
  return counts
}

function MemberRow({ member, onLoan, overdue }: { member: Member; onLoan: number; overdue: number }) {
  return (
    <tr className="h-11 border-b border-line hover:bg-hover">
      <td className="px-2 pl-5 font-mono text-xs text-fg-subtle">#{member.id}</td>
      <td className="px-2">
        <span className="flex items-center gap-2 font-medium">
          <Avatar name={member.name} size={24} />
          {member.name}
        </span>
      </td>
      <td className="truncate px-2 text-fg-muted">{member.email}</td>
      <td className="px-2">
        <span className="font-mono text-fg-muted">
          {onLoan} <span className="text-fg-subtle">/ {member.borrow_limit}</span>
        </span>
        {/* A gauge of the borrowing limit: how close they are to it. */}
        <span className="ml-2 inline-block h-1.5 w-16 overflow-hidden rounded-full bg-subtle align-middle">
          <span
            className="block h-full rounded-full bg-accent"
            style={{ width: `${Math.min(100, (onLoan / member.borrow_limit) * 100)}%` }}
          />
        </span>
      </td>
      <td className="px-2 pr-5">
        {overdue > 0 ? (
          <Link to="/overdue" className="font-medium text-danger hover:underline">
            {overdue} overdue
          </Link>
        ) : (
          <span className="text-fg-subtle">—</span>
        )}
      </td>
    </tr>
  )
}
