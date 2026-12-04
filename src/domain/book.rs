use std::fmt;

use super::error::LibrisError;

/// A unique ID for a book. Wrapping u32 means a BookId
/// can never be mixed up with a MemberId later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BookId(pub u32);

/// Where a book is in its lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookStatus {
    Available,
    Borrowed,
    Lost,
    Damaged,
}

impl fmt::Display for BookStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            BookStatus::Available => "Available",
            BookStatus::Borrowed => "Borrowed",
            BookStatus::Lost => "Lost",
            BookStatus::Damaged => "Damaged",
        };
        write!(f, "{name}")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Book {
    id: BookId,
    title: String,
    author: String,
    year: u16,
    pages: u16,
    status: BookStatus,
}

impl Book {
    /// Private on purpose: `BookBuilder::build()` checks the rules first,
    /// so every `Book` outside this module went through them.
    fn new(
        id: BookId,
        title: impl Into<String>,
        author: impl Into<String>,
        year: u16,
        pages: u16,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            author: author.into(),
            year,
            pages,
            status: BookStatus::Available,
        }
    }

    pub fn id(&self) -> BookId {
        self.id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn author(&self) -> &str {
        &self.author
    }

    pub fn year(&self) -> u16 {
        self.year
    }

    pub fn pages(&self) -> u16 {
        self.pages
    }

    pub fn status(&self) -> BookStatus {
        self.status
    }

    pub fn is_available(&self) -> bool {
        self.status == BookStatus::Available
    }

    /// Available -> Borrowed.
    pub fn lend(&mut self) -> Result<(), LibrisError> {
        match self.status {
            BookStatus::Available => {
                self.status = BookStatus::Borrowed;
                Ok(())
            }
            BookStatus::Borrowed => Err(LibrisError::BookAlreadyBorrowed),
            BookStatus::Lost => Err(LibrisError::BookLost),
            BookStatus::Damaged => Err(LibrisError::BookDamaged),
        }
    }

    /// Borrowed -> Available.
    pub fn return_book(&mut self) -> Result<(), LibrisError> {
        match self.status {
            BookStatus::Borrowed => {
                self.status = BookStatus::Available;
                Ok(())
            }
            BookStatus::Available => Err(LibrisError::BookNotBorrowed),
            BookStatus::Lost => Err(LibrisError::BookLost),
            BookStatus::Damaged => Err(LibrisError::BookDamaged),
        }
    }

    /// Any -> Lost.
    pub fn mark_lost(&mut self) {
        self.status = BookStatus::Lost;
    }

    /// Any -> Damaged.
    pub fn mark_damaged(&mut self) {
        self.status = BookStatus::Damaged;
    }

    /// Damaged -> Available.
    pub fn repair(&mut self) -> Result<(), LibrisError> {
        match self.status {
            BookStatus::Damaged => {
                self.status = BookStatus::Available;
                Ok(())
            }
            BookStatus::Available => Err(LibrisError::BookNotDamaged),
            BookStatus::Borrowed => Err(LibrisError::BookNotDamaged),
            BookStatus::Lost => Err(LibrisError::BookNotDamaged),
        }
    }

    /// Starts building a book. See `BookBuilder`.
    pub fn builder() -> BookBuilder {
        BookBuilder::default()
    }
}

impl fmt::Display for Book {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} by {} ({}, {} pages)",
            self.id.0, self.title, self.author, self.year, self.pages
        )
    }
}

impl fmt::Display for BookId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Collects the parts of a `Book` one at a time, then checks them in `build()`.
#[derive(Debug, Default, Clone)]
pub struct BookBuilder {
    id: Option<BookId>,
    title: Option<String>,
    author: Option<String>,
    year: Option<u16>,
    pages: Option<u16>,
}

impl BookBuilder {
    pub fn id(mut self, id: BookId) -> Self {
        self.id = Some(id);
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn author(mut self, author: impl Into<String>) -> Self {
        self.author = Some(author.into());
        self
    }

    pub fn year(mut self, year: u16) -> Self {
        self.year = Some(year);
        self
    }

    pub fn pages(mut self, pages: u16) -> Self {
        self.pages = Some(pages);
        self
    }

    /// Checks that every field is set and valid, then returns the `Book`.
    pub fn build(self) -> Result<Book, LibrisError> {
        let id = self.id.ok_or(LibrisError::MissingField("id"))?;
        let title = self
            .title
            .filter(|t| !t.trim().is_empty())
            .ok_or(LibrisError::MissingField("title"))?;
        let author = self
            .author
            .filter(|a| !a.trim().is_empty())
            .ok_or(LibrisError::MissingField("author"))?;
        let year = self.year.ok_or(LibrisError::MissingField("year"))?;
        let pages = self.pages.ok_or(LibrisError::MissingField("pages"))?;
        if pages == 0 {
            return Err(LibrisError::InvalidPages);
        }

        Ok(Book::new(id, title, author, year, pages))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dune() -> Book {
        Book::new(BookId(1), "Dune", "Frank Herbert", 1965, 412)
    }

    #[test]
    fn new_book_is_available() {
        assert_eq!(dune().status(), BookStatus::Available);
        assert!(dune().is_available());
    }

    #[test]
    fn lend_then_return() {
        let mut b = dune();
        assert_eq!(b.lend(), Ok(()));
        assert_eq!(b.status(), BookStatus::Borrowed);
        assert_eq!(b.return_book(), Ok(()));
        assert_eq!(b.status(), BookStatus::Available);
    }

    #[test]
    fn cannot_lend_twice() {
        let mut b = dune();
        b.lend().unwrap();
        assert_eq!(b.lend(), Err(LibrisError::BookAlreadyBorrowed));
    }

    #[test]
    fn cannot_return_available_book() {
        assert_eq!(dune().return_book(), Err(LibrisError::BookNotBorrowed));
    }

    #[test]
    fn lost_book_cannot_move() {
        let mut b = dune();
        b.mark_lost();
        assert_eq!(b.lend(), Err(LibrisError::BookLost));
        assert_eq!(b.return_book(), Err(LibrisError::BookLost));
    }

    #[test]
    fn new_book_stores_fields() {
        let book = Book::new(BookId(1), "Dune", "Frank Herbert", 1965, 412);
        assert_eq!(book.id(), BookId(1));
        assert_eq!(book.title(), "Dune");
        assert_eq!(book.author(), "Frank Herbert");
        assert_eq!(book.year(), 1965);
        assert_eq!(book.pages(), 412);
    }

    #[test]
    fn display_format() {
        let book = Book::new(BookId(7), "Dune", "Frank Herbert", 1965, 412);
        assert_eq!(
            book.to_string(),
            "[7] Dune by Frank Herbert (1965, 412 pages)"
        );
    }

    #[test]
    fn damaged_book_cannot_move() {
        let mut b = dune();
        b.mark_damaged();
        assert_eq!(b.status(), BookStatus::Damaged);
        assert_eq!(b.lend(), Err(LibrisError::BookDamaged));
        assert_eq!(b.return_book(), Err(LibrisError::BookDamaged));
    }

    #[test]
    fn repair_damaged_book() {
        let mut b = dune();
        b.mark_damaged();
        assert_eq!(b.repair(), Ok(()));
        assert_eq!(b.status(), BookStatus::Available);
    }

    #[test]
    fn cannot_repair_healthy_book() {
        let mut b = dune();
        assert_eq!(b.repair(), Err(LibrisError::BookNotDamaged));
        b.lend().unwrap();
        assert_eq!(b.repair(), Err(LibrisError::BookNotDamaged));
        b.mark_lost();
        assert_eq!(b.repair(), Err(LibrisError::BookNotDamaged));
    }

    fn full_builder() -> BookBuilder {
        Book::builder()
            .id(BookId(1))
            .title("Dune")
            .author("Frank Herbert")
            .year(1965)
            .pages(412)
    }

    #[test]
    fn builder_matches_new() {
        let built = full_builder().build().unwrap();
        assert_eq!(built, dune());
    }

    #[test]
    fn builder_order_does_not_matter() {
        let built = Book::builder()
            .pages(412)
            .year(1965)
            .author("Frank Herbert")
            .title("Dune")
            .id(BookId(1))
            .build()
            .unwrap();
        assert_eq!(built, dune());
    }

    #[test]
    fn builder_requires_every_field() {
        let cases = [
            (
                "id",
                Book::builder().title("T").author("A").year(1).pages(1),
            ),
            (
                "title",
                Book::builder().id(BookId(1)).author("A").year(1).pages(1),
            ),
            (
                "author",
                Book::builder().id(BookId(1)).title("T").year(1).pages(1),
            ),
            (
                "year",
                Book::builder()
                    .id(BookId(1))
                    .title("T")
                    .author("A")
                    .pages(1),
            ),
            (
                "pages",
                Book::builder().id(BookId(1)).title("T").author("A").year(1),
            ),
        ];
        for (field, builder) in cases {
            assert_eq!(builder.build(), Err(LibrisError::MissingField(field)));
        }
    }

    #[test]
    fn builder_rejects_zero_pages() {
        assert_eq!(
            full_builder().pages(0).build(),
            Err(LibrisError::InvalidPages)
        );
        assert!(full_builder().pages(1).build().is_ok());
    }

    #[test]
    fn builder_rejects_blank_title_and_author() {
        assert_eq!(
            full_builder().title("   ").build(),
            Err(LibrisError::MissingField("title"))
        );
        assert_eq!(
            full_builder().author("").build(),
            Err(LibrisError::MissingField("author"))
        );
    }
}
