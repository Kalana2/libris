import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { Reply, mockApi, renderApp, requests, signedOut } from '../test/render'

const PASSWORD = 'correct horse battery staple'

const library = {
  '/health': { status: 'ok', version: '2.0.0' },
  '/books': [{ id: 1, title: 'Dune', author: 'Frank Herbert', year: 1965, pages: 412, status: 'available' }],
  '/members': [],
  '/loans': [],
  '/loans/overdue': [],
}

afterEach(() => {
  vi.unstubAllGlobals()
})

/** Fills in the sign-in form and submits it. */
async function signIn(user: ReturnType<typeof userEvent.setup>, username: string, password: string) {
  await user.type(await screen.findByLabelText('Username'), username)
  await user.type(screen.getByLabelText('Password'), password)
  await user.click(screen.getByRole('button', { name: 'Sign in' }))
}

describe('signing in', () => {
  it('sends a signed-out visitor to sign in, then back to the page they wanted', async () => {
    let session: unknown = signedOut
    const fetchMock = mockApi({
      ...library,
      '/me': () => session,
      'POST /login': () => {
        session = { username: 'alice' }
        return session
      },
    })
    const user = userEvent.setup()
    const { router } = renderApp('/books', { signedIn: false })

    expect(await screen.findByRole('heading', { name: 'Sign in to Libris' })).toBeInTheDocument()
    expect(router.state.location.pathname).toBe('/login')
    expect(router.state.location.search).toBe('?next=%2Fbooks')

    await signIn(user, 'alice', PASSWORD)

    expect(await screen.findByRole('heading', { name: 'Books' })).toBeInTheDocument()
    expect(router.state.location.pathname).toBe('/books')
    expect(requests(fetchMock)).toContainEqual([
      'POST',
      '/api/login',
      { username: 'alice', password: PASSWORD },
    ])
  })

  it('says so when the name or password is wrong, and clears the password', async () => {
    mockApi({
      ...library,
      '/me': signedOut,
      'POST /login': new Reply(401, { error: 'invalid_credentials', message: 'wrong username or password' }),
    })
    const user = userEvent.setup()
    const { router } = renderApp('/login', { signedIn: false })

    await signIn(user, 'alice', 'not the password')

    expect(await screen.findByRole('alert')).toHaveTextContent('Wrong username or password.')
    expect(screen.getByLabelText('Password')).toHaveValue('')
    expect(screen.getByLabelText('Username')).toHaveValue('alice')
    expect(router.state.location.pathname).toBe('/login')
  })

  it('never follows a "next" link to another website', async () => {
    mockApi({ ...library, '/me': signedOut, 'POST /login': { username: 'alice' } })
    const user = userEvent.setup()
    const { router } = renderApp('/login?next=//evil.example', { signedIn: false })

    await signIn(user, 'alice', PASSWORD)

    await waitFor(() => expect(router.state.location.pathname).toBe('/'))
  })

  it('skips the form when already signed in', async () => {
    mockApi(library)
    const { router } = renderApp('/login?next=/members')
    await waitFor(() => expect(router.state.location.pathname).toBe('/members'))
  })
})

describe('being signed in', () => {
  it('shows who is signed in, and signs out from the sidebar', async () => {
    const fetchMock = mockApi({ ...library, 'POST /logout': new Reply(204) })
    const user = userEvent.setup()
    const { router } = renderApp('/')

    const sidebar = screen.getByRole('complementary')
    expect(within(sidebar).getByText('librarian')).toBeInTheDocument()

    await user.click(within(sidebar).getByRole('button', { name: 'Sign out' }))

    expect(await screen.findByRole('heading', { name: 'Sign in to Libris' })).toBeInTheDocument()
    expect(router.state.location.pathname).toBe('/login')
    expect(requests(fetchMock)).toContainEqual(['POST', '/api/logout', undefined])
  })

  it('goes to the sign-in page when the session runs out mid-visit', async () => {
    // The page was open, but the server no longer accepts the session.
    mockApi({ ...library, '/books': signedOut })
    const { router } = renderApp('/books')

    expect(await screen.findByRole('heading', { name: 'Sign in to Libris' })).toBeInTheDocument()
    expect(router.state.location.search).toBe('?next=%2Fbooks')
  })

  it('shows the app with its offline banner when the server is down, not a sign-in form', async () => {
    const fetchMock = mockApi('offline')
    renderApp('/', { signedIn: false })
    expect(await screen.findByRole('alert')).toHaveTextContent("Can't reach the Libris server")
    expect(screen.queryByRole('heading', { name: 'Sign in to Libris' })).not.toBeInTheDocument()
    // One attempt per query, not a retry loop: a bug once sent thousands of
    // requests a second to a server that was down.
    await new Promise((resolve) => setTimeout(resolve, 200))
    expect(fetchMock.mock.calls.length).toBeLessThan(20)
  })
})
