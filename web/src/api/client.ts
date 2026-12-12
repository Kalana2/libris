// A small typed client for the Libris API. Every call either returns the
// parsed JSON or throws an `ApiError`, so callers handle failures in one way.

import type {
  ApiErrorBody,
  Book,
  Credentials,
  Health,
  LibraryEvent,
  Loan,
  Me,
  Member,
  NewBook,
  NewLoan,
  NewMember,
  OverdueLoan,
} from './types'

/**
 * An error from the API, or from failing to reach it.
 *
 * `code` is the stable `error` field the server sends, such as
 * `"book_not_found"` or `"book_still_borrowed"`: check that, not the message.
 * A network failure has status 0 and code `"network_error"`.
 */
export class ApiError extends Error {
  readonly status: number
  readonly code: string

  constructor(status: number, code: string, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.code = code
  }
}

function isErrorBody(value: unknown): value is ApiErrorBody {
  return (
    typeof value === 'object' &&
    value !== null &&
    typeof (value as ApiErrorBody).error === 'string' &&
    typeof (value as ApiErrorBody).message === 'string'
  )
}

/** Sends one request to `/api/...` and returns the parsed JSON body. */
export async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  let response: Response
  try {
    response = await fetch(`/api${path}`, {
      method,
      headers: body === undefined ? undefined : { 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    })
  } catch {
    throw new ApiError(0, 'network_error', 'Cannot reach the Libris server.')
  }

  // 204 No Content (for example after a delete) has no body to parse.
  if (response.status === 204) {
    return undefined as T
  }

  const data: unknown = await response.json().catch(() => null)
  if (!response.ok) {
    if (isErrorBody(data)) {
      throw new ApiError(response.status, data.error, data.message)
    }
    throw new ApiError(response.status, 'unexpected_response', `Request failed (${response.status}).`)
  }
  return data as T
}

/** Builds `?a=1&b=2`, leaving out empty values. */
function query(params: Record<string, string | undefined>): string {
  const search = new URLSearchParams()
  for (const [key, value] of Object.entries(params)) {
    if (value) search.set(key, value)
  }
  const text = search.toString()
  return text ? `?${text}` : ''
}

export const api = {
  health: () => request<Health>('GET', '/health'),
  me: () => request<Me>('GET', '/me'),
  login: (credentials: Credentials) => request<Me>('POST', '/login', credentials),
  logout: () => request<void>('POST', '/logout'),
  books: (q?: string) => request<Book[]>('GET', `/books${query({ q })}`),
  book: (id: number) => request<Book>('GET', `/books/${id}`),
  members: () => request<Member[]>('GET', '/members'),
  loans: () => request<Loan[]>('GET', '/loans'),
  overdue: (date?: string) => request<OverdueLoan[]>('GET', `/loans/overdue${query({ date })}`),
  events: (limit: number) => request<LibraryEvent[]>('GET', `/events${query({ limit: String(limit) })}`),

  addBook: (book: NewBook) => request<Book>('POST', '/books', book),
  removeBook: (id: number) => request<void>('DELETE', `/books/${id}`),
  markLost: (id: number) => request<Book>('POST', `/books/${id}/lost`),
  markDamaged: (id: number) => request<Book>('POST', `/books/${id}/damaged`),
  repair: (id: number) => request<Book>('POST', `/books/${id}/repair`),
  addMember: (member: NewMember) => request<Member>('POST', '/members', member),
  lend: (loan: NewLoan) => request<Loan>('POST', '/loans', loan),
  returnLoan: (id: number, date?: string) =>
    request<Loan>('POST', `/loans/${id}/return`, date ? { date } : {}),
}
