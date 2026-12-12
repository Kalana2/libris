#[cfg(test)]
mod contract;
pub mod in_memory;
pub mod json;
mod records;
pub mod sqlite;
pub mod transfer;

use crate::domain::book::{Book, BookId};
use crate::domain::error::LibrisError;
use crate::domain::event::Event;
use crate::domain::loan::{Loan, LoanId};
use crate::domain::member::{Member, MemberId};
use crate::domain::session::Session;
use crate::domain::token::ApiToken;
use crate::domain::user::{User, Username};

/// Storage for books. The service depends on this trait, not on a
/// concrete implementation.
///
/// Reads return owned values (`Book`, `Vec<Book>`), not references into the
/// storage: a database has no long-lived objects to point into, and the
/// caller must not depend on how a repository keeps its data.
///
/// Every method returns `Result`, reads included: reading a database can
/// fail, and an empty list in place of an error would be a wrong answer.
///
/// The method names say which entity they are for (`add_book`, not `add`),
/// because one store implements all three traits: with plain `add` on each,
/// `store.add(..)` would be ambiguous.
pub trait BookRepository {
    /// Stores a new book. Fails if the ID is already used.
    fn add_book(&mut self, book: Book) -> Result<(), LibrisError>;

    fn get_book(&self, id: BookId) -> Result<Book, LibrisError>;

    /// Replaces the stored book that has the same ID.
    fn update_book(&mut self, book: Book) -> Result<(), LibrisError>;

    /// Removes and returns the book.
    fn remove_book(&mut self, id: BookId) -> Result<Book, LibrisError>;

    /// All books, ordered by ID.
    fn list_books(&self) -> Result<Vec<Book>, LibrisError>;
}

/// Storage for members. Kept separate from `BookRepository` so a user
/// of one never has to know about the other (Interface Segregation).
pub trait MemberRepository {
    /// Stores a new member. Fails if the ID is already used.
    fn add_member(&mut self, member: Member) -> Result<(), LibrisError>;

    fn get_member(&self, id: MemberId) -> Result<Member, LibrisError>;

    /// Replaces the stored member that has the same ID.
    fn update_member(&mut self, member: Member) -> Result<(), LibrisError>;

    /// Removes and returns the member.
    fn remove_member(&mut self, id: MemberId) -> Result<Member, LibrisError>;

    /// All members, ordered by ID.
    fn list_members(&self) -> Result<Vec<Member>, LibrisError>;
}

/// Storage for loans. Loans are history, so there is no `remove`.
pub trait LoanRepository {
    /// Stores a new loan. Fails if the ID is already used.
    fn add_loan(&mut self, loan: Loan) -> Result<(), LibrisError>;

    fn get_loan(&self, id: LoanId) -> Result<Loan, LibrisError>;

    /// Replaces the stored loan that has the same ID.
    fn update_loan(&mut self, loan: Loan) -> Result<(), LibrisError>;

    /// All loans, ordered by ID.
    fn list_loans(&self) -> Result<Vec<Loan>, LibrisError>;
}

/// Storage for librarian accounts.
///
/// Not part of `Store`: accounts are not library data. Import and export
/// copy the library only, and a JSON directory has no accounts at all, so
/// only the stores that can hold accounts implement this.
pub trait UserRepository {
    /// Stores a new user. Fails if the name is taken.
    fn add_user(&mut self, user: User) -> Result<(), LibrisError>;

    fn get_user(&self, name: &Username) -> Result<User, LibrisError>;

    /// Removes and returns the user.
    fn remove_user(&mut self, name: &Username) -> Result<User, LibrisError>;

    /// All users, ordered by name.
    fn list_users(&self) -> Result<Vec<User>, LibrisError>;
}

/// Storage for sign-in sessions, looked up by the hash of their token.
pub trait SessionRepository {
    fn add_session(&mut self, session: Session) -> Result<(), LibrisError>;

    /// `None` if no session has this token hash.
    fn get_session(&self, token_hash: &str) -> Result<Option<Session>, LibrisError>;

    /// Ends one session. Ending a session that does not exist is not an
    /// error: signing out twice is fine.
    fn remove_session(&mut self, token_hash: &str) -> Result<(), LibrisError>;

    /// Ends every session of one user (when the account is removed).
    fn remove_sessions_of(&mut self, user: &Username) -> Result<(), LibrisError>;

    /// Deletes sessions that expired at or before `now`.
    fn remove_expired_sessions(&mut self, now: i64) -> Result<(), LibrisError>;
}

/// Storage for API tokens, looked up by the hash of the token.
pub trait TokenRepository {
    /// Stores a new token. Fails with `DuplicateToken` if the user already
    /// has a token with this name.
    fn add_token(&mut self, token: ApiToken) -> Result<(), LibrisError>;

    /// `None` if no token has this hash.
    fn get_token(&self, token_hash: &str) -> Result<Option<ApiToken>, LibrisError>;

    /// All tokens, ordered by user, then name.
    fn list_tokens(&self) -> Result<Vec<ApiToken>, LibrisError>;

    /// Revokes one token. Fails with `TokenNotFound` if there is none.
    fn remove_token(&mut self, user: &Username, name: &str) -> Result<ApiToken, LibrisError>;

    /// Revokes every token of one user (when the account is removed).
    fn remove_tokens_of(&mut self, user: &Username) -> Result<(), LibrisError>;
}

/// The audit log. Part of `Store`, so an event is written in the same
/// transaction as the change it records: both are kept, or neither.
pub trait EventRepository {
    /// Appends one event.
    fn add_event(&mut self, event: Event) -> Result<(), LibrisError>;

    /// The newest `limit` events, newest first.
    fn list_events(&self, limit: usize) -> Result<Vec<Event>, LibrisError>;
}

/// All the storage the service needs, plus transactions (the Unit of Work
/// pattern): several writes that succeed or fail together.
pub trait Store: BookRepository + MemberRepository + LoanRepository + EventRepository {
    /// Runs `work` as one unit. If it returns `Ok`, every write it made is
    /// kept. If it returns `Err`, every write it made is undone and the
    /// error is returned.
    fn transaction<T>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T, LibrisError>,
    ) -> Result<T, LibrisError>;
}
