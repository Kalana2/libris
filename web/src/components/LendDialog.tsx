import { ArrowLeftRight } from 'lucide-react'
import { type FormEvent, useId, useState } from 'react'

import { useLend } from '../hooks/mutations'
import { useBooks, useMembers } from '../hooks/queries'
import { useToast } from '../hooks/useToast'
import { Button } from './Button'
import { Callout } from './Callout'
import { Field } from './Field'
import { Dialog } from './Overlay'

const SELECT =
  'h-9 rounded-md border border-line bg-surface px-2.5 text-sm outline-none focus:border-accent focus:ring-3 focus:ring-accent/15'

/**
 * Lend a book to a member. Only available books are offered; the server
 * still checks every rule (book exists and is available, member exists).
 */
export function LendDialog({ bookId, onClose }: { bookId?: number; onClose: () => void }) {
  const formId = useId()
  const books = useBooks()
  const members = useMembers()
  const lend = useLend()
  const toast = useToast()
  const available = (books.data ?? []).filter((b) => b.status === 'available')
  const [book, setBook] = useState(bookId ? String(bookId) : '')
  const [member, setMember] = useState('')
  const [date, setDate] = useState('')
  const [error, setError] = useState<string | null>(null)

  async function submit(event: FormEvent) {
    event.preventDefault()
    setError(null)
    try {
      await lend.mutateAsync({ book_id: Number(book), member_id: Number(member), date: date || undefined })
      const title = books.data?.find((b) => b.id === Number(book))?.title ?? `Book #${book}`
      const name = members.data?.find((m) => m.id === Number(member))?.name ?? `member #${member}`
      toast(`Lent ${title} to ${name}`)
      onClose()
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <Dialog
      title="Lend book"
      eyebrow="The loan is due back in 14 days."
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button
            type="submit"
            form={formId}
            variant="primary"
            icon={ArrowLeftRight}
            disabled={lend.isPending || !book || !member}
          >
            {lend.isPending ? 'Lending…' : 'Lend book'}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        {error && (
          <Callout tone="danger" title="Couldn't lend the book">
            {error}
          </Callout>
        )}
        <label className="flex flex-col gap-1.5 text-[13px] font-medium">
          Book
          <select
            className={SELECT}
            required
            autoFocus={!bookId}
            value={book}
            onChange={(e) => setBook(e.target.value)}
          >
            <option value="">Choose an available book…</option>
            {available.map((b) => (
              <option key={b.id} value={b.id}>
                {b.title} · {b.author}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1.5 text-[13px] font-medium">
          Member
          <select
            className={SELECT}
            required
            autoFocus={!!bookId}
            value={member}
            onChange={(e) => setMember(e.target.value)}
          >
            <option value="">Choose a member…</option>
            {(members.data ?? []).map((m) => (
              <option key={m.id} value={m.id}>
                {m.name} · {m.email}
              </option>
            ))}
          </select>
        </label>
        <Field
          label="Loan date"
          type="date"
          value={date}
          onChange={(e) => setDate(e.target.value)}
          hint="Leave empty for today."
        />
      </form>
    </Dialog>
  )
}
