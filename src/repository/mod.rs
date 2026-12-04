pub mod in_memory;

use crate::domain::book::{Book, BookId};
use crate::domain::error::LibrisError;
use crate::domain::member::{Member, MemberId};

/// Storage for books. The service depends on this trait, not on a
/// concrete implementation.
pub trait BookRepository {
    /// Stores a new book. Fails if the ID is already used.
    fn add(&mut self, book: Book) -> Result<(), LibrisError>;

    fn get(&self, id: BookId) -> Result<&Book, LibrisError>;

    /// Mutable access, so the service can call `lend()` and similar.
    fn get_mut(&mut self, id: BookId) -> Result<&mut Book, LibrisError>;

    /// Removes and returns the book.
    fn remove(&mut self, id: BookId) -> Result<Book, LibrisError>;

    /// All books, ordered by ID.
    fn list(&self) -> Vec<&Book>;
}

/// Storage for members. Kept separate from `BookRepository` so a user
/// of one never has to know about the other (Interface Segregation).
pub trait MemberRepository {
    /// Stores a new member. Fails if the ID is already used.
    fn add(&mut self, member: Member) -> Result<(), LibrisError>;

    fn get(&self, id: MemberId) -> Result<&Member, LibrisError>;

    fn get_mut(&mut self, id: MemberId) -> Result<&mut Member, LibrisError>;

    /// Removes and returns the member.
    fn remove(&mut self, id: MemberId) -> Result<Member, LibrisError>;

    /// All members, ordered by ID.
    fn list(&self) -> Vec<&Member>;
}
