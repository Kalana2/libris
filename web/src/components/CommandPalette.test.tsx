import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { mockApi, renderApp } from '../test/render'

const library = {
  '/health': { status: 'ok', version: '1.1.0' },
  '/books': [
    { id: 1, title: 'Dune', author: 'Frank Herbert', year: 1965, pages: 412, status: 'available' },
    { id: 2, title: 'Emma', author: 'Jane Austen', year: 1815, pages: 474, status: 'available' },
  ],
  '/members': [{ id: 1, name: 'Alice Perera', email: 'alice@example.com', borrow_limit: 3 }],
  '/loans': [],
  '/loans/overdue': [],
}

afterEach(() => {
  vi.unstubAllGlobals()
  document.documentElement.classList.remove('dark')
})

async function openPalette() {
  await userEvent.keyboard('{Control>}k{/Control}')
  return screen.findByRole('dialog', { name: 'Command menu' })
}

describe('command palette', () => {
  it('opens with Ctrl+K, focused on the search box, and closes with Escape', async () => {
    mockApi(library)
    renderApp('/')
    const palette = await openPalette()
    expect(within(palette).getByRole('combobox')).toHaveFocus()
    await userEvent.keyboard('{Escape}')
    expect(screen.queryByRole('dialog', { name: 'Command menu' })).toBeNull()
  })

  it('opens from the sidebar search button too', async () => {
    mockApi(library)
    renderApp('/')
    await userEvent.click(screen.getByRole('button', { name: 'Search (⌘K)' }))
    expect(await screen.findByRole('dialog', { name: 'Command menu' })).toBeInTheDocument()
  })

  it('finds a book by author and opens its drawer with Enter', async () => {
    mockApi(library)
    const { router } = renderApp('/')
    const palette = await openPalette()
    await within(palette).findByText('Dune')
    await userEvent.type(within(palette).getByRole('combobox'), 'austen')
    expect(within(palette).queryByText('Dune')).toBeNull()
    await userEvent.keyboard('{Enter}')

    expect(await screen.findByRole('dialog', { name: 'Emma' })).toBeInTheDocument()
    expect(router.state.location.search).toBe('?book=2')
  })

  it('navigates to a page', async () => {
    mockApi(library)
    const { router } = renderApp('/')
    const palette = await openPalette()
    await userEvent.type(within(palette).getByRole('combobox'), 'members')
    await userEvent.click(within(palette).getByRole('option', { name: 'Members' }))
    expect(router.state.location.pathname).toBe('/members')
  })

  it('starts an action, such as Add a member', async () => {
    mockApi(library)
    renderApp('/')
    const palette = await openPalette()
    await userEvent.click(within(palette).getByRole('option', { name: 'Add a member' }))
    expect(await screen.findByRole('dialog', { name: 'Add member' })).toBeInTheDocument()
  })

  it('toggles the theme for the whole app', async () => {
    mockApi(library)
    renderApp('/')
    const palette = await openPalette()
    await userEvent.click(within(palette).getByRole('option', { name: /Switch to dark mode/ }))
    expect(document.documentElement).toHaveClass('dark')
    // The sidebar shares the same theme, so its button now offers light mode.
    expect(screen.getByRole('button', { name: 'Light mode' })).toBeInTheDocument()
  })
})
