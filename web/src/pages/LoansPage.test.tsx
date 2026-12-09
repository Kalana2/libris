import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { Reply, mockApi, renderApp, requests } from '../test/render'

const book = (id: number, title: string, status: string) => ({
  id,
  title,
  author: 'Someone',
  year: 2000,
  pages: 100,
  status,
})
const loan = (id: number, bookId: number, due: string, returned: string | null = null) => ({
  id,
  book_id: bookId,
  member_id: 1,
  loan_date: '2026-01-01',
  due_date: due,
  return_date: returned,
})

const library = {
  '/health': { status: 'ok', version: '1.1.0' },
  '/books': [book(1, 'Dune', 'borrowed'), book(2, 'Emma', 'borrowed'), book(3, 'Sapiens', 'available')],
  '/members': [{ id: 1, name: 'Alice Perera', email: 'alice@example.com', borrow_limit: 3 }],
  '/loans': [loan(1, 1, '2026-01-15'), loan(2, 2, '2099-01-15'), loan(3, 3, '2025-12-01', '2025-11-20')],
  '/loans/overdue': [{ ...loan(1, 1, '2026-01-15'), days_overdue: 17 }],
}

/** The book titles in the table body, top to bottom. */
function titles() {
  const body = screen.getAllByRole('rowgroup')[1]
  return within(body)
    .queryAllByRole('link')
    .map((a) => a.textContent)
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('Loans page', () => {
  it('lists open loans by due date with overdue ones marked', async () => {
    mockApi(library)
    renderApp('/loans')
    await vi.waitFor(() => expect(titles()).toEqual(['Dune', 'Emma']))
    const dune = screen.getByRole('link', { name: 'Dune' }).closest('tr')!
    expect(dune).toHaveTextContent('Overdue')
    expect(dune).toHaveTextContent('17d late')
    expect(screen.getByRole('link', { name: 'Emma' }).closest('tr')).toHaveTextContent('Borrowed')
  })

  it('switches between open, returned and all loans', async () => {
    mockApi(library)
    renderApp('/loans')
    const views = await screen.findByRole('navigation', { name: 'Views' })
    await vi.waitFor(() =>
      expect(within(views).getByRole('button', { name: /Open/ })).toHaveTextContent('Open2'),
    )
    await userEvent.click(within(views).getByRole('button', { name: /Returned/ }))
    expect(titles()).toEqual(['Sapiens'])
    await userEvent.click(within(views).getByRole('button', { name: /All loans/ }))
    expect(titles()).toHaveLength(3)
  })

  it('opens on the Overdue tab from the Overdue page', async () => {
    mockApi(library)
    renderApp('/overdue')
    await vi.waitFor(() => expect(titles()).toEqual(['Dune']))
    expect(screen.getByRole('navigation', { name: 'Breadcrumb' })).toHaveTextContent('LibraryOverdue')
  })

  it('returns a loan from its row', async () => {
    const fetchMock = mockApi({ ...library, 'POST /loans/1/return': loan(1, 1, '2026-01-15', '2026-12-09') })
    renderApp('/loans')
    const dune = (await screen.findByRole('link', { name: 'Dune' })).closest('tr')!
    await userEvent.click(within(dune).getByRole('button', { name: 'Return' }))
    expect(await screen.findByRole('status')).toHaveTextContent('Dune returned')
    expect(requests(fetchMock)).toContainEqual(['POST', '/api/loans/1/return', {}])
  })
})

describe('lending', () => {
  it('lends from the book drawer with the book already chosen', async () => {
    const fetchMock = mockApi({ ...library, 'POST /loans': new Reply(201, loan(4, 3, '2026-12-23')) })
    renderApp('/books?book=3')
    const drawer = await screen.findByRole('dialog', { name: 'Sapiens' })
    await userEvent.click(within(drawer).getByRole('button', { name: 'Lend' }))

    const dialog = await screen.findByRole('dialog', { name: 'Lend book' })
    expect(within(dialog).getByLabelText('Book')).toHaveValue('3')
    expect(within(dialog).getByLabelText('Member')).toHaveFocus()
    await userEvent.selectOptions(within(dialog).getByLabelText('Member'), 'Alice Perera · alice@example.com')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Lend book' }))

    expect(await screen.findByRole('status')).toHaveTextContent('Lent Sapiens to Alice Perera')
    expect(requests(fetchMock)).toContainEqual(['POST', '/api/loans', { book_id: 3, member_id: 1 }])
  })

  it('closes only the top overlay on Escape', async () => {
    mockApi(library)
    renderApp('/books?book=3')
    const drawer = await screen.findByRole('dialog', { name: 'Sapiens' })
    await userEvent.click(within(drawer).getByRole('button', { name: 'Lend' }))
    await screen.findByRole('dialog', { name: 'Lend book' })

    await userEvent.keyboard('{Escape}')
    expect(screen.queryByRole('dialog', { name: 'Lend book' })).toBeNull()
    expect(screen.getByRole('dialog', { name: 'Sapiens' })).toBeInTheDocument()
  })

  it("shows the server's reason in the lend dialog", async () => {
    mockApi({
      ...library,
      'POST /loans': new Reply(409, { error: 'book_already_borrowed', message: 'book is already borrowed' }),
    })
    renderApp('/loans')
    await userEvent.click(await screen.findByRole('button', { name: 'Lend book' }))
    const dialog = await screen.findByRole('dialog', { name: 'Lend book' })
    await userEvent.selectOptions(within(dialog).getByLabelText('Book'), 'Sapiens · Someone')
    await userEvent.selectOptions(within(dialog).getByLabelText('Member'), 'Alice Perera · alice@example.com')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Lend book' }))
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('book is already borrowed')
  })
})
