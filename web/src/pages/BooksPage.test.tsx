import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { mockApi, renderApp } from '../test/render'

const dune = { id: 1, title: 'Dune', author: 'Frank Herbert', year: 1965, pages: 412, status: 'borrowed' }
const emma = { id: 2, title: 'Emma', author: 'Jane Austen', year: 1815, pages: 474, status: 'available' }
const sapiens = {
  id: 3,
  title: 'Sapiens',
  author: 'Yuval Noah Harari',
  year: 2011,
  pages: 443,
  status: 'damaged',
}

const library = {
  '/health': { status: 'ok', version: '1.1.0' },
  '/books': [dune, emma, sapiens],
  '/books?q=austen': [emma],
  '/books?q=zzz': [],
  '/members': [{ id: 1, name: 'Alice Perera', email: 'alice@example.com', borrow_limit: 3 }],
  '/loans': [
    { id: 1, book_id: 1, member_id: 1, loan_date: '2026-01-01', due_date: '2026-01-15', return_date: null },
  ],
  '/loans/overdue': [],
}

/** The titles in the table body, top to bottom. */
function titles() {
  const body = screen.getAllByRole('rowgroup')[1]
  return within(body)
    .queryAllByRole('row')
    .map((row) => within(row).queryAllByRole('cell')[2]?.textContent) // after the checkbox and ID
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('Books page', () => {
  it('lists books with status and current borrower', async () => {
    mockApi(library)
    renderApp('/books')
    const row = (await screen.findByText('Dune')).closest('tr')!
    expect(row).toHaveTextContent('Frank Herbert')
    expect(row).toHaveTextContent('Borrowed')
    expect(row).toHaveTextContent('Alice Perera')
    expect(screen.getByText('Emma').closest('tr')).toHaveTextContent('—')
    expect(screen.getByText('Showing 3 of 3')).toBeInTheDocument()
  })

  it('filters by view tab and counts each tab', async () => {
    mockApi(library)
    renderApp('/books')
    await screen.findByText('Dune')
    const views = screen.getByRole('navigation', { name: 'Views' })
    expect(within(views).getByRole('button', { name: /On loan/ })).toHaveTextContent('On loan1')

    await userEvent.click(within(views).getByRole('button', { name: /Needs repair/ }))
    expect(titles()).toEqual(['Sapiens'])
    expect(within(views).getByRole('button', { name: /Needs repair/ })).toHaveAttribute(
      'aria-pressed',
      'true',
    )
  })

  it('opens the view named in the URL', async () => {
    mockApi(library)
    renderApp('/books?view=on-loan')
    await screen.findByText('Dune')
    expect(titles()).toEqual(['Dune'])
  })

  it('searches through the API after typing stops', async () => {
    const fetchMock = mockApi(library)
    renderApp('/books')
    await screen.findByText('Dune')
    await userEvent.type(screen.getByLabelText('Filter by title or author'), 'austen')
    await vi.waitFor(() => expect(titles()).toEqual(['Emma']))
    const urls = fetchMock.mock.calls.map((call) => String((call as unknown[])[0]))
    expect(urls.filter((u) => u.startsWith('/api/books?q='))).toEqual(['/api/books?q=austen'])
  })

  it('explains an empty search and clears it', async () => {
    mockApi(library)
    renderApp('/books?q=zzz')
    expect(await screen.findByText('No books match "zzz"')).toBeInTheDocument()
    expect(await screen.findByText('Showing 0 of 3')).toBeInTheDocument() // totals stay the whole library
    await userEvent.click(screen.getByRole('button', { name: 'Clear filters' }))
    expect(await screen.findByText('Dune')).toBeInTheDocument()
  })

  it('has a friendly empty state for a new library', async () => {
    mockApi({ ...library, '/books': [] })
    renderApp('/books')
    expect(await screen.findByText('No books yet')).toBeInTheDocument()
  })

  it('shows the error when books cannot be loaded', async () => {
    mockApi('offline')
    renderApp('/books')
    expect(await screen.findByText("Couldn't load books")).toBeInTheDocument()
    expect(screen.getByText('Cannot reach the Libris server.')).toBeInTheDocument()
  })
})
