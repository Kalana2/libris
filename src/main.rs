mod domain;

use domain::book::{Book, BookId};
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
        // NEW
        println!("{} {} {}", m.id().0, m.name(), m.email()); // NEW
    }
}
