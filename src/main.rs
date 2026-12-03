mod domain;

use domain::book::{Book, BookId};

fn main() {
    let book = Book::new(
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
}
