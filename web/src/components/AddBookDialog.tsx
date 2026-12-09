import { Plus } from 'lucide-react'
import { type FormEvent, useId, useState } from 'react'

import type { Book } from '../api/types'
import { useAddBook } from '../hooks/mutations'
import { useToast } from '../hooks/useToast'
import { Button } from './Button'
import { Callout } from './Callout'
import { Field } from './Field'
import { Dialog } from './Overlay'

/**
 * The Add book form. The browser only checks that fields are filled in; the
 * real rules (unique ID, at least one page, non-empty title) are the server's,
 * and its message is shown if it refuses.
 */
export function AddBookDialog({
  nextId,
  onClose,
  onAdded,
}: {
  nextId: number
  onClose: () => void
  onAdded: (book: Book) => void
}) {
  const formId = useId()
  const add = useAddBook()
  const toast = useToast()
  const [form, setForm] = useState({ id: String(nextId), title: '', author: '', year: '', pages: '' })
  const [error, setError] = useState<string | null>(null)

  const set = (field: keyof typeof form) => (e: { target: { value: string } }) =>
    setForm((f) => ({ ...f, [field]: e.target.value }))

  async function submit(event: FormEvent) {
    event.preventDefault()
    setError(null)
    try {
      const book = await add.mutateAsync({
        id: Number(form.id),
        title: form.title,
        author: form.author,
        year: Number(form.year),
        pages: Number(form.pages),
      })
      toast(`Added ${book.title}`)
      onAdded(book)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <Dialog
      title="Add book"
      eyebrow="Add a new book to the collection."
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button type="submit" form={formId} variant="primary" icon={Plus} disabled={add.isPending}>
            {add.isPending ? 'Adding…' : 'Add book'}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        {error && (
          <Callout tone="danger" title="Couldn't add the book">
            {error}
          </Callout>
        )}
        <Field
          label="Book ID"
          type="number"
          required
          value={form.id}
          onChange={set('id')}
          hint="Must be unique in the collection."
        />
        <Field
          label="Title"
          required
          autoFocus
          value={form.title}
          onChange={set('title')}
          placeholder="Project Hail Mary"
        />
        <Field label="Author" required value={form.author} onChange={set('author')} placeholder="Andy Weir" />
        <div className="grid grid-cols-2 gap-4">
          <Field
            label="Year"
            type="number"
            required
            value={form.year}
            onChange={set('year')}
            placeholder="2021"
          />
          <Field
            label="Pages"
            type="number"
            required
            value={form.pages}
            onChange={set('pages')}
            placeholder="476"
          />
        </div>
      </form>
    </Dialog>
  )
}
