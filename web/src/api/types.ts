// Shapes of the JSON the Rust API sends. They mirror `src/web/dto.rs` and
// `src/web/error.rs`; keep the two sides in step when either changes.

/** A book's state, as `status_name()` in `dto.rs` spells it. */
export type BookStatus = 'available' | 'borrowed' | 'lost' | 'damaged'

/** `BookDto` */
export interface Book {
  id: number
  title: string
  author: string
  year: number
  pages: number
  status: BookStatus
}

/** `MemberDto` */
export interface Member {
  id: number
  name: string
  email: string
  borrow_limit: number
}

/** `LoanDto`. Dates are ISO strings such as "2026-01-15". */
export interface Loan {
  id: number
  book_id: number
  member_id: number
  loan_date: string
  due_date: string
  return_date: string | null
}

/** `OverdueDto`: a loan plus how many days it is late. */
export interface OverdueLoan extends Loan {
  days_overdue: number
}

/** `GET /api/health` */
export interface Health {
  status: 'ok'
  version: string
}

/** The body of every error the API returns. */
export interface ApiErrorBody {
  error: string
  message: string
}

/** Body of `POST /api/books` (`NewBook` in `handlers.rs`). */
export interface NewBook {
  id: number
  title: string
  author: string
  year: number
  pages: number
}

/** Body of `POST /api/members`. */
export interface NewMember {
  id: number
  name: string
  email: string
}

/** Body of `POST /api/loans`. `date` defaults to today on the server. */
export interface NewLoan {
  book_id: number
  member_id: number
  date?: string
}

/** `Me` in `src/web/auth.rs`: who is signed in. */
export interface Me {
  username: string
}

/** Body of `POST /api/login`. */
export interface Credentials {
  username: string
  password: string
}

/** `EventDto`: one line of the audit log. `at` is UTC, such as "2026-12-12T09:30:00Z". */
export interface LibraryEvent {
  at: string
  actor: string
  action: string
  subject: string
}
