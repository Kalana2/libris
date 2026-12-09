import { screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { mockApi, renderApp } from '../test/render'

const loan = { id: 1, book_id: 1, member_id: 1, loan_date: '2026-01-01', due_date: '2026-01-15' }

const library = {
  '/health': { status: 'ok', version: '1.1.0' },
  '/books': [
    { id: 1, title: 'Dune', author: 'Frank Herbert', year: 1965, pages: 412, status: 'borrowed' },
    { id: 2, title: 'Emma', author: 'Jane Austen', year: 1815, pages: 474, status: 'available' },
  ],
  '/members': [{ id: 1, name: 'Alice', email: 'alice@example.com', borrow_limit: 3 }],
  '/loans': [
    { ...loan, return_date: null },
    { ...loan, id: 2, return_date: '2026-01-10' },
  ],
  '/loans/overdue': [{ ...loan, return_date: null, days_overdue: 17 }],
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('app shell', () => {
  it('shows live counts and the server version in the sidebar', async () => {
    mockApi(library)
    renderApp('/')
    const nav = screen.getByRole('navigation', { name: 'Library' })
    expect(await within(nav).findByText('2')).toBeInTheDocument() // books
    expect(within(nav).getByRole('link', { name: /Loans/ })).toHaveTextContent('Loans1') // only open loans
    expect(within(nav).getByRole('link', { name: /Overdue/ })).toHaveTextContent('Overdue1')
    expect(await screen.findByText('Connected · v1.1.0')).toBeInTheDocument()
  })

  it('marks the current page in the navigation', async () => {
    mockApi(library)
    renderApp('/books')
    expect(screen.getByRole('link', { name: /Books/ })).toHaveAttribute('aria-current', 'page')
    expect(screen.getByRole('link', { name: /Dashboard/ })).not.toHaveAttribute('aria-current')
    expect(screen.getByRole('navigation', { name: 'Breadcrumb' })).toHaveTextContent('LibraryBooks')
  })

  it('warns when the server cannot be reached', async () => {
    mockApi('offline')
    renderApp('/')
    expect(await screen.findByRole('alert')).toHaveTextContent("Can't reach the Libris server")
    expect(screen.getByText('Server offline')).toBeInTheDocument()
  })

  it('shows a not-found page for unknown URLs', () => {
    mockApi(library)
    renderApp('/nope')
    expect(screen.getByText('Page not found')).toBeInTheDocument()
  })
})
