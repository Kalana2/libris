use chrono::NaiveDate;
use libris::LibrisError;
use libris::domain::book::{Book, BookId};
use libris::domain::event::{Actor, Origin};
use libris::domain::loan::LoanId;
use libris::domain::member::{Member, MemberId};
use libris::repository::Store;
use libris::repository::json::JsonStore;
use libris::repository::sqlite::SqliteStore;
use libris::service::library::LibraryService;
use tempfile::TempDir;

/// Who makes the changes in these tests.
fn by() -> Origin {
    Origin::new(Actor::CommandLine, 1_800_000_000)
}

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

#[test]
fn json_data_survives_restarts() {
    data_survives_restarts(|dir| LibraryService::new(JsonStore::open(dir.path()).unwrap()));
}

#[test]
fn sqlite_data_survives_restarts() {
    data_survives_restarts(|dir| {
        LibraryService::new(SqliteStore::open(dir.path().join("libris.db")).unwrap())
    });
}

/// `open` starts the service on the data in `dir`, like starting the
/// program again.
fn data_survives_restarts<S: Store>(open: impl Fn(&TempDir) -> LibraryService<S>) {
    let dir = TempDir::new().unwrap();

    // First run: add a book and a member, lend the book.
    {
        let mut s = open(&dir);
        let book = Book::builder()
            .id(BookId(1))
            .title("Dune")
            .author("Frank Herbert")
            .year(1965)
            .pages(412)
            .build()
            .unwrap();
        s.add_book(&by(), book).unwrap();
        s.add_member(
            &by(),
            Member::new(MemberId(1), "Alice", "alice@example.com").unwrap(),
        )
        .unwrap();
        let id = s
            .lend_book(&by(), BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert_eq!(id, LoanId(1));
    }

    // Second run: everything is still there, and the book is still out.
    {
        let mut s = open(&dir);
        assert_eq!(s.list_books().unwrap().len(), 1);
        assert_eq!(s.list_members().unwrap().len(), 1);
        assert_eq!(s.loans().unwrap().len(), 1);
        assert!(!s.list_books().unwrap()[0].is_available());
        assert_eq!(
            s.lend_book(&by(), BookId(1), MemberId(1), date(2026, 1, 2)),
            Err(LibrisError::BookAlreadyBorrowed)
        );

        s.return_book(&by(), LoanId(1), date(2026, 1, 10)).unwrap();
    }

    // Third run: the return was saved, and loan IDs continue from the files.
    {
        let mut s = open(&dir);
        assert!(s.list_books().unwrap()[0].is_available());
        assert!(s.get_loan(LoanId(1)).unwrap().is_returned());
        let id = s
            .lend_book(&by(), BookId(1), MemberId(1), date(2026, 1, 11))
            .unwrap();
        assert_eq!(id, LoanId(2));
    }
}
