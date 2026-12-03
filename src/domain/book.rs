use std::fmt;

/// A unique ID for a book. Wrapping u32 means a BookId
/// can never be mixed up with a MemberId later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BookId(pub u32);

#[derive(Debug, Clone, PartialEq)]
pub struct Book {
    id: BookId,
    title: String,
    author: String,
    year: u16,
    pages: u16,
}

impl Book {
    pub fn new(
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
