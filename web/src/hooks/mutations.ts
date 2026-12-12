// Writes to the API. After any successful write, every cached query is
// marked stale and refetched, so the table, the tabs and the sidebar counts
// all update by themselves. Refetching everything is simple and always
// correct; this library is small enough that precise invalidation would be
// premature optimisation.

import { type Query, useMutation, useQueryClient } from '@tanstack/react-query'

import { api } from '../api/client'
import type { Credentials, NewBook, NewLoan, NewMember } from '../api/types'
import { keys } from './queries'

function useLibraryMutation<TArgs, TResult>(write: (args: TArgs) => Promise<TResult>) {
  const client = useQueryClient()
  return useMutation({
    mutationFn: write,
    onSuccess: () => client.invalidateQueries(),
  })
}

export const useAddBook = () => useLibraryMutation((book: NewBook) => api.addBook(book))
export const useRemoveBook = () => useLibraryMutation((id: number) => api.removeBook(id))
export const useMarkLost = () => useLibraryMutation((id: number) => api.markLost(id))
export const useMarkDamaged = () => useLibraryMutation((id: number) => api.markDamaged(id))
export const useRepair = () => useLibraryMutation((id: number) => api.repair(id))
export const useAddMember = () => useLibraryMutation((member: NewMember) => api.addMember(member))
export const useLend = () => useLibraryMutation((loan: NewLoan) => api.lend(loan))
export const useReturn = () => useLibraryMutation((loanId: number) => api.returnLoan(loanId))

/**
 * Every cached query except "who is signed in". That one is updated in place
 * instead: removing it would detach the `useMe` already on screen (it would
 * keep watching the removed entry and never see the change).
 */
const notMe = (query: Query) => query.queryKey[0] !== keys.me[0]

/**
 * Signs in. Whatever another account left in the cache is dropped first, so
 * nothing from a previous session can show up, then the new user is stored
 * as "me", which lets `RequireSignIn` through.
 */
export function useLogin() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: (credentials: Credentials) => api.login(credentials),
    onSuccess: (me) => {
      client.removeQueries({ predicate: notMe })
      client.setQueryData(keys.me, me)
    },
  })
}

/**
 * Signs out: the server ends the session, and this browser forgets every
 * cached book, member and loan. Done even if the request fails (say, the
 * server is down), so the screen never keeps showing library data.
 */
export function useLogout() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: () => api.logout(),
    onSettled: () => {
      client.removeQueries({ predicate: notMe })
      client.setQueryData(keys.me, null)
    },
  })
}

/** What a bulk action can do to many books at once. */
export type BulkAction = 'markDamaged' | 'markLost' | 'removeBook'

export interface BulkResult {
  done: number
  /** Books the server refused, with its reason (for example "book 1 is still on loan"). */
  failed: { id: number; message: string }[]
}

/**
 * Applies one action to several books. The API works on one book at a time,
 * so this sends one request per book and collects every outcome: some can
 * succeed while others are refused. The cache is refreshed once at the end.
 */
export function useBulkBookAction() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: async ({ action, ids }: { action: BulkAction; ids: number[] }): Promise<BulkResult> => {
      const outcomes = await Promise.allSettled(ids.map((id) => api[action](id)))
      const failed = outcomes.flatMap((outcome, i) =>
        outcome.status === 'rejected'
          ? [
              {
                id: ids[i],
                message: outcome.reason instanceof Error ? outcome.reason.message : String(outcome.reason),
              },
            ]
          : [],
      )
      return { done: ids.length - failed.length, failed }
    },
    onSettled: () => client.invalidateQueries(),
  })
}
