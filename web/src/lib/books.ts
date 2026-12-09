// Data the Books page derives from the API's lists. Pure functions: same
// input, same output, no fetching. The rules themselves (what "borrowed"
// means, who may borrow) stay in the Rust service.

import type { Book, BookStatus, Loan, Member } from '../api/types'

/** The tabs above the books table. */
export type ViewId = 'all' | 'available' | 'on-loan' | 'repair' | 'lost'

/** Which book status each view shows. `Record` forces an entry for every view. */
const VIEW_STATUS: Record<Exclude<ViewId, 'all'>, BookStatus> = {
  available: 'available',
  'on-loan': 'borrowed',
  repair: 'damaged',
  lost: 'lost',
}

export const VIEWS: { id: ViewId; label: string }[] = [
  { id: 'all', label: 'All books' },
  { id: 'available', label: 'Available' },
  { id: 'on-loan', label: 'On loan' },
  { id: 'repair', label: 'Needs repair' },
  { id: 'lost', label: 'Lost' },
]

/** Reads a view from the URL, falling back to "all" for anything unknown. */
export function parseView(value: string | null): ViewId {
  return VIEWS.some((v) => v.id === value) ? (value as ViewId) : 'all'
}

export function inView(book: Book, view: ViewId): boolean {
  return view === 'all' || book.status === VIEW_STATUS[view]
}

/** How many books each tab would show. */
export function countByView(books: Book[]): Record<ViewId, number> {
  const counts: Record<ViewId, number> = { all: 0, available: 0, 'on-loan': 0, repair: 0, lost: 0 }
  for (const book of books) {
    for (const { id } of VIEWS) {
      if (inView(book, id)) counts[id] += 1
    }
  }
  return counts
}

/** For every book with an open loan, the member who has it. */
export function borrowerByBook(loans: Loan[], members: Member[]): Map<number, Member> {
  const memberById = new Map(members.map((m) => [m.id, m]))
  const result = new Map<number, Member>()
  for (const loan of loans) {
    const member = memberById.get(loan.member_id)
    if (loan.return_date === null && member) result.set(loan.book_id, member)
  }
  return result
}

/** "Alice Perera" → "AP", "Kala" → "K". */
export function initials(name: string): string {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => word[0].toUpperCase())
    .join('')
}
