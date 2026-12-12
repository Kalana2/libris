//! The contract every `Store` must meet, written once and run against each
//! implementation. This is the Liskov Substitution Principle made
//! executable: if a store passes, the service can use it without knowing
//! which store it is.
//!
//! Each test is a generic function over `S: Store`. The `contract_tests!`
//! macro at the bottom turns each one into a `#[test]` per store, so a
//! failure names both the rule and the store, for example
//! `repository::contract::sqlite::loans_outlive_a_removed_book`.

use chrono::NaiveDate;

use super::{SessionRepository, Store, TokenRepository, UserRepository};
use crate::domain::book::{Book, BookId, BookStatus};
use crate::domain::error::LibrisError;
use crate::domain::event::{Action, Actor, Event, Origin};
use crate::domain::loan::{Loan, LoanId};
use crate::domain::member::{Member, MemberId};
use crate::domain::session::Session;
use crate::domain::token::ApiToken;
use crate::domain::user::{User, Username};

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

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn loan(id: u32, book_id: u32) -> Loan {
    Loan::new(
        LoanId(id),
        BookId(book_id),
        MemberId(1),
        date(2026, 1, 1),
        date(2026, 1, 15),
    )
    .unwrap()
}

fn book_ids<S: Store>(store: &S) -> Vec<u32> {
    store
        .list_books()
        .unwrap()
        .iter()
        .map(|b| b.id().0)
        .collect()
}

fn added_values_can_be_read_back<S: Store>(mut store: S) {
    store.add_book(book(1)).unwrap();
    store.add_member(member(1)).unwrap();
    store.add_loan(loan(1, 1)).unwrap();
    assert_eq!(store.get_book(BookId(1)).unwrap(), book(1));
    assert_eq!(store.get_member(MemberId(1)).unwrap(), member(1));
    assert_eq!(store.get_loan(LoanId(1)).unwrap(), loan(1, 1));
}

fn a_used_id_is_a_duplicate<S: Store>(mut store: S) {
    store.add_book(book(1)).unwrap();
    store.add_member(member(1)).unwrap();
    store.add_loan(loan(1, 1)).unwrap();
    assert_eq!(
        store.add_book(book(1)),
        Err(LibrisError::DuplicateBook(BookId(1)))
    );
    assert_eq!(
        store.add_member(member(1)),
        Err(LibrisError::DuplicateMember(MemberId(1)))
    );
    assert_eq!(
        store.add_loan(loan(1, 1)),
        Err(LibrisError::DuplicateLoan(LoanId(1)))
    );
}

fn unknown_ids_are_not_found<S: Store>(mut store: S) {
    let book_missing = Err(LibrisError::BookNotFound(BookId(9)));
    assert_eq!(store.get_book(BookId(9)), book_missing);
    assert_eq!(
        store.update_book(book(9)),
        Err(LibrisError::BookNotFound(BookId(9)))
    );
    assert_eq!(store.remove_book(BookId(9)), book_missing);

    let member_missing = Err(LibrisError::MemberNotFound(MemberId(9)));
    assert_eq!(store.get_member(MemberId(9)), member_missing);
    assert_eq!(
        store.update_member(member(9)),
        Err(LibrisError::MemberNotFound(MemberId(9)))
    );
    assert_eq!(store.remove_member(MemberId(9)), member_missing);

    assert_eq!(
        store.get_loan(LoanId(9)),
        Err(LibrisError::LoanNotFound(LoanId(9)))
    );
    assert_eq!(
        store.update_loan(loan(9, 1)),
        Err(LibrisError::LoanNotFound(LoanId(9)))
    );
}

fn update_replaces_the_stored_value<S: Store>(mut store: S) {
    store.add_book(book(1)).unwrap();
    store.add_member(member(1)).unwrap();
    store.add_loan(loan(1, 1)).unwrap();

    let mut lent = book(1);
    lent.lend().unwrap();
    store.update_book(lent).unwrap();
    let renamed = Member::new(MemberId(1), "Alicia", "alicia@example.com").unwrap();
    store.update_member(renamed.clone()).unwrap();
    let mut returned = loan(1, 1);
    returned.mark_returned(date(2026, 1, 5)).unwrap();
    store.update_loan(returned.clone()).unwrap();

    assert_eq!(
        store.get_book(BookId(1)).unwrap().status(),
        BookStatus::Borrowed
    );
    assert_eq!(store.get_member(MemberId(1)).unwrap(), renamed);
    assert_eq!(store.get_loan(LoanId(1)).unwrap(), returned);
}

fn remove_returns_the_value_and_forgets_it<S: Store>(mut store: S) {
    store.add_book(book(1)).unwrap();
    store.add_member(member(1)).unwrap();
    assert_eq!(store.remove_book(BookId(1)).unwrap(), book(1));
    assert_eq!(store.remove_member(MemberId(1)).unwrap(), member(1));
    assert!(store.list_books().unwrap().is_empty());
    assert!(store.list_members().unwrap().is_empty());
}

fn lists_are_ordered_by_id<S: Store>(mut store: S) {
    for id in [3, 1, 2] {
        store.add_book(book(id)).unwrap();
        store.add_member(member(id)).unwrap();
        store.add_loan(loan(id, 1)).unwrap();
    }
    assert_eq!(book_ids(&store), vec![1, 2, 3]);
    let member_ids: Vec<u32> = store
        .list_members()
        .unwrap()
        .iter()
        .map(|m| m.id().0)
        .collect();
    assert_eq!(member_ids, vec![1, 2, 3]);
    let loan_ids: Vec<u32> = store
        .list_loans()
        .unwrap()
        .iter()
        .map(|l| l.id().0)
        .collect();
    assert_eq!(loan_ids, vec![1, 2, 3]);
}

fn every_book_status_is_kept<S: Store>(mut store: S) {
    let changes: [fn(&mut Book); 4] = [
        |_| {},
        |b| b.lend().unwrap(),
        |b| b.mark_lost(),
        |b| b.mark_damaged(),
    ];
    for (id, change) in (1..).zip(changes) {
        let mut b = book(id);
        change(&mut b);
        store.add_book(b).unwrap();
    }
    let statuses: Vec<BookStatus> = store
        .list_books()
        .unwrap()
        .iter()
        .map(|b| b.status())
        .collect();
    assert_eq!(
        statuses,
        vec![
            BookStatus::Available,
            BookStatus::Borrowed,
            BookStatus::Lost,
            BookStatus::Damaged
        ]
    );
}

/// Text that would break a statement built by pasting strings together.
fn text_is_stored_exactly<S: Store>(mut store: S) {
    let tricky = "Robert'); DROP TABLE books; -- “Ñandú” 📚";
    let b = Book::builder()
        .id(BookId(1))
        .title(tricky)
        .author("O'Brien")
        .year(2000)
        .pages(1)
        .build()
        .unwrap();
    store.add_book(b).unwrap();
    store.add_book(book(2)).unwrap();
    let stored = store.get_book(BookId(1)).unwrap();
    assert_eq!(stored.title(), tricky);
    assert_eq!(stored.author(), "O'Brien");
    assert_eq!(book_ids(&store), vec![1, 2]);
}

/// Loans are history: removing a book keeps its (returned) loans.
fn loans_outlive_a_removed_book<S: Store>(mut store: S) {
    store.add_book(book(1)).unwrap();
    let mut returned = loan(1, 1);
    returned.mark_returned(date(2026, 1, 5)).unwrap();
    store.add_loan(returned.clone()).unwrap();

    store.remove_book(BookId(1)).unwrap();
    assert_eq!(store.get_loan(LoanId(1)).unwrap(), returned);
}

fn a_failed_transaction_undoes_every_write<S: Store>(mut store: S) {
    store.add_book(book(1)).unwrap();

    let result: Result<(), LibrisError> = store.transaction(|s| {
        s.add_book(book(2))?;
        s.add_member(member(1))?;
        s.add_loan(loan(1, 1))?;
        s.remove_book(BookId(1))?;
        Err(LibrisError::BookLost)
    });

    assert_eq!(result, Err(LibrisError::BookLost));
    assert_eq!(book_ids(&store), vec![1]);
    assert!(store.list_members().unwrap().is_empty());
    assert!(store.list_loans().unwrap().is_empty());
}

fn a_successful_transaction_keeps_every_write<S: Store>(mut store: S) {
    let value = store
        .transaction(|s| {
            s.add_book(book(1))?;
            s.add_member(member(1))?;
            Ok(42)
        })
        .unwrap();
    assert_eq!(value, 42);
    assert_eq!(book_ids(&store), vec![1]);
    assert_eq!(store.list_members().unwrap().len(), 1);
}

fn a_failed_inner_transaction_keeps_the_outer_writes<S: Store>(mut store: S) {
    store
        .transaction(|s| {
            s.add_book(book(1))?;
            let inner: Result<(), LibrisError> = s.transaction(|s| {
                s.add_book(book(2))?;
                Err(LibrisError::BookLost)
            });
            assert_eq!(inner, Err(LibrisError::BookLost));
            s.add_book(book(3))
        })
        .unwrap();
    assert_eq!(book_ids(&store), vec![1, 3]);
}

fn event(at: i64, action: Action) -> Event {
    Event::new(
        &Origin::new(Actor::CommandLine, at),
        action,
        format!("book {at}"),
    )
}

fn events_are_listed_newest_first_up_to_a_limit<S: Store>(mut store: S) {
    assert!(store.list_events(10).unwrap().is_empty());
    for at in 1..=3 {
        store.add_event(event(at, Action::BookAdded)).unwrap();
    }
    let times: Vec<i64> = store
        .list_events(2)
        .unwrap()
        .iter()
        .map(|e| e.at())
        .collect();
    assert_eq!(times, vec![3, 2]);
    assert_eq!(
        store.list_events(10).unwrap()[0],
        event(3, Action::BookAdded)
    );
}

fn a_failed_transaction_undoes_its_events_too<S: Store>(mut store: S) {
    store.add_event(event(1, Action::BookAdded)).unwrap();
    let result: Result<(), LibrisError> = store.transaction(|s| {
        s.add_event(event(2, Action::BookLost))?;
        Err(LibrisError::BookLost)
    });
    assert!(result.is_err());
    assert_eq!(
        store.list_events(10).unwrap(),
        vec![event(1, Action::BookAdded)]
    );
}

fn the_store_works_after_a_failed_transaction<S: Store>(mut store: S) {
    let failed: Result<(), LibrisError> = store.transaction(|s| {
        s.add_book(book(1))?;
        Err(LibrisError::BookLost)
    });
    assert!(failed.is_err());
    store.transaction(|s| s.add_book(book(2))).unwrap();
    store.add_book(book(3)).unwrap();
    assert_eq!(book_ids(&store), vec![2, 3]);
}

/// Generates `mod $store { #[test] fn <each contract test>() }`. `$open`
/// returns the store plus anything that must live as long as it (the JSON
/// store's temporary directory).
macro_rules! contract_tests {
    ($store:ident, $open:expr) => {
        contract_tests!(
            @each $store, $open,
            added_values_can_be_read_back,
            a_used_id_is_a_duplicate,
            unknown_ids_are_not_found,
            update_replaces_the_stored_value,
            remove_returns_the_value_and_forgets_it,
            lists_are_ordered_by_id,
            every_book_status_is_kept,
            text_is_stored_exactly,
            loans_outlive_a_removed_book,
            a_failed_transaction_undoes_every_write,
            a_successful_transaction_keeps_every_write,
            a_failed_inner_transaction_keeps_the_outer_writes,
            the_store_works_after_a_failed_transaction,
            events_are_listed_newest_first_up_to_a_limit,
            a_failed_transaction_undoes_its_events_too
        );
    };
    (@each $store:ident, $open:expr, $($test:ident),+) => {
        mod $store {
            $(
                #[test]
                fn $test() {
                    let (store, _keep_alive) = $open;
                    super::$test(store);
                }
            )+
        }
    };
}

contract_tests!(
    in_memory,
    (super::super::in_memory::InMemoryStore::new(), ())
);

contract_tests!(json, {
    let dir = tempfile::tempdir().unwrap();
    let store = super::super::json::JsonStore::open(dir.path()).unwrap();
    (store, dir)
});

contract_tests!(
    sqlite,
    (
        super::super::sqlite::SqliteStore::open_in_memory().unwrap(),
        ()
    )
);

// ---------------------------------------------------------------------------
// The account contract, for stores that implement `UserRepository`.
// ---------------------------------------------------------------------------

fn name(text: &str) -> Username {
    Username::new(text).unwrap()
}

fn user(text: &str) -> User {
    User::new(name(text), format!("$argon2id$v=19$fake-hash-of-{text}"))
}

fn users_can_be_added_read_and_listed_by_name<U: UserRepository>(mut users: U) {
    users.add_user(user("carol")).unwrap();
    users.add_user(user("alice")).unwrap();
    assert_eq!(users.get_user(&name("alice")).unwrap(), user("alice"));
    let names: Vec<String> = users
        .list_users()
        .unwrap()
        .iter()
        .map(|u| u.name().to_string())
        .collect();
    assert_eq!(names, vec!["alice", "carol"]);
}

fn a_taken_username_is_a_duplicate<U: UserRepository>(mut users: U) {
    users.add_user(user("alice")).unwrap();
    assert_eq!(
        users.add_user(user("alice")),
        Err(LibrisError::DuplicateUser(name("alice")))
    );
}

fn unknown_users_are_not_found<U: UserRepository>(mut users: U) {
    let missing = Err(LibrisError::UserNotFound(name("nobody")));
    assert_eq!(users.get_user(&name("nobody")), missing);
    assert_eq!(users.remove_user(&name("nobody")), missing);
}

fn a_removed_user_is_gone<U: UserRepository>(mut users: U) {
    users.add_user(user("alice")).unwrap();
    assert_eq!(users.remove_user(&name("alice")).unwrap(), user("alice"));
    assert!(users.list_users().unwrap().is_empty());
}

fn session(hash_digit: char, user_name: &str, expires_at: i64) -> Session {
    Session::new(
        hash_digit.to_string().repeat(64),
        name(user_name),
        expires_at,
    )
}

fn sessions_are_found_by_their_token_hash<U: SessionRepository>(mut sessions: U) {
    sessions.add_session(session('a', "alice", 100)).unwrap();
    let hash = "a".repeat(64);
    assert_eq!(
        sessions.get_session(&hash).unwrap(),
        Some(session('a', "alice", 100))
    );
    assert_eq!(sessions.get_session(&"b".repeat(64)).unwrap(), None);
    sessions.remove_session(&hash).unwrap();
    assert_eq!(sessions.get_session(&hash).unwrap(), None);
    // Removing it again is fine: signing out twice is not an error.
    assert_eq!(sessions.remove_session(&hash), Ok(()));
}

fn sessions_can_be_removed_per_user_and_when_expired<U: SessionRepository>(mut sessions: U) {
    sessions.add_session(session('a', "alice", 100)).unwrap();
    sessions.add_session(session('b', "alice", 300)).unwrap();
    sessions.add_session(session('c', "carol", 300)).unwrap();
    sessions.add_session(session('d', "carol", 200)).unwrap();

    sessions.remove_expired_sessions(200).unwrap(); // a (100) and d (200) are expired
    assert_eq!(sessions.get_session(&"a".repeat(64)).unwrap(), None);
    assert_eq!(sessions.get_session(&"d".repeat(64)).unwrap(), None);

    sessions.remove_sessions_of(&name("alice")).unwrap();
    assert_eq!(sessions.get_session(&"b".repeat(64)).unwrap(), None);
    assert!(sessions.get_session(&"c".repeat(64)).unwrap().is_some());
}

fn api_token(hash_digit: char, user_name: &str, token_name: &str) -> ApiToken {
    ApiToken::new(
        hash_digit.to_string().repeat(64),
        name(user_name),
        token_name,
        false,
        7,
    )
    .unwrap()
}

fn tokens_are_found_by_hash_and_listed_by_user_then_name<U: TokenRepository>(mut tokens: U) {
    tokens.add_token(api_token('a', "carol", "ci")).unwrap();
    tokens.add_token(api_token('b', "alice", "zeta")).unwrap();
    tokens.add_token(api_token('c', "alice", "alpha")).unwrap();
    assert_eq!(
        tokens.get_token(&"b".repeat(64)).unwrap(),
        Some(api_token('b', "alice", "zeta"))
    );
    assert_eq!(tokens.get_token(&"f".repeat(64)).unwrap(), None);
    let order: Vec<(String, String)> = tokens
        .list_tokens()
        .unwrap()
        .iter()
        .map(|t| (t.user().to_string(), t.name().to_string()))
        .collect();
    assert_eq!(
        order,
        vec![
            ("alice".into(), "alpha".into()),
            ("alice".into(), "zeta".into()),
            ("carol".into(), "ci".into())
        ]
    );
}

fn token_names_are_unique_per_user<U: TokenRepository>(mut tokens: U) {
    tokens.add_token(api_token('a', "alice", "ci")).unwrap();
    assert_eq!(
        tokens.add_token(api_token('b', "alice", "ci")),
        Err(LibrisError::DuplicateToken(name("alice"), "ci".into()))
    );
    assert!(tokens.add_token(api_token('c', "carol", "ci")).is_ok());
}

fn tokens_are_revoked_by_name_or_by_user<U: TokenRepository>(mut tokens: U) {
    tokens.add_token(api_token('a', "alice", "ci")).unwrap();
    tokens.add_token(api_token('b', "alice", "backup")).unwrap();
    tokens.add_token(api_token('c', "carol", "ci")).unwrap();
    assert_eq!(
        tokens.remove_token(&name("alice"), "ci").unwrap(),
        api_token('a', "alice", "ci")
    );
    assert_eq!(
        tokens.remove_token(&name("alice"), "ci"),
        Err(LibrisError::TokenNotFound(name("alice"), "ci".into()))
    );
    tokens.remove_tokens_of(&name("alice")).unwrap();
    assert_eq!(
        tokens.list_tokens().unwrap(),
        vec![api_token('c', "carol", "ci")]
    );
}

macro_rules! user_contract_tests {
    ($store:ident, $open:expr) => {
        mod $store {
            #[test]
            fn users_can_be_added_read_and_listed_by_name() {
                super::users_can_be_added_read_and_listed_by_name($open);
            }
            #[test]
            fn a_taken_username_is_a_duplicate() {
                super::a_taken_username_is_a_duplicate($open);
            }
            #[test]
            fn unknown_users_are_not_found() {
                super::unknown_users_are_not_found($open);
            }
            #[test]
            fn a_removed_user_is_gone() {
                super::a_removed_user_is_gone($open);
            }
            #[test]
            fn sessions_are_found_by_their_token_hash() {
                super::sessions_are_found_by_their_token_hash($open);
            }
            #[test]
            fn sessions_can_be_removed_per_user_and_when_expired() {
                super::sessions_can_be_removed_per_user_and_when_expired($open);
            }
            #[test]
            fn tokens_are_found_by_hash_and_listed_by_user_then_name() {
                super::tokens_are_found_by_hash_and_listed_by_user_then_name($open);
            }
            #[test]
            fn token_names_are_unique_per_user() {
                super::token_names_are_unique_per_user($open);
            }
            #[test]
            fn tokens_are_revoked_by_name_or_by_user() {
                super::tokens_are_revoked_by_name_or_by_user($open);
            }
        }
    };
}

mod users {
    use super::*;

    user_contract_tests!(
        in_memory,
        crate::repository::in_memory::InMemoryStore::new()
    );
    user_contract_tests!(
        sqlite,
        crate::repository::sqlite::SqliteStore::open_in_memory().unwrap()
    );
}
