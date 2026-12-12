//! A `Store` in one SQLite database file.
//!
//! Unlike the JSON files, a database commits a transaction atomically: after
//! a crash, either every write of the transaction is on disk or none is.

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, OptionalExtension, Row, ToSql, TransactionBehavior, ffi, params};

use super::records::{BookRecord, EventRecord, LoanRecord, MemberRecord, StatusRecord};
use super::{
    BookRepository, EventRepository, LoanRepository, MemberRepository, SessionRepository, Store,
    TokenRepository, UserRepository,
};
use crate::domain::book::{Book, BookId};
use crate::domain::error::LibrisError;
use crate::domain::event::Event;
use crate::domain::loan::{Loan, LoanId};
use crate::domain::member::{Member, MemberId};
use crate::domain::session::Session;
use crate::domain::token::ApiToken;
use crate::domain::user::{User, Username};

/// The schema, one step per entry. Entry `n` moves the database from
/// version `n` to `n + 1`; the version is kept in `PRAGMA user_version`.
///
/// Never edit a step once it is released: databases out there already ran
/// it. Change the schema by adding a new step at the end.
const MIGRATIONS: &[&str] = &[
    // 1: books, members and loans.
    //
    // There is no FOREIGN KEY from loans to books or members, on purpose:
    // loans are history, and a book whose loans are all returned may be
    // removed while its loans stay. Every other store allows that, so this
    // one must too (the contract tests check it).
    "CREATE TABLE books (
        id     INTEGER PRIMARY KEY,
        title  TEXT    NOT NULL,
        author TEXT    NOT NULL,
        year   INTEGER NOT NULL,
        pages  INTEGER NOT NULL CHECK (pages >= 1),
        status TEXT    NOT NULL
               CHECK (status IN ('available', 'borrowed', 'lost', 'damaged'))
    ) STRICT;

    CREATE TABLE members (
        id    INTEGER PRIMARY KEY,
        name  TEXT    NOT NULL,
        email TEXT    NOT NULL
    ) STRICT;

    CREATE TABLE loans (
        id          INTEGER PRIMARY KEY,
        book_id     INTEGER NOT NULL,
        member_id   INTEGER NOT NULL,
        loan_date   TEXT    NOT NULL,
        due_date    TEXT    NOT NULL CHECK (due_date >= loan_date),
        return_date TEXT             CHECK (return_date >= loan_date)
    ) STRICT;",
    // 2: librarian accounts. Only a hash of each password is stored, never
    // the password; the check keeps a plain password from slipping in.
    "CREATE TABLE users (
        name          TEXT NOT NULL PRIMARY KEY,
        password_hash TEXT NOT NULL CHECK (password_hash LIKE '$argon2%')
    ) STRICT;",
    // 3: sign-in sessions. The token itself lives only in the browser's
    // cookie; this table keeps its SHA-256 hash (64 hex characters).
    "CREATE TABLE sessions (
        token_hash TEXT    NOT NULL PRIMARY KEY CHECK (length(token_hash) = 64),
        user_name  TEXT    NOT NULL,
        expires_at INTEGER NOT NULL
    ) STRICT;

    CREATE INDEX sessions_by_user ON sessions (user_name);",
    // 4: API tokens. As with sessions, only the SHA-256 hash is kept. A
    // user's token names are unique, so a token can be revoked by name.
    "CREATE TABLE api_tokens (
        token_hash TEXT    NOT NULL PRIMARY KEY CHECK (length(token_hash) = 64),
        user_name  TEXT    NOT NULL,
        name       TEXT    NOT NULL,
        read_only  INTEGER NOT NULL CHECK (read_only IN (0, 1)),
        created_at INTEGER NOT NULL,
        UNIQUE (user_name, name)
    ) STRICT;",
    // 5: the audit log. AUTOINCREMENT never reuses an id, so ids always
    // grow in the order events happened, even after rows are deleted.
    "CREATE TABLE events (
        id      INTEGER PRIMARY KEY AUTOINCREMENT,
        at      INTEGER NOT NULL,
        actor   TEXT    NOT NULL,
        action  TEXT    NOT NULL,
        subject TEXT    NOT NULL
    ) STRICT;",
];

/// How long to wait for another process's write to finish. Libris writes
/// take milliseconds, so reaching this means something is stuck.
const LOCK_WAIT: Duration = Duration::from_secs(5);

/// Stores books, members and loans in an SQLite database.
#[derive(Debug)]
pub struct SqliteStore {
    conn: Connection,
    /// How many transactions are open: the outermost is a real transaction,
    /// the ones inside it are savepoints.
    depth: u32,
}

impl SqliteStore {
    /// Opens the database file, creating it (and its directory) if needed,
    /// and brings its schema up to date.
    ///
    /// Several processes may open the same file at once (the CLI while
    /// `serve` runs, say). Write-ahead logging (WAL) lets them read while
    /// another one writes, and only one writes at a time.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, LibrisError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| LibrisError::Storage(e.to_string()))?;
        }
        let conn = Connection::open(path).map_err(storage)?;
        Self::wait_for_locks(&conn)?;
        use_write_ahead_log(&conn, path)?;
        Self::start(conn)
    }

    /// A database that lives only in memory, for tests.
    pub fn open_in_memory() -> Result<Self, LibrisError> {
        Self::start(Connection::open_in_memory().map_err(storage)?)
    }

    /// When another process holds the write lock, wait for it (up to
    /// `LOCK_WAIT`) instead of failing at once with "database is locked".
    fn wait_for_locks(conn: &Connection) -> Result<(), LibrisError> {
        conn.busy_timeout(LOCK_WAIT).map_err(storage)
    }

    fn start(mut conn: Connection) -> Result<Self, LibrisError> {
        migrate(&mut conn)?;
        Ok(Self { conn, depth: 0 })
    }
}

/// Switches the file to write-ahead logging. The setting is stored in the
/// file, so this only does something the first time.
///
/// SQLite does not wait (`busy_timeout`) for a journal mode change: when
/// several processes open a new file at the same moment, all but one get
/// "database is locked" at once. So this retries for up to `LOCK_WAIT`.
fn use_write_ahead_log(conn: &Connection, path: &Path) -> Result<(), LibrisError> {
    let started = Instant::now();
    loop {
        let mode = conn
            .pragma_query_value(None, "journal_mode", |row| row.get::<_, String>(0))
            .and_then(|mode| {
                if mode.eq_ignore_ascii_case("wal") {
                    return Ok(mode);
                }
                conn.pragma_update_and_check(None, "journal_mode", "wal", |row| row.get(0))
            });
        match mode {
            Ok(mode) if mode.eq_ignore_ascii_case("wal") => return Ok(()),
            Ok(mode) => {
                return Err(LibrisError::Storage(format!(
                    "could not switch {} to WAL mode (got {mode})",
                    path.display()
                )));
            }
            Err(e) if is_busy(&e) && started.elapsed() < LOCK_WAIT => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(storage(e)),
        }
    }
}

fn is_busy(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseBusy)
    )
}

/// The schema version after every migration step has run.
fn latest_version() -> u32 {
    // A handful of steps: the count always fits.
    MIGRATIONS.len() as u32
}

/// Runs the migration steps this database has not run yet, all in one
/// transaction, so a failed upgrade leaves the old schema untouched.
fn migrate(conn: &mut Connection) -> Result<(), LibrisError> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage)?;
    let current: u32 = tx
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(storage)?;
    if current > latest_version() {
        return Err(LibrisError::Storage(format!(
            "the database has schema version {current}, newer than this Libris knows ({}); \
             upgrade Libris",
            latest_version()
        )));
    }
    // Version n is reached by running step n (counting from 1).
    for (version, sql) in (1u32..).zip(MIGRATIONS).skip_while(|(v, _)| *v <= current) {
        tx.execute_batch(sql).map_err(storage)?;
        tx.pragma_update(None, "user_version", version)
            .map_err(storage)?;
    }
    tx.commit().map_err(storage)
}

// ---------------------------------------------------------------------------
// Errors. SQLite's errors are mapped to the same `LibrisError`s the other
// stores return, so the service cannot tell the stores apart.
// ---------------------------------------------------------------------------

fn storage(e: rusqlite::Error) -> LibrisError {
    LibrisError::Storage(e.to_string())
}

/// An INSERT that hit an existing primary key becomes `duplicate`. Anything
/// else is a storage error: a full disk must never read as "already exists".
fn insert_error(e: rusqlite::Error, duplicate: LibrisError) -> LibrisError {
    match &e {
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.extended_code.get() == ffi::SQLITE_CONSTRAINT_PRIMARYKEY =>
        {
            duplicate
        }
        _ => storage(e),
    }
}

/// Lets the `status` column be read and written as a `StatusRecord`. Allowed
/// by the orphan rule because `StatusRecord` is our own type.
impl ToSql for StatusRecord {
    fn to_sql(&self, a: Assign) -> rusqlite::Result<()> {
        self.as_str().to_sql(a)
    }
}

impl FromSql for StatusRecord {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let name = value.as_str()?;
        StatusRecord::parse(name)
            .ok_or_else(|| FromSqlError::Other(format!("unknown book status {name:?}").into()))
    }
}

// ---------------------------------------------------------------------------
// Rows. Each row is read into a record, then turned into an entity through
// the same checks as the JSON files (`TryFrom` in `records.rs`).
// ---------------------------------------------------------------------------

const BOOK_COLUMNS: &str = "id, title, author, year, pages, status";
const MEMBER_COLUMNS: &str = "id, name, email";
const LOAN_COLUMNS: &str = "id, book_id, member_id, loan_date, due_date, return_date";

fn book_record(row: &Row<'_>) -> rusqlite::Result<BookRecord> {
    Ok(BookRecord {
        id: row.get(0)?,
        title: row.get(1)?,
        author: row.get(2)?,
        year: row.get(3)?,
        pages: row.get(4)?,
        status: row.get(5)?,
    })
}

fn member_record(row: &Row<'_>) -> rusqlite::Result<MemberRecord> {
    Ok(MemberRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        email: row.get(2)?,
    })
}

fn loan_record(row: &Row<'_>) -> rusqlite::Result<LoanRecord> {
    Ok(LoanRecord {
        id: row.get(0)?,
        book_id: row.get(1)?,
        member_id: row.get(2)?,
        loan_date: row.get(3)?,
        due_date: row.get(4)?,
        return_date: row.get(5)?,
    })
}

impl SqliteStore {
    /// Runs a query that returns at most one row. `None` if there is none.
    fn one<R, T>(
        &self,
        sql: &str,
        id: u32,
        read: fn(&Row<'_>) -> rusqlite::Result<R>,
    ) -> Result<Option<T>, LibrisError>
    where
        T: TryFrom<R, Error = LibrisError>,
    {
        let mut statement = self.conn.prepare_cached(sql).map_err(storage)?;
        let record = statement
            .query_row([id], read)
            .optional()
            .map_err(storage)?;
        record.map(T::try_from).transpose()
    }

    /// Runs a query that returns any number of rows.
    fn all<R, T>(
        &self,
        sql: &str,
        read: fn(&Row<'_>) -> rusqlite::Result<R>,
    ) -> Result<Vec<T>, LibrisError>
    where
        T: TryFrom<R, Error = LibrisError>,
    {
        let mut statement = self.conn.prepare_cached(sql).map_err(storage)?;
        let records = statement.query_map([], read).map_err(storage)?;
        records
            .map(|record| T::try_from(record.map_err(storage)?))
            .collect()
    }

    /// Runs a write and returns how many rows it changed.
    fn write(&self, sql: &str, values: &[&dyn ToSql]) -> Result<usize, rusqlite::Error> {
        self.conn.prepare_cached(sql)?.execute(values)
    }
}

// ---------------------------------------------------------------------------
// The repositories. Every value goes into the SQL as a parameter (`?1`),
// never pasted into the SQL text, so no input can change the statement.
// ---------------------------------------------------------------------------

impl BookRepository for SqliteStore {
    fn add_book(&mut self, book: Book) -> Result<(), LibrisError> {
        let r = BookRecord::from(&book);
        self.write(
            "INSERT INTO books (id, title, author, year, pages, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![r.id, r.title, r.author, r.year, r.pages, r.status],
        )
        .map_err(|e| insert_error(e, LibrisError::DuplicateBook(book.id())))?;
        Ok(())
    }

    fn get_book(&self, id: BookId) -> Result<Book, LibrisError> {
        let sql = format!("SELECT {BOOK_COLUMNS} FROM books WHERE id = ?1");
        self.one(&sql, id.0, book_record)?
            .ok_or(LibrisError::BookNotFound(id))
    }

    fn update_book(&mut self, book: Book) -> Result<(), LibrisError> {
        let r = BookRecord::from(&book);
        let changed = self
            .write(
                "UPDATE books SET title = ?2, author = ?3, year = ?4, pages = ?5, status = ?6
                 WHERE id = ?1",
                params![r.id, r.title, r.author, r.year, r.pages, r.status],
            )
            .map_err(storage)?;
        if changed == 0 {
            return Err(LibrisError::BookNotFound(book.id()));
        }
        Ok(())
    }

    fn remove_book(&mut self, id: BookId) -> Result<Book, LibrisError> {
        // RETURNING hands back the deleted row, so this is one statement.
        let sql = format!("DELETE FROM books WHERE id = ?1 RETURNING {BOOK_COLUMNS}");
        self.one(&sql, id.0, book_record)?
            .ok_or(LibrisError::BookNotFound(id))
    }

    fn list_books(&self) -> Result<Vec<Book>, LibrisError> {
        let sql = format!("SELECT {BOOK_COLUMNS} FROM books ORDER BY id");
        self.all(&sql, book_record)
    }
}

impl MemberRepository for SqliteStore {
    fn add_member(&mut self, member: Member) -> Result<(), LibrisError> {
        let r = MemberRecord::from(&member);
        self.write(
            "INSERT INTO members (id, name, email) VALUES (?1, ?2, ?3)",
            params![r.id, r.name, r.email],
        )
        .map_err(|e| insert_error(e, LibrisError::DuplicateMember(member.id())))?;
        Ok(())
    }

    fn get_member(&self, id: MemberId) -> Result<Member, LibrisError> {
        let sql = format!("SELECT {MEMBER_COLUMNS} FROM members WHERE id = ?1");
        self.one(&sql, id.0, member_record)?
            .ok_or(LibrisError::MemberNotFound(id))
    }

    fn update_member(&mut self, member: Member) -> Result<(), LibrisError> {
        let r = MemberRecord::from(&member);
        let changed = self
            .write(
                "UPDATE members SET name = ?2, email = ?3 WHERE id = ?1",
                params![r.id, r.name, r.email],
            )
            .map_err(storage)?;
        if changed == 0 {
            return Err(LibrisError::MemberNotFound(member.id()));
        }
        Ok(())
    }

    fn remove_member(&mut self, id: MemberId) -> Result<Member, LibrisError> {
        let sql = format!("DELETE FROM members WHERE id = ?1 RETURNING {MEMBER_COLUMNS}");
        self.one(&sql, id.0, member_record)?
            .ok_or(LibrisError::MemberNotFound(id))
    }

    fn list_members(&self) -> Result<Vec<Member>, LibrisError> {
        let sql = format!("SELECT {MEMBER_COLUMNS} FROM members ORDER BY id");
        self.all(&sql, member_record)
    }
}

impl LoanRepository for SqliteStore {
    fn add_loan(&mut self, loan: Loan) -> Result<(), LibrisError> {
        let r = LoanRecord::from(&loan);
        self.write(
            "INSERT INTO loans (id, book_id, member_id, loan_date, due_date, return_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                r.id,
                r.book_id,
                r.member_id,
                r.loan_date,
                r.due_date,
                r.return_date
            ],
        )
        .map_err(|e| insert_error(e, LibrisError::DuplicateLoan(loan.id())))?;
        Ok(())
    }

    fn get_loan(&self, id: LoanId) -> Result<Loan, LibrisError> {
        let sql = format!("SELECT {LOAN_COLUMNS} FROM loans WHERE id = ?1");
        self.one(&sql, id.0, loan_record)?
            .ok_or(LibrisError::LoanNotFound(id))
    }

    fn update_loan(&mut self, loan: Loan) -> Result<(), LibrisError> {
        let r = LoanRecord::from(&loan);
        let changed = self
            .write(
                "UPDATE loans
                 SET book_id = ?2, member_id = ?3, loan_date = ?4, due_date = ?5, return_date = ?6
                 WHERE id = ?1",
                params![
                    r.id,
                    r.book_id,
                    r.member_id,
                    r.loan_date,
                    r.due_date,
                    r.return_date
                ],
            )
            .map_err(storage)?;
        if changed == 0 {
            return Err(LibrisError::LoanNotFound(loan.id()));
        }
        Ok(())
    }

    fn list_loans(&self) -> Result<Vec<Loan>, LibrisError> {
        let sql = format!("SELECT {LOAN_COLUMNS} FROM loans ORDER BY id");
        self.all(&sql, loan_record)
    }
}

fn user(row: &Row<'_>) -> rusqlite::Result<(String, String)> {
    Ok((row.get(0)?, row.get(1)?))
}

/// Rebuilds a user from a row. The name goes through `Username::new`, like
/// every other stored value goes through the domain's checks.
fn user_from((name, password_hash): (String, String)) -> Result<User, LibrisError> {
    Ok(User::new(Username::new(&name)?, password_hash))
}

impl UserRepository for SqliteStore {
    fn add_user(&mut self, user: User) -> Result<(), LibrisError> {
        self.write(
            "INSERT INTO users (name, password_hash) VALUES (?1, ?2)",
            params![user.name().as_str(), user.password_hash()],
        )
        .map_err(|e| insert_error(e, LibrisError::DuplicateUser(user.name().clone())))?;
        Ok(())
    }

    fn get_user(&self, name: &Username) -> Result<User, LibrisError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT name, password_hash FROM users WHERE name = ?1")
            .map_err(storage)?;
        let row = statement
            .query_row([name.as_str()], user)
            .optional()
            .map_err(storage)?;
        row.map(user_from)
            .transpose()?
            .ok_or_else(|| LibrisError::UserNotFound(name.clone()))
    }

    fn remove_user(&mut self, name: &Username) -> Result<User, LibrisError> {
        let mut statement = self
            .conn
            .prepare_cached("DELETE FROM users WHERE name = ?1 RETURNING name, password_hash")
            .map_err(storage)?;
        let row = statement
            .query_row([name.as_str()], user)
            .optional()
            .map_err(storage)?;
        row.map(user_from)
            .transpose()?
            .ok_or_else(|| LibrisError::UserNotFound(name.clone()))
    }

    fn list_users(&self) -> Result<Vec<User>, LibrisError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT name, password_hash FROM users ORDER BY name")
            .map_err(storage)?;
        let rows = statement.query_map([], user).map_err(storage)?;
        rows.map(|row| user_from(row.map_err(storage)?)).collect()
    }
}

impl SessionRepository for SqliteStore {
    fn add_session(&mut self, session: Session) -> Result<(), LibrisError> {
        self.write(
            "INSERT INTO sessions (token_hash, user_name, expires_at) VALUES (?1, ?2, ?3)",
            params![
                session.token_hash(),
                session.user().as_str(),
                session.expires_at()
            ],
        )
        .map_err(storage)?;
        Ok(())
    }

    fn get_session(&self, token_hash: &str) -> Result<Option<Session>, LibrisError> {
        let mut statement = self
            .conn
            .prepare_cached(
                "SELECT token_hash, user_name, expires_at FROM sessions WHERE token_hash = ?1",
            )
            .map_err(storage)?;
        let row = statement
            .query_row([token_hash], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .optional()
            .map_err(storage)?;
        row.map(|(hash, user, expires_at)| {
            Ok(Session::new(hash, Username::new(&user)?, expires_at))
        })
        .transpose()
    }

    fn remove_session(&mut self, token_hash: &str) -> Result<(), LibrisError> {
        self.write(
            "DELETE FROM sessions WHERE token_hash = ?1",
            params![token_hash],
        )
        .map_err(storage)?;
        Ok(())
    }

    fn remove_sessions_of(&mut self, user: &Username) -> Result<(), LibrisError> {
        self.write(
            "DELETE FROM sessions WHERE user_name = ?1",
            params![user.as_str()],
        )
        .map_err(storage)?;
        Ok(())
    }

    fn remove_expired_sessions(&mut self, now: i64) -> Result<(), LibrisError> {
        self.write("DELETE FROM sessions WHERE expires_at <= ?1", params![now])
            .map_err(storage)?;
        Ok(())
    }
}

const TOKEN_COLUMNS: &str = "token_hash, user_name, name, read_only, created_at";

type TokenRow = (String, String, String, bool, i64);

fn token_row(row: &Row<'_>) -> rusqlite::Result<TokenRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
    ))
}

/// Rebuilds a token from a row, through the domain's checks.
fn token_from(
    (hash, user, name, read_only, created_at): TokenRow,
) -> Result<ApiToken, LibrisError> {
    ApiToken::new(hash, Username::new(&user)?, &name, read_only, created_at)
}

impl TokenRepository for SqliteStore {
    fn add_token(&mut self, token: ApiToken) -> Result<(), LibrisError> {
        self.write(
            "INSERT INTO api_tokens (token_hash, user_name, name, read_only, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                token.token_hash(),
                token.user().as_str(),
                token.name(),
                token.read_only(),
                token.created_at()
            ],
        )
        .map_err(|e| match &e {
            // The UNIQUE (user_name, name) rule, not the primary key.
            rusqlite::Error::SqliteFailure(failure, _)
                if failure.extended_code.get() == ffi::SQLITE_CONSTRAINT_UNIQUE =>
            {
                LibrisError::DuplicateToken(token.user().clone(), token.name().to_string())
            }
            _ => storage(e),
        })?;
        Ok(())
    }

    fn get_token(&self, token_hash: &str) -> Result<Option<ApiToken>, LibrisError> {
        let sql = format!("SELECT {TOKEN_COLUMNS} FROM api_tokens WHERE token_hash = ?1");
        let mut statement = self.conn.prepare_cached(&sql).map_err(storage)?;
        let row = statement
            .query_row([token_hash], token_row)
            .optional()
            .map_err(storage)?;
        row.map(token_from).transpose()
    }

    fn list_tokens(&self) -> Result<Vec<ApiToken>, LibrisError> {
        let sql = format!("SELECT {TOKEN_COLUMNS} FROM api_tokens ORDER BY user_name, name");
        let mut statement = self.conn.prepare_cached(&sql).map_err(storage)?;
        let rows = statement.query_map([], token_row).map_err(storage)?;
        rows.map(|row| token_from(row.map_err(storage)?)).collect()
    }

    fn remove_token(&mut self, user: &Username, name: &str) -> Result<ApiToken, LibrisError> {
        let sql = format!(
            "DELETE FROM api_tokens WHERE user_name = ?1 AND name = ?2 RETURNING {TOKEN_COLUMNS}"
        );
        let mut statement = self.conn.prepare_cached(&sql).map_err(storage)?;
        let row = statement
            .query_row([user.as_str(), name], token_row)
            .optional()
            .map_err(storage)?;
        row.map(token_from)
            .transpose()?
            .ok_or_else(|| LibrisError::TokenNotFound(user.clone(), name.to_string()))
    }

    fn remove_tokens_of(&mut self, user: &Username) -> Result<(), LibrisError> {
        self.write(
            "DELETE FROM api_tokens WHERE user_name = ?1",
            params![user.as_str()],
        )
        .map_err(storage)?;
        Ok(())
    }
}

impl EventRepository for SqliteStore {
    fn add_event(&mut self, event: Event) -> Result<(), LibrisError> {
        let r = EventRecord::from(&event);
        self.write(
            "INSERT INTO events (at, actor, action, subject) VALUES (?1, ?2, ?3, ?4)",
            params![r.at, r.actor, r.action, r.subject],
        )
        .map_err(storage)?;
        Ok(())
    }

    fn list_events(&self, limit: usize) -> Result<Vec<Event>, LibrisError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = self
            .conn
            .prepare_cached(
                "SELECT at, actor, action, subject FROM events ORDER BY id DESC LIMIT ?1",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map([limit], |row| {
                Ok(EventRecord {
                    at: row.get(0)?,
                    actor: row.get(1)?,
                    action: row.get(2)?,
                    subject: row.get(3)?,
                })
            })
            .map_err(storage)?;
        rows.map(|row| Event::try_from(row.map_err(storage)?))
            .collect()
    }
}

impl Store for SqliteStore {
    /// The outermost transaction is `BEGIN IMMEDIATE ... COMMIT`: it takes the
    /// write lock at the start, so two processes never both read, then both
    /// try to write. A transaction inside it is a savepoint, which can be
    /// rolled back on its own.
    fn transaction<T>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T, LibrisError>,
    ) -> Result<T, LibrisError> {
        let savepoint = format!("libris_{}", self.depth);
        let (begin, commit, rollback) = if self.depth == 0 {
            (
                "BEGIN IMMEDIATE".to_string(),
                "COMMIT".to_string(),
                "ROLLBACK".to_string(),
            )
        } else {
            (
                format!("SAVEPOINT {savepoint}"),
                format!("RELEASE {savepoint}"),
                format!("ROLLBACK TO {savepoint}; RELEASE {savepoint}"),
            )
        };

        self.conn.execute_batch(&begin).map_err(storage)?;
        self.depth += 1;
        let result = work(self);
        self.depth -= 1;

        let end = match &result {
            Ok(_) => self.conn.execute_batch(&commit),
            Err(_) => self.conn.execute_batch(&rollback),
        };
        match (result, end) {
            (Ok(value), Ok(())) => Ok(value),
            (Ok(_), Err(e)) => {
                // The commit failed (for example, the disk is full), so the
                // transaction is still open. Undo it; the commit error is the
                // one worth reporting.
                let _ = self.conn.execute_batch(&rollback);
                Err(storage(e))
            }
            // The work's error explains what went wrong; a failed rollback
            // after it is secondary.
            (Err(e), _) => Err(e),
        }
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

    fn version(store: &SqliteStore) -> u32 {
        store
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn a_new_database_gets_the_latest_schema() {
        let store = SqliteStore::open_in_memory().unwrap();
        assert_eq!(version(&store), latest_version());
    }

    #[test]
    fn data_survives_reopening_and_migrations_run_once() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("nested").join("libris.db");
        let mut store = SqliteStore::open(&path).unwrap();
        store.add_book(book(1)).unwrap();
        drop(store);

        let reopened = SqliteStore::open(&path).unwrap();
        assert_eq!(reopened.get_book(BookId(1)).unwrap(), book(1));
        assert_eq!(version(&reopened), latest_version());
    }

    #[test]
    fn a_database_file_uses_write_ahead_logging() {
        let dir = tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("libris.db")).unwrap();
        let mode: String = store
            .conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn a_version_1_database_is_upgraded_and_keeps_its_data() {
        // A database as v1.4 left it: only the first step run.
        let dir = tempdir().unwrap();
        let path = dir.path().join("libris.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(MIGRATIONS.first().unwrap()).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO books VALUES (1, 'Dune', 'Frank Herbert', 1965, 412, 'available')",
            [],
        )
        .unwrap();
        drop(conn);

        let store = SqliteStore::open(&path).unwrap();
        assert_eq!(version(&store), latest_version());
        assert_eq!(store.get_book(BookId(1)).unwrap(), book(1));
        assert!(store.list_users().unwrap().is_empty());
    }

    #[test]
    fn a_plain_password_cannot_be_stored() {
        let store = SqliteStore::open_in_memory().unwrap();
        let plain = store.conn.execute(
            "INSERT INTO users VALUES ('alice', 'correct horse battery staple')",
            [],
        );
        assert!(plain.is_err());
    }

    #[test]
    fn a_database_from_a_newer_libris_is_refused() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("libris.db");
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", latest_version() + 1)
            .unwrap();
        drop(conn);

        let result = SqliteStore::open(&path);
        assert!(matches!(result, Err(LibrisError::Storage(m)) if m.contains("newer")));
    }

    #[test]
    fn the_schema_rejects_impossible_rows() {
        let store = SqliteStore::open_in_memory().unwrap();
        let no_pages = store.conn.execute(
            "INSERT INTO books VALUES (1, 'Dune', 'Frank Herbert', 1965, 0, 'available')",
            [],
        );
        assert!(no_pages.is_err());
        let bad_status = store.conn.execute(
            "INSERT INTO books VALUES (1, 'Dune', 'Frank Herbert', 1965, 412, 'eaten')",
            [],
        );
        assert!(bad_status.is_err());
        let due_before_loan = store.conn.execute(
            "INSERT INTO loans VALUES (1, 1, 1, '2026-01-10', '2026-01-01', NULL)",
            [],
        );
        assert!(due_before_loan.is_err());
    }

    #[test]
    fn rows_are_checked_by_the_domain_when_read() {
        // The schema does not know every rule (a member's email needs an @),
        // so rows are rebuilt through `Member::new`, like the JSON files.
        let store = SqliteStore::open_in_memory().unwrap();
        store
            .conn
            .execute("INSERT INTO members VALUES (1, 'Alice', 'no-at-sign')", [])
            .unwrap();
        assert_eq!(
            store.get_member(MemberId(1)),
            Err(LibrisError::InvalidEmail)
        );
        assert_eq!(store.list_members(), Err(LibrisError::InvalidEmail));
    }

    #[test]
    fn storage_errors_are_not_reported_as_duplicates() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        store.conn.execute_batch("DROP TABLE books").unwrap();
        let result = store.add_book(book(1));
        assert!(matches!(result, Err(LibrisError::Storage(_))));
    }
}
