use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::in_memory::{InMemoryBookRepository, InMemoryLoanRepository, InMemoryMemberRepository};
use super::{BookRepository, LoanRepository, MemberRepository};
use crate::domain::book::{Book, BookId, BookStatus};
use crate::domain::error::LibrisError;
use crate::domain::loan::{Loan, LoanId};
use crate::domain::member::{Member, MemberId};

// ---------------------------------------------------------------------------
// Records: how entities look in the JSON files. Private, so the domain never
// depends on the storage format.
// ---------------------------------------------------------------------------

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

/// The borrowing limit is not stored: it is a constant of `Member`, so
/// there is nothing in the file that could disagree with the code.
#[derive(Debug, Serialize, Deserialize)]
struct MemberRecord {
    id: u32,
    name: String,
    email: String,
}

impl From<&Member> for MemberRecord {
    fn from(member: &Member) -> Self {
        Self {
            id: member.id().0,
            name: member.name().to_string(),
            email: member.email().to_string(),
        }
    }
}

impl TryFrom<MemberRecord> for Member {
    type Error = LibrisError;

    /// Goes through `Member::new`, so the name and email rules apply.
    fn try_from(record: MemberRecord) -> Result<Self, LibrisError> {
        Member::new(MemberId(record.id), record.name, record.email)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct LoanRecord {
    id: u32,
    book_id: u32,
    member_id: u32,
    loan_date: NaiveDate,
    due_date: NaiveDate,
    return_date: Option<NaiveDate>,
}

impl From<&Loan> for LoanRecord {
    fn from(loan: &Loan) -> Self {
        Self {
            id: loan.id().0,
            book_id: loan.book_id().0,
            member_id: loan.member_id().0,
            loan_date: loan.loan_date(),
            due_date: loan.due_date(),
            return_date: loan.return_date(),
        }
    }
}

impl TryFrom<LoanRecord> for Loan {
    type Error = LibrisError;

    /// Goes through `Loan::new` and `mark_returned`, so the date rules apply.
    fn try_from(record: LoanRecord) -> Result<Self, LibrisError> {
        let mut loan = Loan::new(
            LoanId(record.id),
            BookId(record.book_id),
            MemberId(record.member_id),
            record.loan_date,
            record.due_date,
        )?;
        if let Some(returned) = record.return_date {
            loan.mark_returned(returned)?;
        }
        Ok(loan)
    }
}

// ---------------------------------------------------------------------------
// File helpers shared by every JSON repository.
// ---------------------------------------------------------------------------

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
/// so a crash never leaves a half-written file. Creates the parent
/// directory if needed.
fn write_atomically(path: &Path, text: &str) -> Result<(), LibrisError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(storage_error)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, text).map_err(storage_error)?;
    fs::rename(&tmp, path).map_err(storage_error)
}

/// Loads the records in a file. A missing file means no records yet.
fn load_records<R: DeserializeOwned>(path: &Path) -> Result<Vec<R>, LibrisError> {
    match read_file(path)? {
        Some(text) => serde_json::from_str(&text).map_err(storage_error),
        None => Ok(Vec::new()),
    }
}

fn save_records<R: Serialize>(path: &Path, records: &[R]) -> Result<(), LibrisError> {
    let json = serde_json::to_string_pretty(records).map_err(storage_error)?;
    write_atomically(path, &json)
}

// ---------------------------------------------------------------------------
// Repositories
// ---------------------------------------------------------------------------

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
        for record in load_records::<BookRecord>(&path)? {
            inner.add(Book::try_from(record)?)?;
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
        save_records(&self.path, &records)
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

/// Stores members in a JSON file, the same way as `JsonBookRepository`.
#[derive(Debug)]
pub struct JsonMemberRepository {
    path: PathBuf,
    inner: InMemoryMemberRepository,
}

impl JsonMemberRepository {
    /// Opens the repository, loading the file if it exists. Every stored
    /// member is validated again while loading.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, LibrisError> {
        let path = path.as_ref().to_path_buf();
        let mut inner = InMemoryMemberRepository::new();
        for record in load_records::<MemberRecord>(&path)? {
            inner.add(Member::try_from(record)?)?;
        }
        Ok(Self { path, inner })
    }

    fn save(&self) -> Result<(), LibrisError> {
        let records: Vec<MemberRecord> = self
            .inner
            .list()
            .into_iter()
            .map(MemberRecord::from)
            .collect();
        save_records(&self.path, &records)
    }
}

impl MemberRepository for JsonMemberRepository {
    fn add(&mut self, member: Member) -> Result<(), LibrisError> {
        self.inner.add(member)?;
        self.save()
    }

    fn get(&self, id: MemberId) -> Result<&Member, LibrisError> {
        self.inner.get(id)
    }

    fn update(&mut self, member: Member) -> Result<(), LibrisError> {
        self.inner.update(member)?;
        self.save()
    }

    fn remove(&mut self, id: MemberId) -> Result<Member, LibrisError> {
        let member = self.inner.remove(id)?;
        self.save()?;
        Ok(member)
    }

    fn list(&self) -> Vec<&Member> {
        self.inner.list()
    }
}

/// Stores loans in a JSON file, the same way as `JsonBookRepository`.
#[derive(Debug)]
pub struct JsonLoanRepository {
    path: PathBuf,
    inner: InMemoryLoanRepository,
}

impl JsonLoanRepository {
    /// Opens the repository, loading the file if it exists. Every stored
    /// loan is validated again while loading.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, LibrisError> {
        let path = path.as_ref().to_path_buf();
        let mut inner = InMemoryLoanRepository::new();
        for record in load_records::<LoanRecord>(&path)? {
            inner.add(Loan::try_from(record)?)?;
        }
        Ok(Self { path, inner })
    }

    fn save(&self) -> Result<(), LibrisError> {
        let records: Vec<LoanRecord> = self
            .inner
            .list()
            .into_iter()
            .map(LoanRecord::from)
            .collect();
        save_records(&self.path, &records)
    }
}

impl LoanRepository for JsonLoanRepository {
    fn add(&mut self, loan: Loan) -> Result<(), LibrisError> {
        self.inner.add(loan)?;
        self.save()
    }

    fn get(&self, id: LoanId) -> Result<&Loan, LibrisError> {
        self.inner.get(id)
    }

    fn update(&mut self, loan: Loan) -> Result<(), LibrisError> {
        self.inner.update(loan)?;
        self.save()
    }

    fn list(&self) -> Vec<&Loan> {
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

    fn member(id: u32) -> Member {
        Member::new(MemberId(id), "Alice", "alice@example.com").unwrap()
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn loan(id: u32) -> Loan {
        Loan::new(
            LoanId(id),
            BookId(1),
            MemberId(1),
            date(2026, 1, 1),
            date(2026, 1, 15),
        )
        .unwrap()
    }

    #[test]
    fn missing_directory_is_created_on_save() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("nested").join("data").join("books.json");
        let mut repo = JsonBookRepository::open(&path).unwrap();
        repo.add(book(1)).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn members_survive_reopening() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("members.json");
        let mut repo = JsonMemberRepository::open(&path).unwrap();
        repo.add(member(2)).unwrap();
        repo.add(member(1)).unwrap();
        drop(repo);

        let reopened = JsonMemberRepository::open(&path).unwrap();
        let ids: Vec<u32> = reopened.list().iter().map(|m| m.id().0).collect();
        assert_eq!(ids, vec![1, 2]);
        assert_eq!(reopened.get(MemberId(1)).unwrap(), &member(1));
    }

    #[test]
    fn member_update_and_remove_are_saved() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("members.json");
        let mut repo = JsonMemberRepository::open(&path).unwrap();
        repo.add(member(1)).unwrap();
        repo.add(member(2)).unwrap();
        let renamed = Member::new(MemberId(1), "Alicia", "alicia@example.com").unwrap();
        repo.update(renamed).unwrap();
        repo.remove(MemberId(2)).unwrap();
        drop(repo);

        let reopened = JsonMemberRepository::open(&path).unwrap();
        assert_eq!(reopened.list().len(), 1);
        assert_eq!(reopened.get(MemberId(1)).unwrap().name(), "Alicia");
    }

    #[test]
    fn invalid_member_record_is_rejected_on_load() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("members.json");
        fs::write(&path, r#"[{"id":1,"name":"  ","email":"a@b.c"}]"#).unwrap();
        assert!(matches!(
            JsonMemberRepository::open(&path),
            Err(LibrisError::EmptyName)
        ));
        fs::write(&path, r#"[{"id":1,"name":"Alice","email":"nope"}]"#).unwrap();
        assert!(matches!(
            JsonMemberRepository::open(&path),
            Err(LibrisError::InvalidEmail)
        ));
    }

    #[test]
    fn loans_survive_reopening_including_returns() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("loans.json");
        let mut repo = JsonLoanRepository::open(&path).unwrap();
        repo.add(loan(1)).unwrap();
        repo.add(loan(2)).unwrap();
        let mut returned = loan(2);
        returned.mark_returned(date(2026, 1, 5)).unwrap();
        repo.update(returned).unwrap();
        drop(repo);

        let reopened = JsonLoanRepository::open(&path).unwrap();
        assert_eq!(reopened.list().len(), 2);
        assert_eq!(reopened.get(LoanId(1)).unwrap(), &loan(1));
        assert_eq!(
            reopened.get(LoanId(2)).unwrap().return_date(),
            Some(date(2026, 1, 5))
        );
    }

    #[test]
    fn dates_are_stored_as_iso_strings() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("loans.json");
        let mut repo = JsonLoanRepository::open(&path).unwrap();
        repo.add(loan(1)).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"2026-01-01\""));
        assert!(text.contains("\"return_date\": null"));
    }

    #[test]
    fn invalid_loan_records_are_rejected_on_load() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("loans.json");

        let due_before_loan = r#"[{"id":1,"book_id":1,"member_id":1,
            "loan_date":"2026-01-10","due_date":"2026-01-01","return_date":null}]"#;
        fs::write(&path, due_before_loan).unwrap();
        assert!(matches!(
            JsonLoanRepository::open(&path),
            Err(LibrisError::DueBeforeLoan)
        ));

        let returned_early = r#"[{"id":1,"book_id":1,"member_id":1,
            "loan_date":"2026-01-10","due_date":"2026-01-20","return_date":"2026-01-01"}]"#;
        fs::write(&path, returned_early).unwrap();
        assert!(matches!(
            JsonLoanRepository::open(&path),
            Err(LibrisError::ReturnBeforeLoan)
        ));

        let bad_date = r#"[{"id":1,"book_id":1,"member_id":1,
            "loan_date":"tomorrow","due_date":"2026-01-20","return_date":null}]"#;
        fs::write(&path, bad_date).unwrap();
        assert!(matches!(
            JsonLoanRepository::open(&path),
            Err(LibrisError::Storage(_))
        ));
    }
}
