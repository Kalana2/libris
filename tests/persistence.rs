use chrono::NaiveDate;
use libris::LibrisError;
use libris::domain::book::{Book, BookId};
use libris::domain::loan::LoanId;
use libris::domain::member::{Member, MemberId};
use libris::repository::json::{JsonBookRepository, JsonLoanRepository, JsonMemberRepository};
use libris::service::library::LibraryService;
use tempfile::TempDir;

type Service = LibraryService<JsonBookRepository, JsonMemberRepository, JsonLoanRepository>;

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// Opens a service on the files in `dir`, like starting the program again.
fn open(dir: &TempDir) -> Service {
    LibraryService::new(
        JsonBookRepository::open(dir.path().join("books.json")).unwrap(),
        JsonMemberRepository::open(dir.path().join("members.json")).unwrap(),
        JsonLoanRepository::open(dir.path().join("loans.json")).unwrap(),
    )
}

#[test]
fn data_survives_restarts() {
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
        s.add_book(book).unwrap();
        s.add_member(Member::new(MemberId(1), "Alice", "alice@example.com").unwrap())
            .unwrap();
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        assert_eq!(id, LoanId(1));
    }

    // Second run: everything is still there, and the book is still out.
    {
        let mut s = open(&dir);
        assert_eq!(s.list_books().len(), 1);
        assert_eq!(s.list_members().len(), 1);
        assert_eq!(s.loans().len(), 1);
        assert!(!s.list_books()[0].is_available());
        assert_eq!(
            s.lend_book(BookId(1), MemberId(1), date(2026, 1, 2)),
            Err(LibrisError::BookAlreadyBorrowed)
        );

        s.return_book(LoanId(1), date(2026, 1, 10)).unwrap();
    }

    // Third run: the return was saved, and loan IDs continue from the files.
    {
        let mut s = open(&dir);
        assert!(s.list_books()[0].is_available());
        assert!(s.get_loan(LoanId(1)).unwrap().is_returned());
        let id = s
            .lend_book(BookId(1), MemberId(1), date(2026, 1, 11))
            .unwrap();
        assert_eq!(id, LoanId(2));
    }
}
