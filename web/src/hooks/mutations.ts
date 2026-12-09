// Writes to the API. After any successful write, every cached query is
// marked stale and refetched, so the table, the tabs and the sidebar counts
// all update by themselves. Refetching everything is simple and always
// correct; this library is small enough that precise invalidation would be
// premature optimisation.

import { useMutation, useQueryClient } from '@tanstack/react-query'

import { api } from '../api/client'
import type { NewBook, NewLoan, NewMember } from '../api/types'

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
