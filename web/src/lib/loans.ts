// Data the Loans page derives from the API's lists. "Overdue" is not
// computed here: the server decides it (`GET /api/loans/overdue`), and this
// code only looks the loan up in that answer.

import type { Loan } from '../api/types'

/** What a loan's badge says. */
export type LoanState = 'borrowed' | 'overdue' | 'returned'

/** The tabs above the loans table. */
export type LoanView = 'open' | 'overdue' | 'returned' | 'all'

export const LOAN_VIEWS: { id: LoanView; label: string }[] = [
  { id: 'open', label: 'Open' },
  { id: 'overdue', label: 'Overdue' },
  { id: 'returned', label: 'Returned' },
  { id: 'all', label: 'All loans' },
]

export function parseLoanView(value: string | null, fallback: LoanView): LoanView {
  return LOAN_VIEWS.some((v) => v.id === value) ? (value as LoanView) : fallback
}

/** `overdueIds` are the loan IDs the server reported as overdue. */
export function loanState(loan: Loan, overdueIds: ReadonlySet<number>): LoanState {
  if (loan.return_date !== null) return 'returned'
  return overdueIds.has(loan.id) ? 'overdue' : 'borrowed'
}

export function inLoanView(state: LoanState, view: LoanView): boolean {
  switch (view) {
    case 'open':
      return state !== 'returned'
    case 'overdue':
      return state === 'overdue'
    case 'returned':
      return state === 'returned'
    case 'all':
      return true
  }
}

export function countLoanViews(states: LoanState[]): Record<LoanView, number> {
  const counts: Record<LoanView, number> = { open: 0, overdue: 0, returned: 0, all: 0 }
  for (const state of states) {
    for (const { id } of LOAN_VIEWS) {
      if (inLoanView(state, id)) counts[id] += 1
    }
  }
  return counts
}

/** Open loans first, soonest due first; then returned loans, most recent first. */
export function compareLoans(a: Loan, b: Loan): number {
  if ((a.return_date === null) !== (b.return_date === null)) return a.return_date === null ? -1 : 1
  if (a.return_date === null) return a.due_date.localeCompare(b.due_date)
  return (b.return_date ?? '').localeCompare(a.return_date ?? '')
}
