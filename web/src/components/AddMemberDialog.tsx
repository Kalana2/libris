import { UserPlus } from 'lucide-react'
import { type FormEvent, useId, useState } from 'react'

import { useAddMember } from '../hooks/mutations'
import { useToast } from '../hooks/useToast'
import { Button } from './Button'
import { Callout } from './Callout'
import { Field } from './Field'
import { Dialog } from './Overlay'

/** Register a member. Name and email rules are the server's (`Member::new`). */
export function AddMemberDialog({ nextId, onClose }: { nextId: number; onClose: () => void }) {
  const formId = useId()
  const add = useAddMember()
  const toast = useToast()
  const [form, setForm] = useState({ id: String(nextId), name: '', email: '' })
  const [error, setError] = useState<string | null>(null)

  const set = (field: keyof typeof form) => (e: { target: { value: string } }) =>
    setForm((f) => ({ ...f, [field]: e.target.value }))

  async function submit(event: FormEvent) {
    event.preventDefault()
    setError(null)
    try {
      const member = await add.mutateAsync({ id: Number(form.id), name: form.name, email: form.email })
      toast(`Registered ${member.name}`)
      onClose()
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <Dialog
      title="Add member"
      eyebrow="Register someone who can borrow books."
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button type="submit" form={formId} variant="primary" icon={UserPlus} disabled={add.isPending}>
            {add.isPending ? 'Adding…' : 'Add member'}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        {error && (
          <Callout tone="danger" title="Couldn't add the member">
            {error}
          </Callout>
        )}
        <Field
          label="Member ID"
          type="number"
          required
          value={form.id}
          onChange={set('id')}
          hint="Must be unique."
        />
        <Field
          label="Name"
          required
          autoFocus
          value={form.name}
          onChange={set('name')}
          placeholder="Alice Perera"
        />
        {/* type="text", not "email": the server's email rule is the one that counts. */}
        <Field
          label="Email"
          required
          value={form.email}
          onChange={set('email')}
          placeholder="alice@example.com"
        />
      </form>
    </Dialog>
  )
}
