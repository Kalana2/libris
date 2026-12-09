use std::cmp::Reverse;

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

    /// One book by ID.
    pub fn get_book(&self, id: BookId) -> Result<&Book, LibrisError> {
        self.books.get(id)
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

    /// Books whose title or author contains `text`, ignoring case.
    pub fn find_books(&self, text: &str) -> Vec<&Book> {
        let needle = text.to_lowercase();
        self.books
            .list()
            .into_iter()
            .filter(|b| {
                b.title().to_lowercase().contains(&needle)
                    || b.author().to_lowercase().contains(&needle)
            })
            .collect()
    }

    /// Removes a book. A book with an open loan cannot be removed.
    pub fn remove_book(&mut self, id: BookId) -> Result<Book, LibrisError> {
        self.ensure_not_on_loan(id)?;
        self.books.remove(id)
    }

    /// Marks a book as lost. A book on loan must be returned first, so its
    /// loan can still be closed.
    pub fn mark_book_lost(&mut self, id: BookId) -> Result<(), LibrisError> {
        self.ensure_not_on_loan(id)?;
        self.change_book(id, |book| {
            book.mark_lost();
            Ok(())
        })
    }

    /// Marks a book as damaged. A book on loan must be returned first.
    pub fn mark_book_damaged(&mut self, id: BookId) -> Result<(), LibrisError> {
        self.ensure_not_on_loan(id)?;
        self.change_book(id, |book| {
            book.mark_damaged();
            Ok(())
        })
    }

    /// Repairs a damaged book, making it available again.
    pub fn repair_book(&mut self, id: BookId) -> Result<(), LibrisError> {
        self.change_book(id, Book::repair)
    }

    /// Fails with `BookNotFound` for an unknown book, or `BookStillBorrowed`
    /// if the book has an open loan.
    fn ensure_not_on_loan(&self, id: BookId) -> Result<(), LibrisError> {
        self.books.get(id)?;
        let on_loan = self
            .loans
            .list()
            .iter()
            .any(|l| l.book_id() == id && !l.is_returned());
        if on_loan {
            return Err(LibrisError::BookStillBorrowed(id));
        }
        Ok(())
    }

    /// Applies `change` to a copy of the book and stores the copy only if
    /// the change succeeded (the same get, clone, change, update steps as
    /// `lend_book`).
    fn change_book(
        &mut self,
        id: BookId,
        change: impl FnOnce(&mut Book) -> Result<(), LibrisError>,
    ) -> Result<(), LibrisError> {
        let mut book = self.books.get(id)?.clone();
        change(&mut book)?;
        self.books.update(book)
    }

    /// Open loans past their due date with the number of days late,
    /// most overdue first.
    pub fn overdue_loans(&self, today: NaiveDate) -> Vec<(&Loan, i64)> {
        let mut overdue: Vec<(&Loan, i64)> = self
            .loans
            .list()
            .into_iter()
            .filter_map(|loan| loan.days_overdue(today).map(|days| (loan, days)))
            .collect();
        overdue.sort_by_key(|&(loan, days)| (Reverse(days), loan.id().0));
        overdue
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
    use crate::domain::book::BookStatus;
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

    fn add_book(s: &mut TestService, id: u32) {
        let book = Book::builder()
            .id(BookId(id))
            .title("Dune")
            .author("Frank Herbert")
            .year(1965)
            .pages(412)
            .build()
            .unwrap();
        s.add_book(book).unwrap();
    }

    #[test]
    fn overdue_loans_are_listed_most_late_first() {
        let mut s = service();
        add_book(&mut s, 2);
        add_book(&mut s, 3);
        s.lend_book(BookId(1), MemberId(1), date(2026, 1, 5))
            .unwrap(); // due 01-19
        s.lend_book(BookId(2), MemberId(1), date(2026, 1, 1))
            .unwrap(); // due 01-15
        s.lend_book(BookId(3), MemberId(1), date(2026, 2, 1))
            .unwrap(); // due 02-15

        let overdue = s.overdue_loans(date(2026, 2, 1));
        let summary: Vec<(u32, i64)> = overdue.iter().map(|(l, d)| (l.book_id().0, *d)).collect();
        assert_eq!(summary, vec![(2, 17), (1, 13)]); // book 3 is not due yet
    }

    #[test]
    fn returned_loans_are_not_overdue() {
        let mut s = service();
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        s.return_book(id, date(2026, 1, 20)).unwrap();
        assert!(s.overdue_loans(date(2026, 3, 1)).is_empty());
    }

    #[test]
    fn nothing_is_overdue_on_the_due_date() {
        let mut s = service();
        s.lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert!(s.overdue_loans(date(2026, 1, 15)).is_empty());
        assert_eq!(s.overdue_loans(date(2026, 1, 16)).len(), 1);
    }

    #[test]
    fn find_books_matches_title_or_author_ignoring_case() {
        let mut s = service();
        let emma = Book::builder()
            .id(BookId(2))
            .title("Emma")
            .author("Jane Austen")
            .year(1815)
            .pages(474)
            .build()
            .unwrap();
        s.add_book(emma).unwrap();

        let ids =
            |text: &str| -> Vec<u32> { s.find_books(text).iter().map(|b| b.id().0).collect() };
        assert_eq!(ids("DUNE"), vec![1]);
        assert_eq!(ids("herbert"), vec![1]);
        assert_eq!(ids("austen"), vec![2]);
        assert_eq!(ids("e"), vec![1, 2]);
        assert!(ids("nothing like this").is_empty());
    }

    #[test]
    fn remove_book_deletes_it() {
        let mut s = service();
        assert_eq!(s.remove_book(BookId(1)).unwrap().id(), BookId(1));
        assert!(s.list_books().is_empty());
    }

    #[test]
    fn remove_unknown_book_fails() {
        let mut s = service();
        assert_eq!(
            s.remove_book(BookId(9)),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
    }

    #[test]
    fn cannot_remove_a_book_that_is_on_loan() {
        let mut s = service();
        let loan = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert_eq!(
            s.remove_book(BookId(1)),
            Err(LibrisError::BookStillBorrowed(BookId(1)))
        );
        assert_eq!(s.list_books().len(), 1);

        s.return_book(loan, date(2026, 1, 5)).unwrap();
        assert!(s.remove_book(BookId(1)).is_ok());
    }

    #[test]
    fn get_book_returns_the_book_or_not_found() {
        let s = service();
        assert_eq!(s.get_book(BookId(1)).unwrap().title(), "Dune");
        assert_eq!(
            s.get_book(BookId(9)),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
    }

    fn status(s: &TestService) -> BookStatus {
        s.get_book(BookId(1)).unwrap().status()
    }

    #[test]
    fn mark_lost_and_damaged_change_the_stored_status() {
        let mut s = service();
        s.mark_book_damaged(BookId(1)).unwrap();
        assert_eq!(status(&s), BookStatus::Damaged);
        s.mark_book_lost(BookId(1)).unwrap();
        assert_eq!(status(&s), BookStatus::Lost);
    }

    #[test]
    fn a_book_on_loan_must_be_returned_before_marking_it() {
        let mut s = service();
        let loan = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert_eq!(
            s.mark_book_lost(BookId(1)),
            Err(LibrisError::BookStillBorrowed(BookId(1)))
        );
        assert_eq!(
            s.mark_book_damaged(BookId(1)),
            Err(LibrisError::BookStillBorrowed(BookId(1)))
        );
        assert_eq!(status(&s), BookStatus::Borrowed);

        s.return_book(loan, date(2026, 1, 5)).unwrap();
        s.mark_book_damaged(BookId(1)).unwrap();
        assert_eq!(status(&s), BookStatus::Damaged);
    }

    #[test]
    fn repair_makes_a_damaged_book_available() {
        let mut s = service();
        s.mark_book_damaged(BookId(1)).unwrap();
        s.repair_book(BookId(1)).unwrap();
        assert_eq!(status(&s), BookStatus::Available);
        assert!(
            s.lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
                .is_ok()
        );
    }

    #[test]
    fn only_a_damaged_book_can_be_repaired() {
        let mut s = service();
        assert_eq!(s.repair_book(BookId(1)), Err(LibrisError::BookNotDamaged));
        assert_eq!(status(&s), BookStatus::Available);
    }

    #[test]
    fn unknown_book_is_not_found_for_every_change() {
        let mut s = service();
        let missing = Err(LibrisError::BookNotFound(BookId(9)));
        assert_eq!(s.mark_book_lost(BookId(9)), missing);
        assert_eq!(s.mark_book_damaged(BookId(9)), missing);
        assert_eq!(s.repair_book(BookId(9)), missing);
    }
}
