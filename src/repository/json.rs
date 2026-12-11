use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::in_memory::InMemoryStore;
use super::{BookRepository, LoanRepository, MemberRepository, Store};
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
// Store
// ---------------------------------------------------------------------------

/// Stores books, members and loans in `books.json`, `members.json` and
/// `loans.json` inside one directory. Loads every file when opened, keeps
/// the data in an `InMemoryStore`, and rewrites a file after each change.
///
/// Inside a transaction nothing is written: the files are saved once, when
/// the outermost transaction succeeds. A failed transaction restores the
/// data as it was, and the files were never touched.
///
/// The files are still written one after the other, so a crash in the
/// middle of that final save can leave them disagreeing. Closing that gap
/// needs a real database (see `SqliteStore`, next lesson).
#[derive(Debug)]
pub struct JsonStore {
    books_path: PathBuf,
    members_path: PathBuf,
    loans_path: PathBuf,
    inner: InMemoryStore,
    /// How many transactions are open. Writes are saved only at depth 0.
    depth: u32,
}

impl JsonStore {
    /// Opens the store in `dir`, loading the files that exist. Every stored
    /// record is validated again while loading.
    pub fn open(dir: impl AsRef<Path>) -> Result<Self, LibrisError> {
        let dir = dir.as_ref();
        let books_path = dir.join("books.json");
        let members_path = dir.join("members.json");
        let loans_path = dir.join("loans.json");

        let mut inner = InMemoryStore::new();
        for record in load_records::<BookRecord>(&books_path)? {
            inner.add_book(Book::try_from(record)?)?;
        }
        for record in load_records::<MemberRecord>(&members_path)? {
            inner.add_member(Member::try_from(record)?)?;
        }
        for record in load_records::<LoanRecord>(&loans_path)? {
            inner.add_loan(Loan::try_from(record)?)?;
        }

        Ok(Self {
            books_path,
            members_path,
            loans_path,
            inner,
            depth: 0,
        })
    }

    fn save_books(&self) -> Result<(), LibrisError> {
        let records: Vec<BookRecord> = self
            .inner
            .list_books()?
            .iter()
            .map(BookRecord::from)
            .collect();
        save_records(&self.books_path, &records)
    }

    fn save_members(&self) -> Result<(), LibrisError> {
        let records: Vec<MemberRecord> = self
            .inner
            .list_members()?
            .iter()
            .map(MemberRecord::from)
            .collect();
        save_records(&self.members_path, &records)
    }

    fn save_loans(&self) -> Result<(), LibrisError> {
        let records: Vec<LoanRecord> = self
            .inner
            .list_loans()?
            .iter()
            .map(LoanRecord::from)
            .collect();
        save_records(&self.loans_path, &records)
    }

    /// Runs `save` now, unless a transaction is open: then the save waits
    /// until the transaction ends.
    fn saved(&self, save: fn(&Self) -> Result<(), LibrisError>) -> Result<(), LibrisError> {
        if self.depth == 0 { save(self) } else { Ok(()) }
    }
}

impl BookRepository for JsonStore {
    fn add_book(&mut self, book: Book) -> Result<(), LibrisError> {
        self.inner.add_book(book)?;
        self.saved(Self::save_books)
    }

    fn get_book(&self, id: BookId) -> Result<Book, LibrisError> {
        self.inner.get_book(id)
    }

    fn update_book(&mut self, book: Book) -> Result<(), LibrisError> {
        self.inner.update_book(book)?;
        self.saved(Self::save_books)
    }

    fn remove_book(&mut self, id: BookId) -> Result<Book, LibrisError> {
        let book = self.inner.remove_book(id)?;
        self.saved(Self::save_books)?;
        Ok(book)
    }

    fn list_books(&self) -> Result<Vec<Book>, LibrisError> {
        self.inner.list_books()
    }
}

impl MemberRepository for JsonStore {
    fn add_member(&mut self, member: Member) -> Result<(), LibrisError> {
        self.inner.add_member(member)?;
        self.saved(Self::save_members)
    }

    fn get_member(&self, id: MemberId) -> Result<Member, LibrisError> {
        self.inner.get_member(id)
    }

    fn update_member(&mut self, member: Member) -> Result<(), LibrisError> {
        self.inner.update_member(member)?;
        self.saved(Self::save_members)
    }

    fn remove_member(&mut self, id: MemberId) -> Result<Member, LibrisError> {
        let member = self.inner.remove_member(id)?;
        self.saved(Self::save_members)?;
        Ok(member)
    }

    fn list_members(&self) -> Result<Vec<Member>, LibrisError> {
        self.inner.list_members()
    }
}

impl LoanRepository for JsonStore {
    fn add_loan(&mut self, loan: Loan) -> Result<(), LibrisError> {
        self.inner.add_loan(loan)?;
        self.saved(Self::save_loans)
    }

    fn get_loan(&self, id: LoanId) -> Result<Loan, LibrisError> {
        self.inner.get_loan(id)
    }

    fn update_loan(&mut self, loan: Loan) -> Result<(), LibrisError> {
        self.inner.update_loan(loan)?;
        self.saved(Self::save_loans)
    }

    fn list_loans(&self) -> Result<Vec<Loan>, LibrisError> {
        self.inner.list_loans()
    }
}

impl Store for JsonStore {
    /// Keeps a copy of the data, runs `work` with saving switched off, then
    /// either saves every file (success, outermost transaction) or puts the
    /// copy back (failure). If the final save fails, the copy is put back
    /// too, so memory never claims more than the files might hold.
    fn transaction<T>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T, LibrisError>,
    ) -> Result<T, LibrisError> {
        let snapshot = self.inner.clone();
        self.depth += 1;
        let result = work(self);
        self.depth -= 1;

        let outcome = match result {
            Ok(value) if self.depth > 0 => return Ok(value),
            Ok(value) => self
                .save_books()
                .and_then(|()| self.save_members())
                .and_then(|()| self.save_loans())
                .map(|()| value),
            Err(e) => Err(e),
        };
        if outcome.is_err() {
            self.inner = snapshot;
        }
        outcome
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
    fn missing_files_mean_an_empty_store() {
        let dir = tempdir().unwrap();
        let repo = JsonStore::open(dir.path()).unwrap();
        assert!(repo.list_books().unwrap().is_empty());
        assert!(repo.list_members().unwrap().is_empty());
        assert!(repo.list_loans().unwrap().is_empty());
    }

    #[test]
    fn added_books_survive_reopening() {
        let dir = tempdir().unwrap();
        let mut repo = JsonStore::open(dir.path()).unwrap();
        repo.add_book(book(2)).unwrap();
        repo.add_book(book(1)).unwrap();
        drop(repo);

        let reopened = JsonStore::open(dir.path()).unwrap();
        let ids: Vec<u32> = reopened
            .list_books()
            .unwrap()
            .iter()
            .map(|b| b.id().0)
            .collect();
        assert_eq!(ids, vec![1, 2]);
        assert_eq!(reopened.get_book(BookId(1)).unwrap(), book(1));
    }

    #[test]
    fn every_status_survives_reopening() {
        let dir = tempdir().unwrap();
        let mut repo = JsonStore::open(dir.path()).unwrap();
        for id in 1..=4 {
            repo.add_book(book(id)).unwrap();
        }
        let mut borrowed = book(2);
        borrowed.lend().unwrap();
        repo.update_book(borrowed).unwrap();
        let mut lost = book(3);
        lost.mark_lost();
        repo.update_book(lost).unwrap();
        let mut damaged = book(4);
        damaged.mark_damaged();
        repo.update_book(damaged).unwrap();
        drop(repo);

        let reopened = JsonStore::open(dir.path()).unwrap();
        let statuses: Vec<BookStatus> = reopened
            .list_books()
            .unwrap()
            .iter()
            .map(|b| b.status())
            .collect();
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
        let mut repo = JsonStore::open(dir.path()).unwrap();
        repo.add_book(book(1)).unwrap();
        repo.remove_book(BookId(1)).unwrap();
        drop(repo);

        assert!(
            JsonStore::open(dir.path())
                .unwrap()
                .list_books()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn corrupt_json_is_a_storage_error() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        fs::write(&path, "this is not json").unwrap();
        let result = JsonStore::open(dir.path());
        assert!(matches!(result, Err(LibrisError::Storage(_))));
    }

    #[test]
    fn unknown_status_is_a_storage_error() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let bad =
            r#"[{"id":1,"title":"Dune","author":"A","year":1965,"pages":1,"status":"eaten"}]"#;
        fs::write(&path, bad).unwrap();
        let result = JsonStore::open(dir.path());
        assert!(matches!(result, Err(LibrisError::Storage(_))));
    }

    #[test]
    fn invalid_record_is_rejected_on_load() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let bad =
            r#"[{"id":1,"title":"Dune","author":"A","year":1965,"pages":0,"status":"available"}]"#;
        fs::write(&path, bad).unwrap();
        let result = JsonStore::open(dir.path());
        assert!(matches!(result, Err(LibrisError::InvalidPages)));
    }

    #[test]
    fn duplicate_ids_in_file_are_rejected_on_load() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let record =
            r#"{"id":1,"title":"Dune","author":"A","year":1965,"pages":1,"status":"available"}"#;
        fs::write(&path, format!("[{record},{record}]")).unwrap();
        let result = JsonStore::open(dir.path());
        assert!(matches!(result, Err(LibrisError::DuplicateBook(BookId(1)))));
    }

    #[test]
    fn no_temporary_file_is_left_behind() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("books.json");
        let mut repo = JsonStore::open(dir.path()).unwrap();
        repo.add_book(book(1)).unwrap();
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
        let data = dir.path().join("nested").join("data");
        let mut repo = JsonStore::open(&data).unwrap();
        repo.add_book(book(1)).unwrap();
        assert!(data.join("books.json").exists());
    }

    #[test]
    fn members_survive_reopening() {
        let dir = tempdir().unwrap();
        let mut repo = JsonStore::open(dir.path()).unwrap();
        repo.add_member(member(2)).unwrap();
        repo.add_member(member(1)).unwrap();
        drop(repo);

        let reopened = JsonStore::open(dir.path()).unwrap();
        let ids: Vec<u32> = reopened
            .list_members()
            .unwrap()
            .iter()
            .map(|m| m.id().0)
            .collect();
        assert_eq!(ids, vec![1, 2]);
        assert_eq!(reopened.get_member(MemberId(1)).unwrap(), member(1));
    }

    #[test]
    fn member_update_and_remove_are_saved() {
        let dir = tempdir().unwrap();
        let mut repo = JsonStore::open(dir.path()).unwrap();
        repo.add_member(member(1)).unwrap();
        repo.add_member(member(2)).unwrap();
        let renamed = Member::new(MemberId(1), "Alicia", "alicia@example.com").unwrap();
        repo.update_member(renamed).unwrap();
        repo.remove_member(MemberId(2)).unwrap();
        drop(repo);

        let reopened = JsonStore::open(dir.path()).unwrap();
        assert_eq!(reopened.list_members().unwrap().len(), 1);
        assert_eq!(reopened.get_member(MemberId(1)).unwrap().name(), "Alicia");
    }

    #[test]
    fn invalid_member_record_is_rejected_on_load() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("members.json");
        fs::write(&path, r#"[{"id":1,"name":"  ","email":"a@b.c"}]"#).unwrap();
        assert!(matches!(
            JsonStore::open(dir.path()),
            Err(LibrisError::EmptyName)
        ));
        fs::write(&path, r#"[{"id":1,"name":"Alice","email":"nope"}]"#).unwrap();
        assert!(matches!(
            JsonStore::open(dir.path()),
            Err(LibrisError::InvalidEmail)
        ));
    }

    #[test]
    fn loans_survive_reopening_including_returns() {
        let dir = tempdir().unwrap();
        let mut repo = JsonStore::open(dir.path()).unwrap();
        repo.add_loan(loan(1)).unwrap();
        repo.add_loan(loan(2)).unwrap();
        let mut returned = loan(2);
        returned.mark_returned(date(2026, 1, 5)).unwrap();
        repo.update_loan(returned).unwrap();
        drop(repo);

        let reopened = JsonStore::open(dir.path()).unwrap();
        assert_eq!(reopened.list_loans().unwrap().len(), 2);
        assert_eq!(reopened.get_loan(LoanId(1)).unwrap(), loan(1));
        assert_eq!(
            reopened.get_loan(LoanId(2)).unwrap().return_date(),
            Some(date(2026, 1, 5))
        );
    }

    #[test]
    fn dates_are_stored_as_iso_strings() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("loans.json");
        let mut repo = JsonStore::open(dir.path()).unwrap();
        repo.add_loan(loan(1)).unwrap();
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
            JsonStore::open(dir.path()),
            Err(LibrisError::DueBeforeLoan)
        ));

        let returned_early = r#"[{"id":1,"book_id":1,"member_id":1,
            "loan_date":"2026-01-10","due_date":"2026-01-20","return_date":"2026-01-01"}]"#;
        fs::write(&path, returned_early).unwrap();
        assert!(matches!(
            JsonStore::open(dir.path()),
            Err(LibrisError::ReturnBeforeLoan)
        ));

        let bad_date = r#"[{"id":1,"book_id":1,"member_id":1,
            "loan_date":"tomorrow","due_date":"2026-01-20","return_date":null}]"#;
        fs::write(&path, bad_date).unwrap();
        assert!(matches!(
            JsonStore::open(dir.path()),
            Err(LibrisError::Storage(_))
        ));
    }

    #[test]
    fn nothing_is_written_until_the_transaction_ends() {
        let dir = tempdir().unwrap();
        let books = dir.path().join("books.json");
        let mut store = JsonStore::open(dir.path()).unwrap();
        store
            .transaction(|s| {
                s.add_book(book(1))?;
                s.add_member(member(1))?;
                assert!(!books.exists());
                Ok(())
            })
            .unwrap();
        assert!(books.exists());

        let reopened = JsonStore::open(dir.path()).unwrap();
        assert_eq!(reopened.list_books().unwrap().len(), 1);
        assert_eq!(reopened.list_members().unwrap().len(), 1);
    }

    #[test]
    fn failed_transaction_writes_nothing_and_restores_memory() {
        let dir = tempdir().unwrap();
        let mut store = JsonStore::open(dir.path()).unwrap();
        store.add_book(book(1)).unwrap();

        let result: Result<(), LibrisError> = store.transaction(|s| {
            let mut lent = s.get_book(BookId(1))?;
            lent.lend()?;
            s.update_book(lent)?;
            s.add_loan(loan(1))?;
            Err(LibrisError::BookLost)
        });

        assert_eq!(result, Err(LibrisError::BookLost));
        assert!(store.get_book(BookId(1)).unwrap().is_available());
        assert!(store.list_loans().unwrap().is_empty());
        assert!(!dir.path().join("loans.json").exists());
        let reopened = JsonStore::open(dir.path()).unwrap();
        assert!(reopened.get_book(BookId(1)).unwrap().is_available());
    }
}
