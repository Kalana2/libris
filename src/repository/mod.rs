pub mod in_memory;
pub mod json;

use crate::domain::book::{Book, BookId};
use crate::domain::error::LibrisError;
use crate::domain::loan::{Loan, LoanId};
use crate::domain::member::{Member, MemberId};

/// Storage for books. The service depends on this trait, not on a
/// concrete implementation.
///
/// Reads return owned values (`Book`, `Vec<Book>`), not references into the
/// storage: a database has no long-lived objects to point into, and the
/// caller must not depend on how a repository keeps its data.
pub trait BookRepository {
    /// Stores a new book. Fails if the ID is already used.
    fn add(&mut self, book: Book) -> Result<(), LibrisError>;

    fn get(&self, id: BookId) -> Result<Book, LibrisError>;

    /// Replaces the stored book that has the same ID.
    fn update(&mut self, book: Book) -> Result<(), LibrisError>;

    /// Removes and returns the book.
    fn remove(&mut self, id: BookId) -> Result<Book, LibrisError>;

    /// All books, ordered by ID.
    fn list(&self) -> Vec<Book>;
}

/// Storage for members. Kept separate from `BookRepository` so a user
/// of one never has to know about the other (Interface Segregation).
pub trait MemberRepository {
    /// Stores a new member. Fails if the ID is already used.
    fn add(&mut self, member: Member) -> Result<(), LibrisError>;

    fn get(&self, id: MemberId) -> Result<Member, LibrisError>;

    /// Replaces the stored member that has the same ID.
    fn update(&mut self, member: Member) -> Result<(), LibrisError>;

    /// Removes and returns the member.
    fn remove(&mut self, id: MemberId) -> Result<Member, LibrisError>;

    /// All members, ordered by ID.
    fn list(&self) -> Vec<Member>;
}

/// Storage for loans. Loans are history, so there is no `remove`.
pub trait LoanRepository {
    /// Stores a new loan. Fails if the ID is already used.
    fn add(&mut self, loan: Loan) -> Result<(), LibrisError>;

    fn get(&self, id: LoanId) -> Result<Loan, LibrisError>;

    /// Replaces the stored loan that has the same ID.
    fn update(&mut self, loan: Loan) -> Result<(), LibrisError>;

    /// All loans, ordered by ID.
    fn list(&self) -> Vec<Loan>;
}
