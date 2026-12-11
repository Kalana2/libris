use std::cmp::Reverse;

use chrono::{Days, NaiveDate};

use crate::domain::book::{Book, BookId};
use crate::domain::error::LibrisError;
use crate::domain::loan::{Loan, LoanId};
use crate::domain::member::{Member, MemberId};
use crate::repository::{BookRepository, LoanRepository, Store};

/// How long a loan lasts, in days.
const LOAN_DAYS: u64 = 14;

/// Use cases of the library. Generic over the storage, so it works with
/// any `Store`.
///
/// A use case that checks something and then writes runs inside one
/// transaction, so it either happens completely or not at all.
pub struct LibraryService<S: Store> {
    store: S,
}

impl<S: Store> LibraryService<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    pub fn add_book(&mut self, book: Book) -> Result<(), LibrisError> {
        self.store.add_book(book)
    }

    pub fn add_member(&mut self, member: Member) -> Result<(), LibrisError> {
        self.store.add_member(member)
    }

    /// All books, ordered by ID.
    pub fn list_books(&self) -> Result<Vec<Book>, LibrisError> {
        self.store.list_books()
    }

    /// One book by ID.
    pub fn get_book(&self, id: BookId) -> Result<Book, LibrisError> {
        self.store.get_book(id)
    }

    /// All members, ordered by ID.
    pub fn list_members(&self) -> Result<Vec<Member>, LibrisError> {
        self.store.list_members()
    }

    /// All loans, ordered by ID.
    pub fn loans(&self) -> Result<Vec<Loan>, LibrisError> {
        self.store.list_loans()
    }

    pub fn get_loan(&self, id: LoanId) -> Result<Loan, LibrisError> {
        self.store.get_loan(id)
    }

    /// Books whose title or author contains `text`, ignoring case.
    pub fn find_books(&self, text: &str) -> Result<Vec<Book>, LibrisError> {
        let needle = text.to_lowercase();
        let books = self.store.list_books()?;
        Ok(books
            .into_iter()
            .filter(|b| {
                b.title().to_lowercase().contains(&needle)
                    || b.author().to_lowercase().contains(&needle)
            })
            .collect())
    }

    /// Removes a book. A book with an open loan cannot be removed.
    pub fn remove_book(&mut self, id: BookId) -> Result<Book, LibrisError> {
        self.store.transaction(|store| {
            ensure_not_on_loan(store, id)?;
            store.remove_book(id)
        })
    }

    /// Marks a book as lost. A book on loan must be returned first, so its
    /// loan can still be closed.
    pub fn mark_book_lost(&mut self, id: BookId) -> Result<(), LibrisError> {
        self.store.transaction(|store| {
            ensure_not_on_loan(store, id)?;
            change_book(store, id, |book| {
                book.mark_lost();
                Ok(())
            })
        })
    }

    /// Marks a book as damaged. A book on loan must be returned first.
    pub fn mark_book_damaged(&mut self, id: BookId) -> Result<(), LibrisError> {
        self.store.transaction(|store| {
            ensure_not_on_loan(store, id)?;
            change_book(store, id, |book| {
                book.mark_damaged();
                Ok(())
            })
        })
    }

    /// Repairs a damaged book, making it available again.
    pub fn repair_book(&mut self, id: BookId) -> Result<(), LibrisError> {
        self.store
            .transaction(|store| change_book(store, id, Book::repair))
    }

    /// Open loans past their due date with the number of days late,
    /// most overdue first.
    pub fn overdue_loans(&self, today: NaiveDate) -> Result<Vec<(Loan, i64)>, LibrisError> {
        let mut overdue: Vec<(Loan, i64)> = self
            .store
            .list_loans()?
            .into_iter()
            .filter_map(|loan| loan.days_overdue(today).map(|days| (loan, days)))
            .collect();
        overdue.sort_by_key(|(loan, days)| (Reverse(*days), loan.id().0));
        Ok(overdue)
    }

    /// Lends a book to a member for `LOAN_DAYS` days.
    ///
    /// Updating the book and adding the loan happen in one transaction: if
    /// either write fails, neither is kept, so there is never a borrowed
    /// book without a loan or a loan for a book still on the shelf.
    ///
    /// ```
    /// use chrono::NaiveDate;
    /// use libris::domain::book::{Book, BookId};
    /// use libris::domain::member::{Member, MemberId};
    /// use libris::repository::in_memory::InMemoryStore;
    /// use libris::service::library::LibraryService;
    ///
    /// let mut service = LibraryService::new(InMemoryStore::new());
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
    /// assert_eq!(service.loans().unwrap()[0].id(), loan_id);
    /// ```
    pub fn lend_book(
        &mut self,
        book_id: BookId,
        member_id: MemberId,
        today: NaiveDate,
    ) -> Result<LoanId, LibrisError> {
        self.store.transaction(|store| {
            store.get_member(member_id)?;

            let due = today
                .checked_add_days(Days::new(LOAN_DAYS))
                .ok_or(LibrisError::DateOutOfRange)?;
            let loan_id = next_loan_id(store)?;
            let loan = Loan::new(loan_id, book_id, member_id, today, due)?;

            let mut book = store.get_book(book_id)?;
            book.lend()?;

            store.update_book(book)?;
            store.add_loan(loan)?;
            Ok(loan_id)
        })
    }

    /// Records the return of a loan and makes the book available again,
    /// in one transaction (see `lend_book`).
    pub fn return_book(&mut self, loan_id: LoanId, today: NaiveDate) -> Result<(), LibrisError> {
        self.store.transaction(|store| {
            let mut loan = store.get_loan(loan_id)?;
            loan.mark_returned(today)?;
            let mut book = store.get_book(loan.book_id())?;
            book.return_book()?;

            store.update_book(book)?;
            store.update_loan(loan)
        })
    }
}

// The helpers below take the store as a parameter instead of `&self`:
// inside `self.store.transaction(|store| ..)` the store is already borrowed
// mutably, so the closure can only reach it through `store`. Each asks only
// for the traits it uses.

/// Fails with `BookNotFound` for an unknown book, or `BookStillBorrowed`
/// if the book has an open loan.
fn ensure_not_on_loan<S>(store: &S, id: BookId) -> Result<(), LibrisError>
where
    S: BookRepository + LoanRepository,
{
    store.get_book(id)?;
    let on_loan = store
        .list_loans()?
        .iter()
        .any(|l| l.book_id() == id && !l.is_returned());
    if on_loan {
        return Err(LibrisError::BookStillBorrowed(id));
    }
    Ok(())
}

/// Applies `change` to a copy of the book and stores the copy only if
/// the change succeeded.
fn change_book<S: BookRepository>(
    store: &mut S,
    id: BookId,
    change: impl FnOnce(&mut Book) -> Result<(), LibrisError>,
) -> Result<(), LibrisError> {
    let mut book = store.get_book(id)?;
    change(&mut book)?;
    store.update_book(book)
}

/// One more than the highest loan ID in storage, so IDs stay unique
/// across runs.
fn next_loan_id<S: LoanRepository>(store: &S) -> Result<LoanId, LibrisError> {
    let highest = store.list_loans()?.iter().map(|l| l.id().0).max();
    Ok(LoanId(highest.map_or(1, |h| h.saturating_add(1))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::book::BookStatus;
    use crate::repository::MemberRepository;
    use crate::repository::in_memory::InMemoryStore;

    type TestService = LibraryService<InMemoryStore>;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn service() -> TestService {
        let mut s = LibraryService::new(InMemoryStore::new());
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
        assert_eq!(s.list_books().unwrap().len(), 1);
        assert_eq!(s.list_books().unwrap()[0].id(), BookId(1));
    }

    #[test]
    fn list_members_returns_added_members() {
        let s = service();
        assert_eq!(s.list_members().unwrap().len(), 1);
        assert_eq!(s.list_members().unwrap()[0].id(), MemberId(1));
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
        assert_eq!(s.loans().unwrap().len(), 1);
        assert_eq!(s.loans().unwrap()[0].due_date(), date(2026, 1, 15));
    }

    #[test]
    fn lend_unknown_member_fails() {
        let mut s = service();
        assert_eq!(
            s.lend_book(BookId(1), MemberId(9), date(2026, 1, 1)),
            Err(LibrisError::MemberNotFound(MemberId(9)))
        );
        assert!(s.loans().unwrap().is_empty());
    }

    #[test]
    fn lend_unknown_book_fails() {
        let mut s = service();
        assert_eq!(
            s.lend_book(BookId(9), MemberId(1), date(2026, 1, 1)),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
        assert!(s.loans().unwrap().is_empty());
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
        assert_eq!(s.loans().unwrap().len(), 1);
    }

    #[test]
    fn return_book_closes_loan_and_frees_book() {
        let mut s = service();
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert_eq!(s.return_book(id, date(2026, 1, 5)), Ok(()));
        assert_eq!(s.loans().unwrap()[0].return_date(), Some(date(2026, 1, 5)));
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
        let mut lost = s.store.get_book(BookId(1)).unwrap();
        lost.mark_lost();
        s.store.update_book(lost).unwrap();
        assert_eq!(
            s.return_book(id, date(2026, 1, 5)),
            Err(LibrisError::BookLost)
        );
        assert!(!s.loans().unwrap()[0].is_returned());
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
        assert!(!s.store.get_book(BookId(1)).unwrap().is_available());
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

        let overdue = s.overdue_loans(date(2026, 2, 1)).unwrap();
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
        assert!(s.overdue_loans(date(2026, 3, 1)).unwrap().is_empty());
    }

    #[test]
    fn nothing_is_overdue_on_the_due_date() {
        let mut s = service();
        s.lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert!(s.overdue_loans(date(2026, 1, 15)).unwrap().is_empty());
        assert_eq!(s.overdue_loans(date(2026, 1, 16)).unwrap().len(), 1);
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

        let ids = |text: &str| -> Vec<u32> {
            s.find_books(text)
                .unwrap()
                .iter()
                .map(|b| b.id().0)
                .collect()
        };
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
        assert!(s.list_books().unwrap().is_empty());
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
        assert_eq!(s.list_books().unwrap().len(), 1);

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

    /// Which write `FailingStore` breaks.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum FailOn {
        AddLoan,
        UpdateLoan,
        ListLoans,
    }

    /// An `InMemoryStore` that fails one kind of write on purpose, like a
    /// full disk would. It proves that a failure halfway through a use case
    /// leaves nothing half done.
    #[derive(Debug, Clone)]
    struct FailingStore {
        inner: InMemoryStore,
        fail_on: Option<FailOn>,
    }

    impl FailingStore {
        fn check(&self, write: FailOn) -> Result<(), LibrisError> {
            if self.fail_on == Some(write) {
                return Err(LibrisError::Storage("disk full".into()));
            }
            Ok(())
        }
    }

    impl BookRepository for FailingStore {
        fn add_book(&mut self, book: Book) -> Result<(), LibrisError> {
            self.inner.add_book(book)
        }
        fn get_book(&self, id: BookId) -> Result<Book, LibrisError> {
            self.inner.get_book(id)
        }
        fn update_book(&mut self, book: Book) -> Result<(), LibrisError> {
            self.inner.update_book(book)
        }
        fn remove_book(&mut self, id: BookId) -> Result<Book, LibrisError> {
            self.inner.remove_book(id)
        }
        fn list_books(&self) -> Result<Vec<Book>, LibrisError> {
            self.inner.list_books()
        }
    }

    impl MemberRepository for FailingStore {
        fn add_member(&mut self, member: Member) -> Result<(), LibrisError> {
            self.inner.add_member(member)
        }
        fn get_member(&self, id: MemberId) -> Result<Member, LibrisError> {
            self.inner.get_member(id)
        }
        fn update_member(&mut self, member: Member) -> Result<(), LibrisError> {
            self.inner.update_member(member)
        }
        fn remove_member(&mut self, id: MemberId) -> Result<Member, LibrisError> {
            self.inner.remove_member(id)
        }
        fn list_members(&self) -> Result<Vec<Member>, LibrisError> {
            self.inner.list_members()
        }
    }

    impl LoanRepository for FailingStore {
        fn add_loan(&mut self, loan: Loan) -> Result<(), LibrisError> {
            self.check(FailOn::AddLoan)?;
            self.inner.add_loan(loan)
        }
        fn get_loan(&self, id: LoanId) -> Result<Loan, LibrisError> {
            self.inner.get_loan(id)
        }
        fn update_loan(&mut self, loan: Loan) -> Result<(), LibrisError> {
            self.check(FailOn::UpdateLoan)?;
            self.inner.update_loan(loan)
        }
        fn list_loans(&self) -> Result<Vec<Loan>, LibrisError> {
            self.check(FailOn::ListLoans)?;
            self.inner.list_loans()
        }
    }

    impl Store for FailingStore {
        fn transaction<T>(
            &mut self,
            work: impl FnOnce(&mut Self) -> Result<T, LibrisError>,
        ) -> Result<T, LibrisError> {
            let snapshot = self.inner.clone();
            let result = work(self);
            if result.is_err() {
                self.inner = snapshot;
            }
            result
        }
    }

    fn failing_service() -> LibraryService<FailingStore> {
        let mut store = FailingStore {
            inner: InMemoryStore::new(),
            fail_on: None,
        };
        let book = Book::builder()
            .id(BookId(1))
            .title("Dune")
            .author("Frank Herbert")
            .year(1965)
            .pages(412)
            .build()
            .unwrap();
        store.add_book(book).unwrap();
        store
            .add_member(Member::new(MemberId(1), "Alice", "alice@example.com").unwrap())
            .unwrap();
        LibraryService::new(store)
    }

    #[test]
    fn failed_loan_write_leaves_the_book_available() {
        let mut s = failing_service();
        s.store.fail_on = Some(FailOn::AddLoan);
        assert_eq!(
            s.lend_book(BookId(1), MemberId(1), date(2026, 1, 1)),
            Err(LibrisError::Storage("disk full".into()))
        );
        // The book was updated before the loan write failed; the
        // transaction undid it.
        assert!(s.get_book(BookId(1)).unwrap().is_available());
        assert!(s.loans().unwrap().is_empty());
    }

    #[test]
    fn failed_loan_update_leaves_the_book_borrowed_and_the_loan_open() {
        let mut s = failing_service();
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        s.store.fail_on = Some(FailOn::UpdateLoan);
        assert_eq!(
            s.return_book(id, date(2026, 1, 5)),
            Err(LibrisError::Storage("disk full".into()))
        );
        assert!(!s.get_book(BookId(1)).unwrap().is_available());
        assert!(!s.get_loan(id).unwrap().is_returned());

        // Once the store works again, the same return succeeds.
        s.store.fail_on = None;
        assert_eq!(s.return_book(id, date(2026, 1, 5)), Ok(()));
        assert!(s.get_book(BookId(1)).unwrap().is_available());
    }

    #[test]
    fn a_failed_read_is_an_error_not_an_empty_list() {
        let mut s = failing_service();
        s.lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        s.store.fail_on = Some(FailOn::ListLoans);
        let disk_full = Err(LibrisError::Storage("disk full".into()));

        // With an empty list, the book would look free of loans and be
        // removed, and the next loan would get ID 1 again.
        assert_eq!(s.remove_book(BookId(1)).map(|_| ()), disk_full);
        assert_eq!(s.loans().map(|_| ()), disk_full);
        assert!(s.get_book(BookId(1)).is_ok());
    }
}
