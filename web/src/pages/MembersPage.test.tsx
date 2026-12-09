import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { Reply, mockApi, renderApp, requests } from '../test/render'

const alice = { id: 1, name: 'Alice Perera', email: 'alice@example.com', borrow_limit: 3 }
const bob = { id: 2, name: 'Bob Silva', email: 'bob@example.com', borrow_limit: 3 }
const loan = (id: number, member: number, returned: string | null = null) => ({
  id,
  book_id: id,
  member_id: member,
  loan_date: '2026-01-01',
  due_date: '2026-01-15',
  return_date: returned,
})

const library = {
  '/health': { status: 'ok', version: '1.1.0' },
  '/books': [],
  '/members': [alice, bob],
  '/loans': [loan(1, 1), loan(2, 1), loan(3, 2, '2026-01-10')],
  '/loans/overdue': [{ ...loan(1, 1), days_overdue: 4 }],
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('Members page', () => {
  it('shows open loans against the limit and overdue loans', async () => {
    mockApi(library)
    renderApp('/members')
    const aliceRow = (await screen.findByText('Alice Perera')).closest('tr')!
    await vi.waitFor(() => expect(aliceRow).toHaveTextContent('2 / 3'))
    expect(within(aliceRow).getByRole('link', { name: '1 overdue' })).toHaveAttribute('href', '/overdue')
    const bobRow = screen.getByText('Bob Silva').closest('tr')!
    expect(bobRow).toHaveTextContent('0 / 3') // the returned loan doesn't count
    expect(bobRow).toHaveTextContent('—')
  })

  it('registers a member with the next free ID', async () => {
    const fetchMock = mockApi({
      ...library,
      'POST /members': new Reply(201, { id: 3, name: 'Nimal', email: 'nimal@example.com', borrow_limit: 3 }),
    })
    renderApp('/members')
    await userEvent.click(await screen.findByRole('button', { name: 'Add member' }))
    const dialog = await screen.findByRole('dialog', { name: 'Add member' })
    expect(within(dialog).getByLabelText('Member ID')).toHaveValue(3)
    await userEvent.type(within(dialog).getByLabelText('Name'), 'Nimal')
    await userEvent.type(within(dialog).getByLabelText('Email'), 'nimal@example.com')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Add member' }))

    expect(await screen.findByRole('status')).toHaveTextContent('Registered Nimal')
    expect(requests(fetchMock)).toContainEqual([
      'POST',
      '/api/members',
      { id: 3, name: 'Nimal', email: 'nimal@example.com' },
    ])
  })

  it("shows the server's email rule when it refuses", async () => {
    mockApi({
      ...library,
      'POST /members': new Reply(422, { error: 'invalid_email', message: "email must contain '@'" }),
    })
    renderApp('/members')
    await userEvent.click(await screen.findByRole('button', { name: 'Add member' }))
    const dialog = await screen.findByRole('dialog', { name: 'Add member' })
    await userEvent.type(within(dialog).getByLabelText('Name'), 'Nimal')
    await userEvent.type(within(dialog).getByLabelText('Email'), 'nimal')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Add member' }))
    expect(await within(dialog).findByRole('alert')).toHaveTextContent("email must contain '@'")
  })

  it('has an empty state', async () => {
    mockApi({ ...library, '/members': [] })
    renderApp('/members')
    expect(await screen.findByText('No members yet')).toBeInTheDocument()
  })
})
