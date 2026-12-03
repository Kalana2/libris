mod domain;

use chrono::NaiveDate;
use domain::book::{Book, BookId};
use domain::loan::{Loan, LoanId};
use domain::member::{Member, MemberId};

fn main() {
    let mut book = Book::new(
        BookId(1),
        "The Rust Programming Language",
        "Steve Klabnik",
        2018,
        552,
    );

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
        // NEW
        Ok(m) => println!("{m} (limit {})", m.borrow_limit()),
        Err(e) => println!("invalid member: {e}"),
    }
    println!("{:?}", Member::new(MemberId(2), "", "bob@example.com")); // NEW
    println!("{:?}", Member::new(MemberId(3), "Bob", "bob")); // NEW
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
}
