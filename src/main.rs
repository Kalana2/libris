mod domain;
mod repository;
mod service;

use chrono::NaiveDate;
use domain::book::{Book, BookId};
use domain::error::LibrisError;
use domain::loan::{Loan, LoanId};
use domain::member::{Member, MemberId};
use repository::in_memory::{InMemoryBookRepository, InMemoryMemberRepository};
use repository::{BookRepository, MemberRepository};
use service::library::LibraryService;

fn new_book(
    id: u32,
    title: &str,
    author: &str,
    year: u16,
    pages: u16,
) -> Result<Book, LibrisError> {
    Book::builder()
        .id(BookId(id))
        .title(title)
        .author(author)
        .year(year)
        .pages(pages)
        .build()
}

fn main() {
    let Ok(mut book) = new_book(
        1,
        "The Rust Programming Language",
        "Steve Klabnik",
        2018,
        552,
    ) else {
        println!("invalid book");
        return;
    };

    println!("{book}");
    println!(
        "id={} title={} author={} year={} pages={}",
        book.id().0,
        book.title(),
        book.author(),
        book.year(),
        book.pages()
    );

    println!("status: {}", book.status());
    println!("available? {}", book.is_available());
    println!("lend: {:?}", book.lend());
    println!("lend again: {:?}", book.lend());
    println!("return: {:?}", book.return_book());
    book.mark_lost();
    println!("lend lost: {:?}", book.lend());
    println!("status: {}", book.status());
    book.mark_damaged();
    println!("lend damaged: {:?}", book.lend());
    println!("repair: {:?}", book.repair());
    println!("status: {}", book.status());

    match Member::new(MemberId(1), "Alice", "alice@example.com") {
        Ok(m) => println!("{m} (limit {})", m.borrow_limit()),
        Err(e) => println!("invalid member: {e}"),
    }
    println!("{:?}", Member::new(MemberId(2), "", "bob@example.com"));
    println!("{:?}", Member::new(MemberId(3), "Bob", "bob"));
    println!("{:?}", Member::new(MemberId(5), "x".repeat(101), "x@y.z"));

    // getters still unused in main, so use them too:
    if let Ok(m) = Member::new(MemberId(4), "Carol", "carol@example.com") {
        println!("{} {} {}", m.id().0, m.name(), m.email());
    }

    let (Some(start), Some(due), Some(today)) = (
        NaiveDate::from_ymd_opt(2026, 1, 1),
        NaiveDate::from_ymd_opt(2026, 1, 15),
        NaiveDate::from_ymd_opt(2026, 2, 1),
    ) else {
        println!("invalid date");
        return;
    };

    match Loan::new(LoanId(1), BookId(1), MemberId(1), start, due) {
        Ok(mut loan) => {
            println!(
                "loan {} book {} member {}: {} -> {}",
                loan.id().0,
                loan.book_id().0,
                loan.member_id().0,
                loan.loan_date(),
                loan.due_date()
            );
            println!("overdue on {today}? {}", loan.is_overdue(today));
            println!("days overdue: {:?}", loan.days_overdue(today));
            println!("return: {:?}", loan.mark_returned(today));
            println!(
                "returned {:?}, overdue? {}",
                loan.return_date(),
                loan.is_overdue(today)
            );
        }
        Err(e) => println!("invalid loan: {e}"),
    }
    println!(
        "{:?}",
        Loan::new(LoanId(2), BookId(1), MemberId(1), due, start)
    );

    let mut repo = InMemoryBookRepository::new();
    for (id, title, author, year, pages) in [
        (2, "Dune", "Frank Herbert", 1965, 412),
        (1, "Emma", "Jane Austen", 1815, 474),
    ] {
        if let Ok(b) = new_book(id, title, author, year, pages) {
            let _ = repo.add(b);
        }
    }
    if let Ok(b) = new_book(1, "Dup", "X", 2000, 1) {
        println!("{:?}", repo.add(b));
    }
    println!("{:?}", new_book(3, "Empty", "X", 2000, 0));
    for b in repo.list() {
        println!("{b}");
    }
    if let Ok(b) = repo.get_mut(BookId(1)) {
        println!("lend: {:?}", b.lend());
    }
    println!("{:?}", repo.get(BookId(9)).map(|b| b.id()));
    println!(
        "{:?}",
        repo.remove(BookId(2)).map(|b| b.title().to_string())
    );

    let mut members = InMemoryMemberRepository::new();
    for (id, name, email) in [
        (2, "Bob", "bob@example.com"),
        (1, "Alice", "alice@example.com"),
    ] {
        match Member::new(MemberId(id), name, email) {
            Ok(m) => println!("add: {:?}", members.add(m)),
            Err(e) => println!("invalid member: {e}"),
        }
    }
    if let Ok(m) = Member::new(MemberId(1), "Dup", "dup@example.com") {
        println!("{:?}", members.add(m));
    }
    for m in members.list() {
        println!("{m}");
    }
    if let Ok(m) = members.get_mut(MemberId(1)) {
        println!("got {} for update", m.name());
    }
    println!("{:?}", members.get(MemberId(9)).map(|m| m.id()));
    println!(
        "{:?}",
        members.remove(MemberId(2)).map(|m| m.name().to_string())
    );

    let mut service = LibraryService::new(
        InMemoryBookRepository::new(),
        InMemoryMemberRepository::new(),
    );
    if let Ok(b) = new_book(1, "Dune", "Frank Herbert", 1965, 412) {
        let _ = service.add_book(b);
    }
    if let Ok(m) = Member::new(MemberId(1), "Alice", "alice@example.com") {
        let _ = service.add_member(m);
    }
    let lent = service.lend_book(BookId(1), MemberId(1), today);
    println!("{lent:?}");
    println!("{:?}", service.lend_book(BookId(1), MemberId(1), today));
    println!("{:?}", service.lend_book(BookId(9), MemberId(1), today));
    for loan in service.loans() {
        println!("loan {} due {}", loan.id(), loan.due_date());
    }
    if let Ok(id) = lent {
        println!("return: {:?}", service.return_book(id, today));
        println!("return again: {:?}", service.return_book(id, today));
    }
    println!("{:?}", service.return_book(LoanId(99), today));

    let built = Book::builder()
        .id(BookId(10))
        .title("Emma")
        .author("Jane Austen")
        .year(1815)
        .pages(474)
        .build();
    match built {
        Ok(b) => println!("built: {b}"),
        Err(e) => println!("build failed: {e}"),
    }
    println!(
        "{:?}",
        Book::builder().id(BookId(11)).title("No author").build()
    );
}
