use chrono::NaiveDate;
use libris::LibrisError;
use libris::domain::book::{Book, BookId};
use libris::domain::event::{Actor, Origin};
use libris::domain::loan::LoanId;
use libris::domain::member::{Member, MemberId};
use libris::repository::in_memory::InMemoryStore;
use libris::service::library::LibraryService;

type Service = LibraryService<InMemoryStore>;

/// Who makes the changes in these tests.
fn by() -> Origin {
    Origin::new(Actor::CommandLine, 1_800_000_000)
}

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// A service with book 1 ("Dune") and member 1 ("Alice") already added.
fn library() -> Service {
    let mut s = LibraryService::new(InMemoryStore::new());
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
    s
}

#[test]
fn lend_return_and_lend_again() {
    let mut s = library();

    let loan_id = s
        .lend_book(&by(), BookId(1), MemberId(1), date(2026, 1, 1))
        .unwrap();
    assert_eq!(loan_id, LoanId(1));
    assert_eq!(s.loans().unwrap()[0].due_date(), date(2026, 1, 15));

    // A second lend of the same book fails while it is out.
    assert_eq!(
        s.lend_book(&by(), BookId(1), MemberId(1), date(2026, 1, 2)),
        Err(LibrisError::BookAlreadyBorrowed)
    );

    s.return_book(&by(), loan_id, date(2026, 1, 10)).unwrap();
    assert!(s.loans().unwrap()[0].is_returned());

    // Available again.
    assert!(
        s.lend_book(&by(), BookId(1), MemberId(1), date(2026, 1, 11))
            .is_ok()
    );
}

#[test]
fn overdue_loan_is_reported_until_returned() {
    let mut s = library();
    let loan_id = s
        .lend_book(&by(), BookId(1), MemberId(1), date(2026, 1, 1))
        .unwrap();

    let late = date(2026, 2, 1);
    assert!(s.loans().unwrap()[0].is_overdue(late));
    assert_eq!(s.loans().unwrap()[0].days_overdue(late), Some(17));

    s.return_book(&by(), loan_id, late).unwrap();
    assert!(!s.loans().unwrap()[0].is_overdue(late));
}

#[test]
fn unknown_ids_are_reported() {
    let mut s = library();
    let today = date(2026, 1, 1);
    assert_eq!(
        s.lend_book(&by(), BookId(9), MemberId(1), today),
        Err(LibrisError::BookNotFound(BookId(9)))
    );
    assert_eq!(
        s.lend_book(&by(), BookId(1), MemberId(9), today),
        Err(LibrisError::MemberNotFound(MemberId(9)))
    );
    assert_eq!(
        s.return_book(&by(), LoanId(9), today),
        Err(LibrisError::LoanNotFound(LoanId(9)))
    );
}
