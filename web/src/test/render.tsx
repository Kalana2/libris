import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render } from '@testing-library/react'
import { RouterProvider, createMemoryRouter } from 'react-router'
import { vi } from 'vitest'

import { routes } from '../routes'

/** Renders the whole app at `path`, with a fresh cache and no retries. */
export function renderApp(path = '/') {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  const router = createMemoryRouter(routes, { initialEntries: [path] })
  return render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
}

/**
 * A fake API: answers `GET /api/<path>` with `responses[path]` (200), or 404
 * for anything else. Pass `'offline'` to make every request fail like a
 * stopped server.
 */
export function mockApi(responses: Record<string, unknown> | 'offline') {
  const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
    if (responses === 'offline') throw new TypeError('Failed to fetch')
    const path = String(input).replace(/^\/api/, '')
    if (path in responses) {
      return new Response(JSON.stringify(responses[path]), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    }
    return new Response(JSON.stringify({ error: 'route_not_found', message: 'no such endpoint' }), { status: 404 })
  })
  vi.stubGlobal('fetch', fetchMock)
  return fetchMock
}
