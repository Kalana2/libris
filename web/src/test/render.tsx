import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render } from '@testing-library/react'
import { RouterProvider, createMemoryRouter } from 'react-router'
import { vi } from 'vitest'

import { routes } from '../routes'

/** Renders the whole app at `path`, with a fresh cache and no retries. */
export function renderApp(path = '/') {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  const router = createMemoryRouter(routes, { initialEntries: [path] })
  const result = render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
  return { ...result, router }
}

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
 */
export function mockApi(responses: Record<string, Answer> | 'offline') {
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
