import { screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { todayIso } from '../lib/format'
import { mockApi, renderApp } from '../test/render'

/** A date `days` from today, as the API writes it. */
function inDays(days: number): string {
  const d = new Date()
  d.setDate(d.getDate() + days)
  return todayIso(d)
}

const book = (id: number, title: string, status: string) => ({
  id,
  title,
  author: 'Someone',
  year: 2000,
  pages: 100,
  status,
})
const loan = (id: number, bookId: number, member: number, due: string, returned: string | null = null) => ({
  id,
  book_id: bookId,
  member_id: member,
  loan_date: '2026-01-01',
  due_date: due,
  return_date: returned,
})

const library = {
  '/health': { status: 'ok', version: '1.1.0' },
  '/books': [
    book(1, 'Dune', 'borrowed'),
    book(2, 'Emma', 'borrowed'),
    book(3, 'Sapiens', 'damaged'),
    book(4, 'Clean Code', 'available'),
    book(5, 'Design Patterns', 'borrowed'),
  ],
  '/members': [
    { id: 1, name: 'Alice Perera', email: 'a@x.com', borrow_limit: 3 },
    { id: 2, name: 'Bob Silva', email: 'b@x.com', borrow_limit: 3 },
  ],
  '/loans': [
    loan(1, 1, 1, inDays(-17)), // overdue
    loan(2, 2, 2, inDays(2)), // due soon
    loan(3, 5, 1, inDays(30)), // not due soon
    loan(4, 4, 2, inDays(-40), inDays(-41)), // returned
  ],
  '/loans/overdue': [{ ...loan(1, 1, 1, inDays(-17)), days_overdue: 17 }],
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('Dashboard', () => {
  it('leads with what needs attention', async () => {
    mockApi(library)
    renderApp('/')
    expect(await screen.findByText(/1 loan needs your attention/)).toBeInTheDocument()
  })

  it('shows the key numbers', async () => {
    mockApi(library)
    renderApp('/')
    const numbers = screen.getByRole('region', { name: 'Key numbers' })
    await vi.waitFor(() => expect(numbers).toHaveTextContent('Total books5'))
    expect(numbers).toHaveTextContent('1 available')
    expect(numbers).toHaveTextContent('On loan3') // open loans only
    expect(numbers).toHaveTextContent('60% of the collection')
    expect(numbers).toHaveTextContent('Overdue1')
    expect(numbers).toHaveTextContent('2 borrowing now')
  })

  it('lists overdue loans and those due within a week, each with Return', async () => {
    mockApi(library)
    renderApp('/')
    const overdue = await screen.findByRole('region', { name: 'Overdue' })
    expect(await within(overdue).findByText('Dune')).toBeInTheDocument()
    expect(overdue).toHaveTextContent('17 days late')
    expect(within(overdue).getByRole('button', { name: 'Return' })).toBeInTheDocument()

    const soon = screen.getByRole('region', { name: 'Due this week' })
    await vi.waitFor(() => expect(within(soon).getByText('Emma')).toBeInTheDocument())
    expect(soon).toHaveTextContent('in 2 days')
    expect(soon).not.toHaveTextContent('Design Patterns') // due in 30 days
  })

  it('breaks the collection down by status, linking to each view', async () => {
    mockApi(library)
    renderApp('/')
    const collection = screen.getByRole('region', { name: 'Collection' })
    const repair = await within(collection).findByRole('link', { name: /Needs repair/ })
    expect(repair).toHaveAttribute('href', '/books?view=repair')
    // The link renders before the books load, so wait for the real count.
    await vi.waitFor(() => expect(repair).toHaveTextContent('Needs repair1'))
  })

  it('says so when everything is on time', async () => {
    mockApi({ ...library, '/loans/overdue': [] })
    renderApp('/')
    expect(await screen.findByText(/every loan is on time/)).toBeInTheDocument()
    expect(screen.getByText('Nothing is overdue.')).toBeInTheDocument()
  })

  it('shows recent activity: who did what, newest first', async () => {
    const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString()
    mockApi({
      ...library,
      '/events?limit=8': [
        {
          at: minutesAgo(5),
          actor: 'alice',
          action: 'book.lent',
          subject: 'book 1 "Dune" to member 1 "Alice Perera" (loan 1)',
        },
        {
          at: minutesAgo(120),
          actor: 'alice (token "script")',
          action: 'book.damaged',
          subject: 'book 3 "Sapiens"',
        },
      ],
    })
    renderApp('/')
    const activity = screen.getByRole('region', { name: 'Recent activity' })
    const items = await within(activity).findAllByRole('listitem')
    expect(items).toHaveLength(2)
    expect(items[0]).toHaveTextContent('alice lent book 1 "Dune" to member 1 "Alice Perera" (loan 1)')
    expect(items[0]).toHaveTextContent('5 min ago')
    expect(items[1]).toHaveTextContent('alice (token "script") marked damaged book 3 "Sapiens"')
    expect(items[1]).toHaveTextContent('2 h ago')
  })

  it('says so when nothing has changed yet', async () => {
    mockApi(library)
    renderApp('/')
    const activity = screen.getByRole('region', { name: 'Recent activity' })
    expect(await within(activity).findByText('No changes yet.')).toBeInTheDocument()
  })
})
