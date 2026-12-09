import { describe, expect, it } from 'vitest'

import type { Loan } from '../api/types'
import { compareLoans, countLoanViews, loanState, parseLoanView } from './loans'

const loan = (id: number, due: string, returned: string | null = null): Loan => ({
  id,
  book_id: id,
  member_id: 1,
  loan_date: '2026-01-01',
  due_date: due,
  return_date: returned,
})

describe('loanState', () => {
  it('uses the server overdue list, not the clock', () => {
    const overdue = new Set([2])
    expect(loanState(loan(1, '2026-01-15'), overdue)).toBe('borrowed')
    expect(loanState(loan(2, '2026-01-15'), overdue)).toBe('overdue')
    expect(loanState(loan(3, '2026-01-15', '2026-01-10'), overdue)).toBe('returned')
  })
})

describe('views', () => {
  it('counts open loans including overdue ones', () => {
    expect(countLoanViews(['borrowed', 'overdue', 'returned'])).toEqual({
      open: 2,
      overdue: 1,
      returned: 1,
      all: 3,
    })
  })

  it('reads the view from the URL with a per-page default', () => {
    expect(parseLoanView('returned', 'open')).toBe('returned')
    expect(parseLoanView(null, 'overdue')).toBe('overdue')
    expect(parseLoanView('bogus', 'open')).toBe('open')
  })
})

describe('compareLoans', () => {
  it('puts open loans first by due date, then returned ones newest first', () => {
    const loans = [
      loan(1, '2026-01-20', '2026-01-05'),
      loan(2, '2026-02-01'),
      loan(3, '2026-01-10'),
      loan(4, '2026-01-20', '2026-01-18'),
    ]
    expect([...loans].sort(compareLoans).map((l) => l.id)).toEqual([3, 2, 4, 1])
  })
})
