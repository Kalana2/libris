import { afterEach, describe, expect, it, vi } from 'vitest'

import { ApiError, api, request } from './client'

/** Replaces `fetch` with one that answers `status` and `body`. */
function mockFetch(status: number, body?: unknown) {
  const fetchMock = vi.fn(async () =>
    body === undefined
      ? new Response(null, { status })
      : new Response(JSON.stringify(body), {
          status,
          headers: { 'content-type': 'application/json' },
        }),
  )
  vi.stubGlobal('fetch', fetchMock)
  return fetchMock
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('request', () => {
  it('returns parsed JSON on success', async () => {
    mockFetch(200, [{ id: 1, title: 'Dune' }])
    await expect(request('GET', '/books')).resolves.toEqual([{ id: 1, title: 'Dune' }])
  })

  it('throws ApiError with the server code and message', async () => {
    mockFetch(404, { error: 'book_not_found', message: 'book 9 not found' })
    const error = await request('GET', '/books/9').catch((e: unknown) => e)
    expect(error).toBeInstanceOf(ApiError)
    expect(error).toMatchObject({ status: 404, code: 'book_not_found', message: 'book 9 not found' })
  })

  it('handles a non-JSON error body', async () => {
    mockFetch(502)
    await expect(request('GET', '/books')).rejects.toMatchObject({
      status: 502,
      code: 'unexpected_response',
    })
  })

  it('returns undefined for 204 No Content', async () => {
    mockFetch(204)
    await expect(request('DELETE', '/books/1')).resolves.toBeUndefined()
  })

  it('turns a network failure into a network_error', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => Promise.reject(new TypeError('Failed to fetch'))),
    )
    await expect(request('GET', '/health')).rejects.toMatchObject({ status: 0, code: 'network_error' })
  })

  it('sends JSON bodies with a content type', async () => {
    const fetchMock = mockFetch(201, { id: 3 })
    await request('POST', '/books', { id: 3 })
    expect(fetchMock).toHaveBeenCalledWith('/api/books', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: '{"id":3}',
    })
  })
})

describe('api', () => {
  it('adds a search query only when there is text', async () => {
    const fetchMock = mockFetch(200, [])
    await api.books('dune')
    await api.books('')
    expect(fetchMock.mock.calls.map((call) => (call as unknown[])[0])).toEqual([
      '/api/books?q=dune',
      '/api/books',
    ])
  })
})
