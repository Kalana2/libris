// Server data, through TanStack Query. Each hook fetches once, caches the
// result under its key, and shares it with every component that asks, so
// the sidebar and a page showing the same books make a single request.

import { keepPreviousData, useQuery } from '@tanstack/react-query'

import { ApiError, api } from '../api/client'

/** Cache keys. Writes (Lesson 23) refresh data by invalidating these. */
export const keys = {
  health: ['health'] as const,
  me: ['me'] as const,
  books: (q = '') => ['books', q] as const,
  members: ['members'] as const,
  loans: ['loans'] as const,
  overdue: (date = '') => ['overdue', date] as const,
  events: (limit: number) => ['events', limit] as const,
}

export function useHealth() {
  return useQuery({ queryKey: keys.health, queryFn: api.health, retry: false })
}

/**
 * Who is signed in: the user, or `null` when nobody is (the server answered
 * 401). Kept separate from an error, so "signed out" is an ordinary state
 * the app routes on, while "server unreachable" stays an error.
 */
export function useMe() {
  return useQuery({
    queryKey: keys.me,
    queryFn: async () => {
      try {
        return await api.me()
      } catch (error) {
        if (error instanceof ApiError && error.status === 401) return null
        throw error
      }
    },
    retry: false,
    // Only a sign-in, a sign-out or a 401 changes it; see `queryClient.ts`.
    staleTime: Infinity,
    // By default, every component that mounts retries a failed query. With
    // the server down that loops: the retry makes the query pending again,
    // `RequireSignIn` hides the app, the retry fails, the app (and the
    // sidebar's `useMe`) mounts again, and so on, thousands of requests a
    // second. A failed "who am I" is retried by a sign-in or a reload instead.
    retryOnMount: false,
  })
}

export function useBooks(q = '') {
  return useQuery({
    queryKey: keys.books(q),
    queryFn: () => api.books(q),
    // While a new search loads, keep showing the previous results instead of
    // flashing an empty table.
    placeholderData: keepPreviousData,
  })
}

export function useMembers() {
  return useQuery({ queryKey: keys.members, queryFn: api.members })
}

export function useLoans() {
  return useQuery({ queryKey: keys.loans, queryFn: api.loans })
}

export function useOverdue(date = '') {
  return useQuery({ queryKey: keys.overdue(date), queryFn: () => api.overdue(date) })
}

/** The newest `limit` changes from the audit log. Refreshed after every write. */
export function useEvents(limit: number) {
  return useQuery({ queryKey: keys.events(limit), queryFn: () => api.events(limit) })
}
