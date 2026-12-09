// Server data, through TanStack Query. Each hook fetches once, caches the
// result under its key, and shares it with every component that asks, so
// the sidebar and a page showing the same books make a single request.

import { keepPreviousData, useQuery } from '@tanstack/react-query'

import { api } from '../api/client'

/** Cache keys. Writes (Lesson 23) refresh data by invalidating these. */
export const keys = {
  health: ['health'] as const,
  books: (q = '') => ['books', q] as const,
  members: ['members'] as const,
  loans: ['loans'] as const,
  overdue: (date = '') => ['overdue', date] as const,
}

export function useHealth() {
  return useQuery({ queryKey: keys.health, queryFn: api.health, retry: false })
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
