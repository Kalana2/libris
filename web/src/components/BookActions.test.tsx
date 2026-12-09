import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { Reply, mockApi, renderApp, requests } from '../test/render'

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
  '/members': [{ id: 1, name: 'Alice Perera', email: 'alice@example.com', borrow_limit: 3 }],
  '/loans': [
    { id: 1, book_id: 1, member_id: 1, loan_date: '2026-01-01', due_date: '2026-01-15', return_date: null },
    {
      id: 2,
      book_id: 3,
      member_id: 1,
      loan_date: '2025-11-02',
      due_date: '2025-11-16',
      return_date: '2025-11-10',
    },
  ],
  '/loans/overdue': [],
}

afterEach(() => {
  vi.unstubAllGlobals()
})

async function openBook(title: string) {
  await userEvent.click(await screen.findByRole('button', { name: title }))
  return screen.findByRole('dialog', { name: title })
}

describe('book drawer', () => {
  it('opens from the table with details and loan history', async () => {
    mockApi(library)
    renderApp('/books')
    const drawer = await openBook('Sapiens')
    expect(drawer).toHaveTextContent('Yuval Noah Harari · 2011 · 443 pages')
    expect(drawer).toHaveTextContent('Not available for lending')
    expect(drawer).toHaveTextContent('Nov 2, 2025 – Nov 10, 2025')
    expect(within(drawer).getByRole('button', { name: 'Repair' })).toBeInTheDocument()
    expect(within(drawer).queryByRole('button', { name: 'Mark damaged' })).toBeNull()

    await userEvent.keyboard('{Escape}')
    expect(screen.queryByRole('dialog')).toBeNull()
  })

  it('opens the book named in the URL', async () => {
    mockApi(library)
    renderApp('/books?book=1')
    const drawer = await screen.findByRole('dialog', { name: 'Dune' })
    expect(drawer).toHaveTextContent('On loan to Alice Perera')
    expect(drawer).toHaveTextContent('Due Jan 15, 2026')
  })

  it('repairs a damaged book and confirms with a toast', async () => {
    const fetchMock = mockApi({ ...library, 'POST /books/3/repair': { ...sapiens, status: 'available' } })
    renderApp('/books')
    const drawer = await openBook('Sapiens')
    await userEvent.click(within(drawer).getByRole('button', { name: 'Repair' }))
    expect(await screen.findByRole('status')).toHaveTextContent('Sapiens repaired')
    expect(requests(fetchMock)).toContainEqual(['POST', '/api/books/3/repair', undefined])
  })

  it("shows the server's reason when it refuses an action", async () => {
    mockApi({
      ...library,
      'DELETE /books/1': new Reply(409, { error: 'book_still_borrowed', message: 'book 1 is still on loan' }),
    })
    renderApp('/books')
    const drawer = await openBook('Dune')
    await userEvent.click(within(drawer).getByRole('button', { name: 'Remove book' }))
    await userEvent.click(within(drawer).getByRole('button', { name: 'Remove' }))
    expect(await within(drawer).findByRole('alert')).toHaveTextContent('book 1 is still on loan')
    expect(screen.getByRole('dialog', { name: 'Dune' })).toBeInTheDocument()
  })
})

describe('add book dialog', () => {
  async function fillIn(fields: Record<string, string>) {
    await userEvent.click(await screen.findByRole('button', { name: 'Add book' }))
    const dialog = await screen.findByRole('dialog', { name: 'Add book' })
    for (const [label, value] of Object.entries(fields)) {
      const input = within(dialog).getByLabelText(label)
      await userEvent.clear(input)
      await userEvent.type(input, value)
    }
    await userEvent.click(within(dialog).getByRole('button', { name: 'Add book' }))
    return dialog
  }

  it('adds a book, suggests the next ID and opens the new book', async () => {
    let books = [dune, emma, sapiens]
    const fetchMock = mockApi({
      ...library,
      '/books': () => books,
      'POST /books': (body: typeof dune) => {
        books = [...books, { ...body, status: 'available' }]
        return new Reply(201, { ...body, status: 'available' })
      },
    })
    renderApp('/books')
    await fillIn({ Title: 'Project Hail Mary', Author: 'Andy Weir', Year: '2021', Pages: '476' })

    expect(await screen.findByRole('status')).toHaveTextContent('Added Project Hail Mary')
    expect(requests(fetchMock)).toContainEqual([
      'POST',
      '/api/books',
      { id: 4, title: 'Project Hail Mary', author: 'Andy Weir', year: 2021, pages: 476 },
    ])
    expect(await screen.findByRole('dialog', { name: 'Project Hail Mary' })).toBeInTheDocument()
  })

  it('keeps the form open with the server message on a rule error', async () => {
    mockApi({
      ...library,
      'POST /books': new Reply(422, { error: 'invalid_pages', message: 'book must have at least one page' }),
    })
    renderApp('/books')
    const dialog = await fillIn({ Title: 'Empty', Author: 'Nobody', Year: '2020', Pages: '0' })
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('book must have at least one page')
    expect(within(dialog).getByLabelText('Title')).toHaveValue('Empty')
  })
})

describe('focus', () => {
  it('puts the cursor in the Title field and returns focus when the dialog closes', async () => {
    mockApi(library)
    renderApp('/books')
    const opener = await screen.findByRole('button', { name: 'Add book' })
    await userEvent.click(opener)
    const dialog = await screen.findByRole('dialog', { name: 'Add book' })
    expect(within(dialog).getByLabelText('Title')).toHaveFocus()
    await userEvent.keyboard('{Escape}')
    expect(opener).toHaveFocus()
  })

  it('focuses the drawer panel itself, not its first button', async () => {
    mockApi(library)
    renderApp('/books')
    const drawer = await openBook('Emma')
    expect(drawer).toHaveFocus()
  })
})
