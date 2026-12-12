use std::collections::HashMap;

use super::{
    BookRepository, EventRepository, LoanRepository, MemberRepository, SessionRepository, Store,
    TokenRepository, UserRepository,
};
use crate::domain::book::{Book, BookId};
use crate::domain::error::LibrisError;
use crate::domain::event::Event;
use crate::domain::loan::{Loan, LoanId};
use crate::domain::member::{Member, MemberId};
use crate::domain::session::Session;
use crate::domain::token::ApiToken;
use crate::domain::user::{User, Username};

/// Keeps books, members and loans in `HashMap`s in memory. Data is lost
/// when the program exits.
///
/// `Clone` is what makes transactions cheap to write: a transaction keeps a
/// copy of the whole store and puts it back if the work fails.
#[derive(Debug, Default, Clone)]
pub struct InMemoryStore {
    books: HashMap<BookId, Book>,
    members: HashMap<MemberId, Member>,
    loans: HashMap<LoanId, Loan>,
    users: HashMap<Username, User>,
    sessions: HashMap<String, Session>,
    tokens: HashMap<String, ApiToken>,
    /// Oldest first, in the order they happened.
    events: Vec<Event>,
}

impl InMemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl BookRepository for InMemoryStore {
    fn add_book(&mut self, book: Book) -> Result<(), LibrisError> {
        let id = book.id();
        if self.books.contains_key(&id) {
            return Err(LibrisError::DuplicateBook(id));
        }
        self.books.insert(id, book);
        Ok(())
    }

    fn get_book(&self, id: BookId) -> Result<Book, LibrisError> {
        self.books
            .get(&id)
            .cloned()
            .ok_or(LibrisError::BookNotFound(id))
    }

    fn update_book(&mut self, book: Book) -> Result<(), LibrisError> {
        let id = book.id();
        match self.books.get_mut(&id) {
            Some(slot) => {
                *slot = book;
                Ok(())
            }
            None => Err(LibrisError::BookNotFound(id)),
        }
    }

    fn remove_book(&mut self, id: BookId) -> Result<Book, LibrisError> {
        self.books.remove(&id).ok_or(LibrisError::BookNotFound(id))
    }

    fn list_books(&self) -> Result<Vec<Book>, LibrisError> {
        let mut books: Vec<Book> = self.books.values().cloned().collect();
        books.sort_by_key(|b| b.id().0);
        Ok(books)
    }
}

impl MemberRepository for InMemoryStore {
    fn add_member(&mut self, member: Member) -> Result<(), LibrisError> {
        let id = member.id();
        if self.members.contains_key(&id) {
            return Err(LibrisError::DuplicateMember(id));
        }
        self.members.insert(id, member);
        Ok(())
    }

    fn get_member(&self, id: MemberId) -> Result<Member, LibrisError> {
        self.members
            .get(&id)
            .cloned()
            .ok_or(LibrisError::MemberNotFound(id))
    }

    fn update_member(&mut self, member: Member) -> Result<(), LibrisError> {
        let id = member.id();
        match self.members.get_mut(&id) {
            Some(slot) => {
                *slot = member;
                Ok(())
            }
            None => Err(LibrisError::MemberNotFound(id)),
        }
    }

    fn remove_member(&mut self, id: MemberId) -> Result<Member, LibrisError> {
        self.members
            .remove(&id)
            .ok_or(LibrisError::MemberNotFound(id))
    }

    fn list_members(&self) -> Result<Vec<Member>, LibrisError> {
        let mut members: Vec<Member> = self.members.values().cloned().collect();
        members.sort_by_key(|m| m.id().0);
        Ok(members)
    }
}

impl LoanRepository for InMemoryStore {
    fn add_loan(&mut self, loan: Loan) -> Result<(), LibrisError> {
        let id = loan.id();
        if self.loans.contains_key(&id) {
            return Err(LibrisError::DuplicateLoan(id));
        }
        self.loans.insert(id, loan);
        Ok(())
    }

    fn get_loan(&self, id: LoanId) -> Result<Loan, LibrisError> {
        self.loans
            .get(&id)
            .cloned()
            .ok_or(LibrisError::LoanNotFound(id))
    }

    fn update_loan(&mut self, loan: Loan) -> Result<(), LibrisError> {
        let id = loan.id();
        match self.loans.get_mut(&id) {
            Some(slot) => {
                *slot = loan;
                Ok(())
            }
            None => Err(LibrisError::LoanNotFound(id)),
        }
    }

    fn list_loans(&self) -> Result<Vec<Loan>, LibrisError> {
        let mut loans: Vec<Loan> = self.loans.values().cloned().collect();
        loans.sort_by_key(|l| l.id().0);
        Ok(loans)
    }
}

impl UserRepository for InMemoryStore {
    fn add_user(&mut self, user: User) -> Result<(), LibrisError> {
        let name = user.name().clone();
        if self.users.contains_key(&name) {
            return Err(LibrisError::DuplicateUser(name));
        }
        self.users.insert(name, user);
        Ok(())
    }

    fn get_user(&self, name: &Username) -> Result<User, LibrisError> {
        self.users
            .get(name)
            .cloned()
            .ok_or_else(|| LibrisError::UserNotFound(name.clone()))
    }

    fn remove_user(&mut self, name: &Username) -> Result<User, LibrisError> {
        self.users
            .remove(name)
            .ok_or_else(|| LibrisError::UserNotFound(name.clone()))
    }

    fn list_users(&self) -> Result<Vec<User>, LibrisError> {
        let mut users: Vec<User> = self.users.values().cloned().collect();
        users.sort_by(|a, b| a.name().cmp(b.name()));
        Ok(users)
    }
}

#[cfg(test)]
impl InMemoryStore {
    /// For tests that check no session was left behind.
    pub(crate) fn sessions_is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

impl SessionRepository for InMemoryStore {
    fn add_session(&mut self, session: Session) -> Result<(), LibrisError> {
        self.sessions
            .insert(session.token_hash().to_string(), session);
        Ok(())
    }

    fn get_session(&self, token_hash: &str) -> Result<Option<Session>, LibrisError> {
        Ok(self.sessions.get(token_hash).cloned())
    }

    fn remove_session(&mut self, token_hash: &str) -> Result<(), LibrisError> {
        self.sessions.remove(token_hash);
        Ok(())
    }

    fn remove_sessions_of(&mut self, user: &Username) -> Result<(), LibrisError> {
        self.sessions.retain(|_, session| session.user() != user);
        Ok(())
    }

    fn remove_expired_sessions(&mut self, now: i64) -> Result<(), LibrisError> {
        self.sessions.retain(|_, session| !session.is_expired(now));
        Ok(())
    }
}

impl TokenRepository for InMemoryStore {
    fn add_token(&mut self, token: ApiToken) -> Result<(), LibrisError> {
        let taken = self
            .tokens
            .values()
            .any(|t| t.user() == token.user() && t.name() == token.name());
        if taken {
            return Err(LibrisError::DuplicateToken(
                token.user().clone(),
                token.name().to_string(),
            ));
        }
        self.tokens.insert(token.token_hash().to_string(), token);
        Ok(())
    }

    fn get_token(&self, token_hash: &str) -> Result<Option<ApiToken>, LibrisError> {
        Ok(self.tokens.get(token_hash).cloned())
    }

    fn list_tokens(&self) -> Result<Vec<ApiToken>, LibrisError> {
        let mut tokens: Vec<ApiToken> = self.tokens.values().cloned().collect();
        tokens.sort_by(|a, b| (a.user(), a.name()).cmp(&(b.user(), b.name())));
        Ok(tokens)
    }

    fn remove_token(&mut self, user: &Username, name: &str) -> Result<ApiToken, LibrisError> {
        let hash = self
            .tokens
            .values()
            .find(|t| t.user() == user && t.name() == name)
            .map(|t| t.token_hash().to_string())
            .ok_or_else(|| LibrisError::TokenNotFound(user.clone(), name.to_string()))?;
        self.tokens
            .remove(&hash)
            .ok_or_else(|| LibrisError::TokenNotFound(user.clone(), name.to_string()))
    }

    fn remove_tokens_of(&mut self, user: &Username) -> Result<(), LibrisError> {
        self.tokens.retain(|_, token| token.user() != user);
        Ok(())
    }
}

impl EventRepository for InMemoryStore {
    fn add_event(&mut self, event: Event) -> Result<(), LibrisError> {
        self.events.push(event);
        Ok(())
    }

    fn list_events(&self, limit: usize) -> Result<Vec<Event>, LibrisError> {
        Ok(self.events.iter().rev().take(limit).cloned().collect())
    }
}

impl Store for InMemoryStore {
    /// Keeps a copy of the store, runs `work`, and puts the copy back if
    /// `work` fails. Nested transactions work the same way: each level
    /// keeps its own copy.
    fn transaction<T>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T, LibrisError>,
    ) -> Result<T, LibrisError> {
        let snapshot = self.clone();
        let result = work(self);
        if result.is_err() {
            *self = snapshot;
        }
        result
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
        let mut repo = InMemoryStore::new();
        repo.add_member(member(1)).unwrap();
        assert_eq!(repo.get_member(MemberId(1)).unwrap().name(), "Alice");
    }

    #[test]
    fn add_duplicate_member_fails() {
        let mut repo = InMemoryStore::new();
        repo.add_member(member(1)).unwrap();
        assert_eq!(
            repo.add_member(member(1)),
            Err(LibrisError::DuplicateMember(MemberId(1)))
        );
    }

    #[test]
    fn get_missing_member_fails() {
        let repo = InMemoryStore::new();
        assert_eq!(
            repo.get_member(MemberId(9)),
            Err(LibrisError::MemberNotFound(MemberId(9)))
        );
    }

    #[test]
    fn update_missing_member_fails() {
        let mut repo = InMemoryStore::new();
        assert_eq!(
            repo.update_member(member(9)),
            Err(LibrisError::MemberNotFound(MemberId(9)))
        );
    }

    #[test]
    fn update_replaces_stored_member() {
        let mut repo = InMemoryStore::new();
        repo.add_member(member(1)).unwrap();
        let replacement = Member::new(MemberId(1), "Alicia", "alicia@example.com").unwrap();
        repo.update_member(replacement).unwrap();
        assert_eq!(repo.get_member(MemberId(1)).unwrap().name(), "Alicia");
    }

    #[test]
    fn remove_member_returns_it_and_deletes_it() {
        let mut repo = InMemoryStore::new();
        repo.add_member(member(1)).unwrap();
        assert_eq!(repo.remove_member(MemberId(1)).unwrap().id(), MemberId(1));
        assert_eq!(
            repo.remove_member(MemberId(1)),
            Err(LibrisError::MemberNotFound(MemberId(1)))
        );
    }

    #[test]
    fn list_members_sorted_by_id() {
        let mut repo = InMemoryStore::new();
        repo.add_member(member(3)).unwrap();
        repo.add_member(member(1)).unwrap();
        repo.add_member(member(2)).unwrap();
        let ids: Vec<u32> = repo
            .list_members()
            .unwrap()
            .iter()
            .map(|m| m.id().0)
            .collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }

    #[test]
    fn add_then_get() {
        let mut repo = InMemoryStore::new();
        repo.add_book(book(1)).unwrap();
        assert_eq!(repo.get_book(BookId(1)).unwrap().title(), "Dune");
    }

    #[test]
    fn add_duplicate_fails() {
        let mut repo = InMemoryStore::new();
        repo.add_book(book(1)).unwrap();
        assert_eq!(
            repo.add_book(book(1)),
            Err(LibrisError::DuplicateBook(BookId(1)))
        );
    }

    #[test]
    fn get_missing_fails() {
        let repo = InMemoryStore::new();
        assert_eq!(
            repo.get_book(BookId(9)),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
    }

    #[test]
    fn update_replaces_stored_book() {
        let mut repo = InMemoryStore::new();
        repo.add_book(book(1)).unwrap();
        let mut changed = repo.get_book(BookId(1)).unwrap();
        changed.lend().unwrap();
        repo.update_book(changed).unwrap();
        assert!(!repo.get_book(BookId(1)).unwrap().is_available());
    }

    #[test]
    fn update_missing_book_fails() {
        let mut repo = InMemoryStore::new();
        assert_eq!(
            repo.update_book(book(9)),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
    }

    #[test]
    fn remove_returns_book_and_deletes_it() {
        let mut repo = InMemoryStore::new();
        repo.add_book(book(1)).unwrap();
        assert_eq!(repo.remove_book(BookId(1)).unwrap().id(), BookId(1));
        assert_eq!(
            repo.remove_book(BookId(1)),
            Err(LibrisError::BookNotFound(BookId(1)))
        );
    }

    #[test]
    fn list_is_sorted_by_id() {
        let mut repo = InMemoryStore::new();
        repo.add_book(book(3)).unwrap();
        repo.add_book(book(1)).unwrap();
        repo.add_book(book(2)).unwrap();
        let ids: Vec<u32> = repo
            .list_books()
            .unwrap()
            .iter()
            .map(|b| b.id().0)
            .collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }

    fn loan(id: u32) -> Loan {
        let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let due = chrono::NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        Loan::new(LoanId(id), BookId(1), MemberId(1), start, due).unwrap()
    }

    #[test]
    fn add_then_get_loan() {
        let mut repo = InMemoryStore::new();
        repo.add_loan(loan(1)).unwrap();
        assert_eq!(repo.get_loan(LoanId(1)).unwrap().book_id(), BookId(1));
    }

    #[test]
    fn add_duplicate_loan_fails() {
        let mut repo = InMemoryStore::new();
        repo.add_loan(loan(1)).unwrap();
        assert_eq!(
            repo.add_loan(loan(1)),
            Err(LibrisError::DuplicateLoan(LoanId(1)))
        );
    }

    #[test]
    fn get_missing_loan_fails() {
        let repo = InMemoryStore::new();
        assert_eq!(
            repo.get_loan(LoanId(9)),
            Err(LibrisError::LoanNotFound(LoanId(9)))
        );
    }

    #[test]
    fn update_replaces_stored_loan() {
        let mut repo = InMemoryStore::new();
        repo.add_loan(loan(1)).unwrap();
        let mut changed = repo.get_loan(LoanId(1)).unwrap();
        let returned = chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        changed.mark_returned(returned).unwrap();
        repo.update_loan(changed).unwrap();
        assert!(repo.get_loan(LoanId(1)).unwrap().is_returned());
    }

    #[test]
    fn update_missing_loan_fails() {
        let mut repo = InMemoryStore::new();
        assert_eq!(
            repo.update_loan(loan(9)),
            Err(LibrisError::LoanNotFound(LoanId(9)))
        );
    }

    #[test]
    fn list_loans_sorted_by_id() {
        let mut repo = InMemoryStore::new();
        repo.add_loan(loan(3)).unwrap();
        repo.add_loan(loan(1)).unwrap();
        repo.add_loan(loan(2)).unwrap();
        let ids: Vec<u32> = repo
            .list_loans()
            .unwrap()
            .iter()
            .map(|l| l.id().0)
            .collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }
}
