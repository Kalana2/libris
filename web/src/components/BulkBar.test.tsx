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

const library = {
  '/health': { status: 'ok', version: '1.1.0' },
  '/books': [book(1, 'Dune', 'borrowed'), book(2, 'Emma', 'available'), book(3, 'Sapiens', 'available')],
  '/members': [],
  '/loans': [],
  '/loans/overdue': [],
}

afterEach(() => {
  vi.unstubAllGlobals()
})

const select = (title: string) => userEvent.click(screen.getByRole('checkbox', { name: `Select ${title}` }))

describe('multi-select', () => {
  it('shows the bar with a count, without opening the drawer', async () => {
    mockApi(library)
    renderApp('/books')
    await screen.findByText('Emma')
    await select('Emma')
    await select('Sapiens')
    expect(screen.getByRole('toolbar', { name: 'Bulk actions' })).toHaveTextContent('2 selected')
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(screen.getByText('Emma').closest('tr')).toHaveAttribute('aria-selected', 'true')
  })

  it('selects every visible book from the header, and clears', async () => {
    mockApi(library)
    renderApp('/books')
    await screen.findByText('Emma')
    await userEvent.click(screen.getByRole('checkbox', { name: 'Select all books in this view' }))
    const bar = screen.getByRole('toolbar', { name: 'Bulk actions' })
    expect(bar).toHaveTextContent('3 selected')
    await userEvent.click(within(bar).getByRole('button', { name: 'Clear selection' }))
    expect(screen.queryByRole('toolbar')).toBeNull()
  })

  it('only counts books visible in the current view', async () => {
    mockApi(library)
    renderApp('/books')
    await screen.findByText('Emma')
    await select('Dune')
    await select('Emma')
    await userEvent.click(screen.getByRole('button', { name: /^Available/ }))
    expect(screen.getByRole('toolbar', { name: 'Bulk actions' })).toHaveTextContent('1 selected')
  })

  it('marks every selected book and reports what the server refused', async () => {
    const fetchMock = mockApi({
      ...library,
      'POST /books/1/lost': new Reply(409, {
        error: 'book_still_borrowed',
        message: 'book 1 is still on loan',
      }),
      'POST /books/2/lost': book(2, 'Emma', 'lost'),
    })
    renderApp('/books')
    await screen.findByText('Emma')
    await select('Dune')
    await select('Emma')
    await userEvent.click(screen.getByRole('button', { name: 'Mark lost' }))

    expect(await screen.findByRole('status')).toHaveTextContent(
      '1 book marked as lost; 1 refused: Dune (book 1 is still on loan)',
    )
    const posts = requests(fetchMock).filter(([method]) => method === 'POST')
    expect(posts.map(([, url]) => url).sort()).toEqual(['/api/books/1/lost', '/api/books/2/lost'])
    expect(screen.queryByRole('toolbar')).toBeNull()
  })

  it('asks before removing', async () => {
    const fetchMock = mockApi({ ...library, 'DELETE /books/2': new Reply(204) })
    renderApp('/books')
    await screen.findByText('Emma')
    await select('Emma')
    await userEvent.click(screen.getByRole('button', { name: 'Remove' }))
    const bar = screen.getByRole('toolbar', { name: 'Bulk actions' })
    expect(bar).toHaveTextContent('Remove 1 book for good?')
    expect(requests(fetchMock).some(([method]) => method === 'DELETE')).toBe(false)

    await userEvent.click(within(bar).getByRole('button', { name: 'Remove' }))
    expect(await screen.findByRole('status')).toHaveTextContent('1 book removed')
  })
})
