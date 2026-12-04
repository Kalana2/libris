use chrono::{Days, NaiveDate};

use crate::domain::book::{Book, BookId};
use crate::domain::error::LibrisError;
use crate::domain::loan::{Loan, LoanId};
use crate::domain::member::{Member, MemberId};
use crate::repository::{BookRepository, LoanRepository, MemberRepository};

/// How long a loan lasts, in days.
const LOAN_DAYS: u64 = 14;

/// Use cases of the library. Generic over the storage, so it works with
/// any `BookRepository`, `MemberRepository` and `LoanRepository`.
pub struct LibraryService<B, M, L>
where
    B: BookRepository,
    M: MemberRepository,
    L: LoanRepository,
{
    books: B,
    members: M,
    loans: L,
}

impl<B, M, L> LibraryService<B, M, L>
where
    B: BookRepository,
    M: MemberRepository,
    L: LoanRepository,
{
    pub fn new(books: B, members: M, loans: L) -> Self {
        Self {
            books,
            members,
            loans,
        }
    }

    pub fn add_book(&mut self, book: Book) -> Result<(), LibrisError> {
        self.books.add(book)
    }

    pub fn add_member(&mut self, member: Member) -> Result<(), LibrisError> {
        self.members.add(member)
    }

    /// All books, ordered by ID.
    pub fn list_books(&self) -> Vec<&Book> {
        self.books.list()
    }

    /// All members, ordered by ID.
    pub fn list_members(&self) -> Vec<&Member> {
        self.members.list()
    }

    /// All loans, ordered by ID.
    pub fn loans(&self) -> Vec<&Loan> {
        self.loans.list()
    }

    pub fn get_loan(&self, id: LoanId) -> Result<&Loan, LibrisError> {
        self.loans.get(id)
    }

    /// One more than the highest loan ID in storage, so IDs stay unique
    /// across runs.
    fn next_loan_id(&self) -> LoanId {
        let highest = self.loans.list().iter().map(|l| l.id().0).max();
        LoanId(highest.map_or(1, |h| h.saturating_add(1)))
    }

    /// Lends a book to a member for `LOAN_DAYS` days.
    ///
    /// Everything that can fail without writing runs first, so a failure
    /// in the domain rules never leaves a loan without a lent book.
    ///
    /// ```
    /// use chrono::NaiveDate;
    /// use libris::domain::book::{Book, BookId};
    /// use libris::domain::member::{Member, MemberId};
    /// use libris::repository::in_memory::{
    ///     InMemoryBookRepository, InMemoryLoanRepository, InMemoryMemberRepository,
    /// };
    /// use libris::service::library::LibraryService;
    ///
    /// let mut service = LibraryService::new(
    ///     InMemoryBookRepository::new(),
    ///     InMemoryMemberRepository::new(),
    ///     InMemoryLoanRepository::new(),
    /// );
    /// let book = Book::builder()
    ///     .id(BookId(1))
    ///     .title("Dune")
    ///     .author("Frank Herbert")
    ///     .year(1965)
    ///     .pages(412)
    ///     .build()
    ///     .unwrap();
    /// service.add_book(book).unwrap();
    /// service
    ///     .add_member(Member::new(MemberId(1), "Alice", "alice@example.com").unwrap())
    ///     .unwrap();
    ///
    /// let today = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    /// let loan_id = service.lend_book(BookId(1), MemberId(1), today).unwrap();
    /// assert_eq!(service.loans()[0].id(), loan_id);
    /// ```
    pub fn lend_book(
        &mut self,
        book_id: BookId,
        member_id: MemberId,
        today: NaiveDate,
    ) -> Result<LoanId, LibrisError> {
        self.members.get(member_id)?;

        let due = today
            .checked_add_days(Days::new(LOAN_DAYS))
            .ok_or(LibrisError::DateOutOfRange)?;
        let loan_id = self.next_loan_id();
        let loan = Loan::new(loan_id, book_id, member_id, today, due)?;

        let mut book = self.books.get(book_id)?.clone();
        book.lend()?;

        self.books.update(book)?;
        self.loans.add(loan)?;
        Ok(loan_id)
    }

    /// Records the return of a loan and makes the book available again.
    ///
    /// Both changes are made on copies and checked against the domain
    /// rules first. The repositories are written only after that, so a
    /// rule failure in either step leaves both unchanged.
    pub fn return_book(&mut self, loan_id: LoanId, today: NaiveDate) -> Result<(), LibrisError> {
        let mut loan = self.loans.get(loan_id)?.clone();
        loan.mark_returned(today)?;
        let mut book = self.books.get(loan.book_id())?.clone();
        book.return_book()?;

        self.books.update(book)?;
        self.loans.update(loan)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::in_memory::{
        InMemoryBookRepository, InMemoryLoanRepository, InMemoryMemberRepository,
    };

    type TestService =
        LibraryService<InMemoryBookRepository, InMemoryMemberRepository, InMemoryLoanRepository>;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn service() -> TestService {
        let mut s = LibraryService::new(
            InMemoryBookRepository::new(),
            InMemoryMemberRepository::new(),
            InMemoryLoanRepository::new(),
        );
        let book = Book::builder()
            .id(BookId(1))
            .title("Dune")
            .author("Frank Herbert")
            .year(1965)
            .pages(412)
            .build()
            .unwrap();
        s.add_book(book).unwrap();
        s.add_member(Member::new(MemberId(1), "Alice", "alice@example.com").unwrap())
            .unwrap();
        s
    }

    #[test]
    fn list_books_returns_added_books() {
        let s = service();
        assert_eq!(s.list_books().len(), 1);
        assert_eq!(s.list_books()[0].id(), BookId(1));
    }

    #[test]
    fn list_members_returns_added_members() {
        let s = service();
        assert_eq!(s.list_members().len(), 1);
        assert_eq!(s.list_members()[0].id(), MemberId(1));
    }

    #[test]
    fn get_loan_finds_loan_or_fails() {
        let mut s = service();
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert_eq!(s.get_loan(id).unwrap().book_id(), BookId(1));
        assert_eq!(
            s.get_loan(LoanId(9)),
            Err(LibrisError::LoanNotFound(LoanId(9)))
        );
    }

    #[test]
    fn lend_book_creates_a_loan() {
        let mut s = service();
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert_eq!(id, LoanId(1));
        assert_eq!(s.loans().len(), 1);
        assert_eq!(s.loans()[0].due_date(), date(2026, 1, 15));
    }

    #[test]
    fn lend_unknown_member_fails() {
        let mut s = service();
        assert_eq!(
            s.lend_book(BookId(1), MemberId(9), date(2026, 1, 1)),
            Err(LibrisError::MemberNotFound(MemberId(9)))
        );
        assert!(s.loans().is_empty());
    }

    #[test]
    fn lend_unknown_book_fails() {
        let mut s = service();
        assert_eq!(
            s.lend_book(BookId(9), MemberId(1), date(2026, 1, 1)),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
        assert!(s.loans().is_empty());
    }

    #[test]
    fn cannot_lend_same_book_twice() {
        let mut s = service();
        s.lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert_eq!(
            s.lend_book(BookId(1), MemberId(1), date(2026, 1, 2)),
            Err(LibrisError::BookAlreadyBorrowed)
        );
        assert_eq!(s.loans().len(), 1);
    }

    #[test]
    fn return_book_closes_loan_and_frees_book() {
        let mut s = service();
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert_eq!(s.return_book(id, date(2026, 1, 5)), Ok(()));
        assert_eq!(s.loans()[0].return_date(), Some(date(2026, 1, 5)));
        // The book can be lent again.
        assert!(
            s.lend_book(BookId(1), MemberId(1), date(2026, 1, 6))
                .is_ok()
        );
    }

    #[test]
    fn return_unknown_loan_fails() {
        let mut s = service();
        assert_eq!(
            s.return_book(LoanId(9), date(2026, 1, 5)),
            Err(LibrisError::LoanNotFound(LoanId(9)))
        );
    }

    #[test]
    fn cannot_return_twice() {
        let mut s = service();
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        s.return_book(id, date(2026, 1, 5)).unwrap();
        assert_eq!(
            s.return_book(id, date(2026, 1, 6)),
            Err(LibrisError::LoanAlreadyReturned)
        );
    }

    #[test]
    fn failed_return_leaves_loan_open() {
        let mut s = service();
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        // The book was lost while on loan, so returning it must fail.
        let mut lost = s.books.get(BookId(1)).unwrap().clone();
        lost.mark_lost();
        s.books.update(lost).unwrap();
        assert_eq!(
            s.return_book(id, date(2026, 1, 5)),
            Err(LibrisError::BookLost)
        );
        assert!(!s.loans()[0].is_returned());
    }

    #[test]
    fn return_before_loan_date_fails_and_keeps_book_borrowed() {
        let mut s = service();
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 10))
            .unwrap();
        assert_eq!(
            s.return_book(id, date(2026, 1, 1)),
            Err(LibrisError::ReturnBeforeLoan)
        );
        assert!(!s.books.get(BookId(1)).unwrap().is_available());
    }
}
