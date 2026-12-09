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
