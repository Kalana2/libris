use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::BookRepository;
use super::in_memory::InMemoryBookRepository;
use crate::domain::book::{Book, BookId, BookStatus};
use crate::domain::error::LibrisError;

/// How a book looks in the JSON file. Private: the domain never sees it.
#[derive(Debug, Serialize, Deserialize)]
struct BookRecord {
    id: u32,
    title: String,
    author: String,
    year: u16,
    pages: u16,
    status: StatusRecord,
}

/// The on-disk names of the book states, independent of the domain enum.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum StatusRecord {
    Available,
    Borrowed,
    Lost,
    Damaged,
}

impl From<BookStatus> for StatusRecord {
    fn from(status: BookStatus) -> Self {
        match status {
            BookStatus::Available => StatusRecord::Available,
            BookStatus::Borrowed => StatusRecord::Borrowed,
            BookStatus::Lost => StatusRecord::Lost,
            BookStatus::Damaged => StatusRecord::Damaged,
        }
    }
}

impl From<&Book> for BookRecord {
    fn from(book: &Book) -> Self {
        Self {
            id: book.id().0,
            title: book.title().to_string(),
            author: book.author().to_string(),
            year: book.year(),
            pages: book.pages(),
            status: book.status().into(),
        }
    }
}

impl TryFrom<BookRecord> for Book {
    type Error = LibrisError;

    /// Rebuilds a book through the builder, so a bad record is rejected
    /// exactly like bad user input.
    fn try_from(record: BookRecord) -> Result<Self, LibrisError> {
        let mut book = Book::builder()
            .id(BookId(record.id))
            .title(record.title)
            .author(record.author)
            .year(record.year)
            .pages(record.pages)
            .build()?;
        match record.status {
            StatusRecord::Available => {}
            StatusRecord::Borrowed => book.lend()?,
            StatusRecord::Lost => book.mark_lost(),
            StatusRecord::Damaged => book.mark_damaged(),
        }
        Ok(book)
    }
}

fn storage_error(e: impl std::fmt::Display) -> LibrisError {
    LibrisError::Storage(e.to_string())
}

/// Reads a file, treating "does not exist yet" as `None`.
fn read_file(path: &Path) -> Result<Option<String>, LibrisError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(storage_error(e)),
    }
}

/// Writes to a temporary file first, then renames it over the target,
/// so a crash never leaves a half-written file.
fn write_atomically(path: &Path, text: &str) -> Result<(), LibrisError> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, text).map_err(storage_error)?;
    fs::rename(&tmp, path).map_err(storage_error)
}

/// Stores books in a JSON file. Loads the whole file when opened and
/// rewrites it after every change.
#[derive(Debug)]
pub struct JsonBookRepository {
    path: PathBuf,
    inner: InMemoryBookRepository,
}

impl JsonBookRepository {
    /// Opens the repository, loading the file if it exists. Every stored
    /// book is validated again while loading.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, LibrisError> {
        let path = path.as_ref().to_path_buf();
        let mut inner = InMemoryBookRepository::new();

        if let Some(text) = read_file(&path)? {
            let records: Vec<BookRecord> = serde_json::from_str(&text).map_err(storage_error)?;
            for record in records {
                inner.add(Book::try_from(record)?)?;
            }
        }
        Ok(Self { path, inner })
    }

    fn save(&self) -> Result<(), LibrisError> {
        let records: Vec<BookRecord> = self
            .inner
            .list()
            .into_iter()
            .map(BookRecord::from)
            .collect();
        let json = serde_json::to_string_pretty(&records).map_err(storage_error)?;
        write_atomically(&self.path, &json)
    }
}

impl BookRepository for JsonBookRepository {
    fn add(&mut self, book: Book) -> Result<(), LibrisError> {
        self.inner.add(book)?;
        self.save()
    }

    fn get(&self, id: BookId) -> Result<&Book, LibrisError> {
        self.inner.get(id)
    }

    fn update(&mut self, book: Book) -> Result<(), LibrisError> {
        self.inner.update(book)?;
        self.save()
    }

    fn remove(&mut self, id: BookId) -> Result<Book, LibrisError> {
        let book = self.inner.remove(id)?;
        self.save()?;
        Ok(book)
    }

    fn list(&self) -> Vec<&Book> {
        self.inner.list()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn book(id: u32) -> Book {
        Book::builder()
            .id(BookId(id))
            .title("Dune")
            .author("Frank Herbert")
            .year(1965)
            .pages(412)
            .build()
            .unwrap()
    }

    #[test]
    fn missing_file_means_empty_repository() {
        let dir = tempdir().unwrap();
        let repo = JsonBookRepository::open(dir.path().join("books.json")).unwrap();
        assert!(repo.list().is_empty());
    }

    #[test]
    fn added_books_survive_reopening() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let mut repo = JsonBookRepository::open(&path).unwrap();
        repo.add(book(2)).unwrap();
        repo.add(book(1)).unwrap();
        drop(repo);

        let reopened = JsonBookRepository::open(&path).unwrap();
        let ids: Vec<u32> = reopened.list().iter().map(|b| b.id().0).collect();
        assert_eq!(ids, vec![1, 2]);
        assert_eq!(reopened.get(BookId(1)).unwrap(), &book(1));
    }

    #[test]
    fn every_status_survives_reopening() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let mut repo = JsonBookRepository::open(&path).unwrap();
        for id in 1..=4 {
            repo.add(book(id)).unwrap();
        }
        let mut borrowed = book(2);
        borrowed.lend().unwrap();
        repo.update(borrowed).unwrap();
        let mut lost = book(3);
        lost.mark_lost();
        repo.update(lost).unwrap();
        let mut damaged = book(4);
        damaged.mark_damaged();
        repo.update(damaged).unwrap();
        drop(repo);

        let reopened = JsonBookRepository::open(&path).unwrap();
        let statuses: Vec<BookStatus> = reopened.list().iter().map(|b| b.status()).collect();
        assert_eq!(
            statuses,
            vec![
                BookStatus::Available,
                BookStatus::Borrowed,
                BookStatus::Lost,
                BookStatus::Damaged
            ]
        );
    }

    #[test]
    fn remove_is_saved() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let mut repo = JsonBookRepository::open(&path).unwrap();
        repo.add(book(1)).unwrap();
        repo.remove(BookId(1)).unwrap();
        drop(repo);

        assert!(JsonBookRepository::open(&path).unwrap().list().is_empty());
    }

    #[test]
    fn corrupt_json_is_a_storage_error() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        fs::write(&path, "this is not json").unwrap();
        let result = JsonBookRepository::open(&path);
        assert!(matches!(result, Err(LibrisError::Storage(_))));
    }

    #[test]
    fn unknown_status_is_a_storage_error() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let bad =
            r#"[{"id":1,"title":"Dune","author":"A","year":1965,"pages":1,"status":"eaten"}]"#;
        fs::write(&path, bad).unwrap();
        let result = JsonBookRepository::open(&path);
        assert!(matches!(result, Err(LibrisError::Storage(_))));
    }

    #[test]
    fn invalid_record_is_rejected_on_load() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let bad =
            r#"[{"id":1,"title":"Dune","author":"A","year":1965,"pages":0,"status":"available"}]"#;
        fs::write(&path, bad).unwrap();
        let result = JsonBookRepository::open(&path);
        assert!(matches!(result, Err(LibrisError::InvalidPages)));
    }

    #[test]
    fn duplicate_ids_in_file_are_rejected_on_load() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let record =
            r#"{"id":1,"title":"Dune","author":"A","year":1965,"pages":1,"status":"available"}"#;
        fs::write(&path, format!("[{record},{record}]")).unwrap();
        let result = JsonBookRepository::open(&path);
        assert!(matches!(result, Err(LibrisError::DuplicateBook(BookId(1)))));
    }

    #[test]
    fn no_temporary_file_is_left_behind() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let mut repo = JsonBookRepository::open(&path).unwrap();
        repo.add(book(1)).unwrap();
        assert!(path.exists());
        assert!(!dir.path().join("books.json.tmp").exists());
    }
}
