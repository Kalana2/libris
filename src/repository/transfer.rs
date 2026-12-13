//! Copying a whole library from one store to another. `libris import`
//! copies JSON files into the database; `libris export` copies the database
//! out to JSON files (for backups, or to read and diff by hand). The audit
//! log goes along: a backup without its history would be incomplete.

use super::{BookRepository, EventRepository, LoanRepository, MemberRepository, Store};
use crate::domain::error::LibrisError;

/// How much was copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Copied {
    pub books: usize,
    pub members: usize,
    pub loans: usize,
    /// Lines of the audit log.
    pub events: usize,
}

/// Copies every book, member and loan from `from` into `to`, keeping their
/// IDs and states, in one transaction: either everything arrives or nothing
/// does.
///
/// `to` must be empty. Merging two libraries would need rules (whose book 7
/// wins?) that Libris does not have, so it refuses instead of guessing.
///
/// `from` is only read, so it needs only the three repository traits, not
/// `Store`: any combination of stores works, in either direction.
pub fn copy_all<F, T>(from: &F, to: &mut T) -> Result<Copied, LibrisError>
where
    F: BookRepository + MemberRepository + LoanRepository + EventRepository,
    T: Store,
{
    let books = from.list_books()?;
    let members = from.list_members()?;
    let loans = from.list_loans()?;
    // Newest first from the store; added back oldest first, so the copy
    // keeps the order things happened in.
    let mut events = from.list_events(usize::MAX)?;
    events.reverse();
    let copied = Copied {
        books: books.len(),
        members: members.len(),
        loans: loans.len(),
        events: events.len(),
    };

    to.transaction(|to| {
        let empty = to.list_books()?.is_empty()
            && to.list_members()?.is_empty()
            && to.list_loans()?.is_empty()
            && to.list_events(1)?.is_empty();
        if !empty {
            return Err(LibrisError::Storage(
                "the target already holds a library; copy only into an empty one".into(),
            ));
        }
        for book in books {
            to.add_book(book)?;
        }
        for member in members {
            to.add_member(member)?;
        }
        for loan in loans {
            to.add_loan(loan)?;
        }
        for event in events {
            to.add_event(event)?;
        }
        Ok(copied)
    })
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::domain::book::{Book, BookId};
    use crate::domain::event::{Action, Actor, Event, Origin};
    use crate::domain::loan::{Loan, LoanId};
    use crate::domain::member::{Member, MemberId};
    use crate::repository::in_memory::InMemoryStore;
    use crate::repository::json::JsonStore;
    use crate::repository::sqlite::SqliteStore;

    fn date(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 1, d).unwrap()
    }

    /// Two books (one lent, one damaged), one member, one open and one
    /// returned loan.
    fn library() -> InMemoryStore {
        let mut store = InMemoryStore::new();
        for (id, title) in [(1, "Dune"), (2, "Emma")] {
            let book = Book::builder()
                .id(BookId(id))
                .title(title)
                .author("Someone")
                .year(1965)
                .pages(100)
                .build()
                .unwrap();
            store.add_book(book).unwrap();
        }
        let mut lent = store.get_book(BookId(1)).unwrap();
        lent.lend().unwrap();
        store.update_book(lent).unwrap();
        let mut damaged = store.get_book(BookId(2)).unwrap();
        damaged.mark_damaged();
        store.update_book(damaged).unwrap();
        store
            .add_member(Member::new(MemberId(1), "Alice", "alice@example.com").unwrap())
            .unwrap();
        let mut returned = Loan::new(LoanId(1), BookId(2), MemberId(1), date(1), date(15)).unwrap();
        returned.mark_returned(date(3)).unwrap();
        store.add_loan(returned).unwrap();
        store
            .add_loan(Loan::new(LoanId(2), BookId(1), MemberId(1), date(4), date(18)).unwrap())
            .unwrap();
        for (at, action) in [(1, Action::BookAdded), (2, Action::BookLent)] {
            let origin = Origin::new(Actor::CommandLine, at);
            store
                .add_event(Event::new(&origin, action, "book 1 \"Dune\""))
                .unwrap();
        }
        store
    }

    fn same_library<A, B>(a: &A, b: &B) -> bool
    where
        A: BookRepository + MemberRepository + LoanRepository + EventRepository,
        B: BookRepository + MemberRepository + LoanRepository + EventRepository,
    {
        a.list_books() == b.list_books()
            && a.list_members() == b.list_members()
            && a.list_loans() == b.list_loans()
            && a.list_events(usize::MAX) == b.list_events(usize::MAX)
    }

    #[test]
    fn a_library_survives_a_trip_through_every_store() {
        let original = library();
        let dir = tempfile::tempdir().unwrap();

        let mut sqlite = SqliteStore::open_in_memory().unwrap();
        let copied = copy_all(&original, &mut sqlite).unwrap();
        assert_eq!(
            copied,
            Copied {
                books: 2,
                members: 1,
                loans: 2,
                events: 2
            }
        );

        let mut json = JsonStore::open(dir.path()).unwrap();
        copy_all(&sqlite, &mut json).unwrap();
        let mut back = InMemoryStore::new();
        copy_all(&JsonStore::open(dir.path()).unwrap(), &mut back).unwrap();

        assert!(same_library(&original, &sqlite));
        assert!(same_library(&original, &back));
    }

    #[test]
    fn copying_into_a_non_empty_store_is_refused_and_changes_nothing() {
        let original = library();
        let mut target = SqliteStore::open_in_memory().unwrap();
        target
            .add_member(Member::new(MemberId(9), "Zed", "zed@example.com").unwrap())
            .unwrap();

        let result = copy_all(&original, &mut target);

        assert!(matches!(result, Err(LibrisError::Storage(m)) if m.contains("empty")));
        assert!(target.list_books().unwrap().is_empty());
        assert_eq!(target.list_members().unwrap().len(), 1);
    }
}
