import { QueryClientProvider } from '@tanstack/react-query'
import { render } from '@testing-library/react'
import { RouterProvider, createMemoryRouter } from 'react-router'
import { vi } from 'vitest'

import { keys } from '../hooks/queries'
import { createQueryClient } from '../queryClient'
import { routes } from '../routes'

/**
 * Renders the whole app at `path`, with a fresh cache and no retries.
 *
 * By default the cache already knows a librarian is signed in, so the app
 * shell shows at once, as it does in the browser after the first `/me`.
 * Pass `{ signedIn: false }` to start from nothing: the app then asks `/me`
 * itself, which is what the sign-in tests need.
 */
export function renderApp(path = '/', { signedIn: startSignedIn = true } = {}) {
  const client = createQueryClient({ retry: false })
  if (startSignedIn) client.setQueryData(keys.me, signedIn)
  const router = createMemoryRouter(routes, { initialEntries: [path] })
  const result = render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
  return { ...result, router }
}

/** What `/me` answers when signed in, unless a test sets it. */
export const signedIn = { username: 'librarian' }

/** A response with a specific status, for `mockApi`. */
export class Reply {
  readonly status: number
  readonly body: unknown
  constructor(status: number, body?: unknown) {
    this.status = status
    this.body = body
  }
}

/**
 * One fake endpoint. Either the JSON to answer with (status 200), a `Reply`
 * for another status, or a function that receives the request body and
 * returns either of those, so a test can make data change after a write.
 */
type Answer = unknown

/**
 * A fake API. Keys are `"/books"` (a GET) or `"POST /books"`, `"DELETE
 * /books/3"` and so on. Anything else answers 404 like the real server.
 * Pass `'offline'` to make every request fail like a stopped server.
 *
 * Unless the test says otherwise, a librarian is signed in (`/me` answers
 * `signedIn`) and the audit log is empty (`/events?limit=8` answers `[]`). Pass `'/me': signedOut` to start signed out.
 */
export function mockApi(given: Record<string, Answer> | 'offline') {
  const responses: Record<string, Answer> | 'offline' =
    given === 'offline' ? given : { '/me': signedIn, '/events?limit=8': [], ...given }
  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    if (responses === 'offline') throw new TypeError('Failed to fetch')
    const method = init?.method ?? 'GET'
    const path = String(input).replace(/^\/api/, '')
    const key = `${method} ${path}` in responses ? `${method} ${path}` : method === 'GET' ? path : undefined

    if (key === undefined || !(key in responses)) {
      return new Response(JSON.stringify({ error: 'route_not_found', message: 'no such endpoint' }), {
        status: 404,
      })
    }
    let answer = responses[key]
    if (typeof answer === 'function') {
      answer = answer(init?.body ? JSON.parse(String(init.body)) : undefined)
    }
    const reply = answer instanceof Reply ? answer : new Reply(200, answer)
    if (reply.body === undefined) return new Response(null, { status: reply.status })
    return new Response(JSON.stringify(reply.body), {
      status: reply.status,
      headers: { 'content-type': 'application/json' },
    })
  })
  vi.stubGlobal('fetch', fetchMock)
  return fetchMock
}

/** The `[method, path, body]` of every request a mocked fetch received. */
export function requests(fetchMock: ReturnType<typeof mockApi>) {
  return fetchMock.mock.calls.map((call) => {
    const [input, init] = call as unknown as [string, RequestInit | undefined]
    return [init?.method ?? 'GET', input, init?.body ? JSON.parse(String(init.body)) : undefined] as const
  })
}

/** The server's answer when there is no valid session. */
export const signedOut = new Reply(401, { error: 'unauthenticated', message: 'sign in first' })
