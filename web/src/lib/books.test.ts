import { describe, expect, it } from 'vitest'

import type { Book, Loan, Member } from '../api/types'
import { borrowerByBook, countByView, inView, initials, parseView } from './books'

const book = (id: number, status: Book['status']): Book => ({
  id,
  title: `Book ${id}`,
  author: 'A',
  year: 2000,
  pages: 100,
  status,
})

const loan = (id: number, bookId: number, memberId: number, returned: string | null): Loan => ({
  id,
  book_id: bookId,
  member_id: memberId,
  loan_date: '2026-01-01',
  due_date: '2026-01-15',
  return_date: returned,
})

const alice: Member = { id: 1, name: 'Alice Perera', email: 'a@x.com', borrow_limit: 3 }

describe('views', () => {
  it('counts books per tab', () => {
    const books = [book(1, 'available'), book(2, 'borrowed'), book(3, 'borrowed'), book(4, 'damaged')]
    expect(countByView(books)).toEqual({ all: 4, available: 1, 'on-loan': 2, repair: 1, lost: 0 })
  })

  it('maps each view to its status', () => {
    expect(inView(book(1, 'damaged'), 'repair')).toBe(true)
    expect(inView(book(1, 'damaged'), 'available')).toBe(false)
    expect(inView(book(1, 'lost'), 'all')).toBe(true)
  })

  it('falls back to "all" for unknown views in the URL', () => {
    expect(parseView('lost')).toBe('lost')
    expect(parseView('nonsense')).toBe('all')
    expect(parseView(null)).toBe('all')
  })
})

describe('borrowerByBook', () => {
  it('links books to members through open loans only', () => {
    const loans = [loan(1, 10, 1, null), loan(2, 11, 1, '2026-01-05'), loan(3, 12, 99, null)]
    const result = borrowerByBook(loans, [alice])
    expect(result.get(10)).toBe(alice)
    expect(result.has(11)).toBe(false) // returned
    expect(result.has(12)).toBe(false) // unknown member
  })
})

describe('initials', () => {
  it('takes up to two capital letters', () => {
    expect(initials('Alice Perera')).toBe('AP')
    expect(initials('kala')).toBe('K')
    expect(initials('  Nimal  de  Silva ')).toBe('ND')
  })
})
