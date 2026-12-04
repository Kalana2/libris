use chrono::NaiveDate;
use libris::LibrisError;
use libris::domain::book::{Book, BookId};
use libris::domain::member::{Member, MemberId};
use libris::repository::in_memory::{InMemoryBookRepository, InMemoryMemberRepository};
use libris::service::library::LibraryService;

fn run() -> Result<(), LibrisError> {
    let mut service = LibraryService::new(
        InMemoryBookRepository::new(),
        InMemoryMemberRepository::new(),
    );

    let book = Book::builder()
        .id(BookId(1))
        .title("Dune")
        .author("Frank Herbert")
        .year(1965)
        .pages(412)
        .build()?;
    service.add_book(book)?;
    service.add_member(Member::new(MemberId(1), "Alice", "alice@example.com")?)?;

    let today = NaiveDate::from_ymd_opt(2026, 1, 1).ok_or(LibrisError::DateOutOfRange)?;
    let loan_id = service.lend_book(BookId(1), MemberId(1), today)?;
    println!("lent: loan {loan_id}");
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
