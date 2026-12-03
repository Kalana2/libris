mod domain;

use domain::book::{Book, BookId};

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
}
