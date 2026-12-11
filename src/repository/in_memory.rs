use std::collections::HashMap;

use super::{BookRepository, LoanRepository, MemberRepository};
use crate::domain::book::{Book, BookId};
use crate::domain::error::LibrisError;
use crate::domain::loan::{Loan, LoanId};
use crate::domain::member::{Member, MemberId};

/// Keeps books in a `HashMap` in memory. Data is lost when the program exits.
#[derive(Debug, Default)]
pub struct InMemoryBookRepository {
    books: HashMap<BookId, Book>,
}

impl InMemoryBookRepository {
    pub fn new() -> Self {
        Self::default()
    }
}

impl BookRepository for InMemoryBookRepository {
    fn add(&mut self, book: Book) -> Result<(), LibrisError> {
        let id = book.id();
        if self.books.contains_key(&id) {
            return Err(LibrisError::DuplicateBook(id));
        }
        self.books.insert(id, book);
        Ok(())
    }

    fn get(&self, id: BookId) -> Result<Book, LibrisError> {
        self.books
            .get(&id)
            .cloned()
            .ok_or(LibrisError::BookNotFound(id))
    }

    fn update(&mut self, book: Book) -> Result<(), LibrisError> {
        let id = book.id();
        match self.books.get_mut(&id) {
            Some(slot) => {
                *slot = book;
                Ok(())
            }
            None => Err(LibrisError::BookNotFound(id)),
        }
    }

    fn remove(&mut self, id: BookId) -> Result<Book, LibrisError> {
        self.books.remove(&id).ok_or(LibrisError::BookNotFound(id))
    }

    fn list(&self) -> Vec<Book> {
        let mut books: Vec<Book> = self.books.values().cloned().collect();
        books.sort_by_key(|b| b.id().0);
        books
    }
}

/// Keeps members in a `HashMap` in memory. Data is lost when the program exits.
#[derive(Debug, Default)]
pub struct InMemoryMemberRepository {
    members: HashMap<MemberId, Member>,
}

impl InMemoryMemberRepository {
    pub fn new() -> Self {
        Self::default()
    }
}

impl MemberRepository for InMemoryMemberRepository {
    fn add(&mut self, member: Member) -> Result<(), LibrisError> {
        let id = member.id();
        if self.members.contains_key(&id) {
            return Err(LibrisError::DuplicateMember(id));
        }
        self.members.insert(id, member);
        Ok(())
    }

    fn get(&self, id: MemberId) -> Result<Member, LibrisError> {
        self.members
            .get(&id)
            .cloned()
            .ok_or(LibrisError::MemberNotFound(id))
    }

    fn update(&mut self, member: Member) -> Result<(), LibrisError> {
        let id = member.id();
        match self.members.get_mut(&id) {
            Some(slot) => {
                *slot = member;
                Ok(())
            }
            None => Err(LibrisError::MemberNotFound(id)),
        }
    }

    fn remove(&mut self, id: MemberId) -> Result<Member, LibrisError> {
        self.members
            .remove(&id)
            .ok_or(LibrisError::MemberNotFound(id))
    }

    fn list(&self) -> Vec<Member> {
        let mut members: Vec<Member> = self.members.values().cloned().collect();
        members.sort_by_key(|m| m.id().0);
        members
    }
}

/// Keeps loans in a `HashMap` in memory. Data is lost when the program exits.
#[derive(Debug, Default)]
pub struct InMemoryLoanRepository {
    loans: HashMap<LoanId, Loan>,
}

impl InMemoryLoanRepository {
    pub fn new() -> Self {
        Self::default()
    }
}

impl LoanRepository for InMemoryLoanRepository {
    fn add(&mut self, loan: Loan) -> Result<(), LibrisError> {
        let id = loan.id();
        if self.loans.contains_key(&id) {
            return Err(LibrisError::DuplicateLoan(id));
        }
        self.loans.insert(id, loan);
        Ok(())
    }

    fn get(&self, id: LoanId) -> Result<Loan, LibrisError> {
        self.loans
            .get(&id)
            .cloned()
            .ok_or(LibrisError::LoanNotFound(id))
    }

    fn update(&mut self, loan: Loan) -> Result<(), LibrisError> {
        let id = loan.id();
        match self.loans.get_mut(&id) {
            Some(slot) => {
                *slot = loan;
                Ok(())
            }
            None => Err(LibrisError::LoanNotFound(id)),
        }
    }

    fn list(&self) -> Vec<Loan> {
        let mut loans: Vec<Loan> = self.loans.values().cloned().collect();
        loans.sort_by_key(|l| l.id().0);
        loans
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(id: u32) -> Book {
        Book::builder()
            .id(BookId(id))
            .title("Dune")
            .author("Frank Herbert")
            .year(1965)
            .pages(412)
            .build()
            .unwrap()
    }

    fn member(id: u32) -> Member {
        Member::new(MemberId(id), "Alice", "alice@example.com").unwrap()
    }

    #[test]
    fn add_then_get_member() {
        let mut repo = InMemoryMemberRepository::new();
        repo.add(member(1)).unwrap();
        assert_eq!(repo.get(MemberId(1)).unwrap().name(), "Alice");
    }

    #[test]
    fn add_duplicate_member_fails() {
        let mut repo = InMemoryMemberRepository::new();
        repo.add(member(1)).unwrap();
        assert_eq!(
            repo.add(member(1)),
            Err(LibrisError::DuplicateMember(MemberId(1)))
        );
    }

    #[test]
    fn get_missing_member_fails() {
        let repo = InMemoryMemberRepository::new();
        assert_eq!(
            repo.get(MemberId(9)),
            Err(LibrisError::MemberNotFound(MemberId(9)))
        );
    }

    #[test]
    fn update_missing_member_fails() {
        let mut repo = InMemoryMemberRepository::new();
        assert_eq!(
            repo.update(member(9)),
            Err(LibrisError::MemberNotFound(MemberId(9)))
        );
    }

    #[test]
    fn update_replaces_stored_member() {
        let mut repo = InMemoryMemberRepository::new();
        repo.add(member(1)).unwrap();
        let replacement = Member::new(MemberId(1), "Alicia", "alicia@example.com").unwrap();
        repo.update(replacement).unwrap();
        assert_eq!(repo.get(MemberId(1)).unwrap().name(), "Alicia");
    }

    #[test]
    fn remove_member_returns_it_and_deletes_it() {
        let mut repo = InMemoryMemberRepository::new();
        repo.add(member(1)).unwrap();
        assert_eq!(repo.remove(MemberId(1)).unwrap().id(), MemberId(1));
        assert_eq!(
            repo.remove(MemberId(1)),
            Err(LibrisError::MemberNotFound(MemberId(1)))
        );
    }

    #[test]
    fn list_members_sorted_by_id() {
        let mut repo = InMemoryMemberRepository::new();
        repo.add(member(3)).unwrap();
        repo.add(member(1)).unwrap();
        repo.add(member(2)).unwrap();
        let ids: Vec<u32> = repo.list().iter().map(|m| m.id().0).collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }

    #[test]
    fn add_then_get() {
        let mut repo = InMemoryBookRepository::new();
        repo.add(book(1)).unwrap();
        assert_eq!(repo.get(BookId(1)).unwrap().title(), "Dune");
    }

    #[test]
    fn add_duplicate_fails() {
        let mut repo = InMemoryBookRepository::new();
        repo.add(book(1)).unwrap();
        assert_eq!(
            repo.add(book(1)),
            Err(LibrisError::DuplicateBook(BookId(1)))
        );
    }

    #[test]
    fn get_missing_fails() {
        let repo = InMemoryBookRepository::new();
        assert_eq!(
            repo.get(BookId(9)),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
    }

    #[test]
    fn update_replaces_stored_book() {
        let mut repo = InMemoryBookRepository::new();
        repo.add(book(1)).unwrap();
        let mut changed = repo.get(BookId(1)).unwrap().clone();
        changed.lend().unwrap();
        repo.update(changed).unwrap();
        assert!(!repo.get(BookId(1)).unwrap().is_available());
    }

    #[test]
    fn update_missing_book_fails() {
        let mut repo = InMemoryBookRepository::new();
        assert_eq!(
            repo.update(book(9)),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
    }

    #[test]
    fn remove_returns_book_and_deletes_it() {
        let mut repo = InMemoryBookRepository::new();
        repo.add(book(1)).unwrap();
        assert_eq!(repo.remove(BookId(1)).unwrap().id(), BookId(1));
        assert_eq!(
            repo.remove(BookId(1)),
            Err(LibrisError::BookNotFound(BookId(1)))
        );
    }

    #[test]
    fn list_is_sorted_by_id() {
        let mut repo = InMemoryBookRepository::new();
        repo.add(book(3)).unwrap();
        repo.add(book(1)).unwrap();
        repo.add(book(2)).unwrap();
        let ids: Vec<u32> = repo.list().iter().map(|b| b.id().0).collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }

    fn loan(id: u32) -> Loan {
        let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let due = chrono::NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        Loan::new(LoanId(id), BookId(1), MemberId(1), start, due).unwrap()
    }

    #[test]
    fn add_then_get_loan() {
        let mut repo = InMemoryLoanRepository::new();
        repo.add(loan(1)).unwrap();
        assert_eq!(repo.get(LoanId(1)).unwrap().book_id(), BookId(1));
    }

    #[test]
    fn add_duplicate_loan_fails() {
        let mut repo = InMemoryLoanRepository::new();
        repo.add(loan(1)).unwrap();
        assert_eq!(
            repo.add(loan(1)),
            Err(LibrisError::DuplicateLoan(LoanId(1)))
        );
    }

    #[test]
    fn get_missing_loan_fails() {
        let repo = InMemoryLoanRepository::new();
        assert_eq!(
            repo.get(LoanId(9)),
            Err(LibrisError::LoanNotFound(LoanId(9)))
        );
    }

    #[test]
    fn update_replaces_stored_loan() {
        let mut repo = InMemoryLoanRepository::new();
        repo.add(loan(1)).unwrap();
        let mut changed = repo.get(LoanId(1)).unwrap().clone();
        let returned = chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        changed.mark_returned(returned).unwrap();
        repo.update(changed).unwrap();
        assert!(repo.get(LoanId(1)).unwrap().is_returned());
    }

    #[test]
    fn update_missing_loan_fails() {
        let mut repo = InMemoryLoanRepository::new();
        assert_eq!(
            repo.update(loan(9)),
            Err(LibrisError::LoanNotFound(LoanId(9)))
        );
    }

    #[test]
    fn list_loans_sorted_by_id() {
        let mut repo = InMemoryLoanRepository::new();
        repo.add(loan(3)).unwrap();
        repo.add(loan(1)).unwrap();
        repo.add(loan(2)).unwrap();
        let ids: Vec<u32> = repo.list().iter().map(|l| l.id().0).collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }
}
