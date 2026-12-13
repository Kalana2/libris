//! Several `libris` processes on one data directory, like the CLI running
//! while `libris serve` or `libris mcp` is open. These run the real binary.

use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

use libris::domain::book::BookId;
use libris::repository::json::JsonStore;
use libris::repository::sqlite::SqliteStore;
use libris::repository::{BookRepository, LoanRepository};
use tempfile::TempDir;

/// Starts `libris --data-dir <dir> <args>` without waiting for it.
fn start(dir: &Path, args: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_libris"))
        .arg("--data-dir")
        .arg(dir)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Runs `libris --data-dir <dir> <args>` and waits for it.
fn run(dir: &Path, args: &[&str]) -> Output {
    start(dir, args).wait_with_output().unwrap()
}

fn succeeded(output: &Output) -> bool {
    if !output.status.success() {
        eprintln!("{}", String::from_utf8_lossy(&output.stderr));
    }
    output.status.success()
}

/// Starts `libris add-book` for a copy of "Dune" with this ID.
fn add_book(dir: &Path, id: &str) -> Child {
    let book = [
        "add-book",
        "--id",
        id,
        "--title",
        "Dune",
        "--author",
        "Frank Herbert",
        "--year",
        "1965",
        "--pages",
        "412",
    ];
    start(dir, &book)
}

fn database(dir: &TempDir) -> SqliteStore {
    SqliteStore::open(dir.path().join("libris.db")).unwrap()
}

#[test]
fn processes_writing_at_once_lose_nothing() {
    let dir = TempDir::new().unwrap();
    // With the old JSON files, each process rewrote the whole file from its
    // own copy, so most of these books would be lost.
    let children: Vec<Child> = (1..=8)
        .map(|id| add_book(dir.path(), &id.to_string()))
        .collect();
    for child in children {
        assert!(succeeded(&child.wait_with_output().unwrap()));
    }

    let ids: Vec<u32> = database(&dir)
        .list_books()
        .unwrap()
        .iter()
        .map(|b| b.id().0)
        .collect();
    assert_eq!(ids, (1..=8).collect::<Vec<_>>());
}

#[test]
fn only_one_of_two_racing_lends_wins() {
    let dir = TempDir::new().unwrap();
    assert!(succeeded(
        &add_book(dir.path(), "1").wait_with_output().unwrap()
    ));
    for (id, name) in [("1", "Alice"), ("2", "Bob")] {
        let email = format!("{name}@example.com");
        let member = ["add-member", "--id", id, "--name", name, "--email", &email];
        assert!(succeeded(&run(dir.path(), &member)));
    }

    let alice = start(dir.path(), &["lend", "--book", "1", "--member", "1"]);
    let bob = start(dir.path(), &["lend", "--book", "1", "--member", "2"]);
    let wins = [alice, bob]
        .into_iter()
        .map(|child| child.wait_with_output().unwrap().status.success())
        .filter(|won| *won)
        .count();

    assert_eq!(wins, 1);
    assert_eq!(database(&dir).list_loans().unwrap().len(), 1);
}

#[test]
fn an_open_store_sees_writes_from_another_process() {
    let dir = TempDir::new().unwrap();
    // Like `libris serve`: one long-lived connection...
    let open = database(&dir);
    assert!(open.list_books().unwrap().is_empty());

    // ...while the CLI adds a book in another process.
    assert!(succeeded(
        &add_book(dir.path(), "1").wait_with_output().unwrap()
    ));

    assert!(open.get_book(BookId(1)).is_ok());
}

#[test]
fn import_then_export_gives_back_the_same_files() {
    let old = TempDir::new().unwrap();
    let data = TempDir::new().unwrap();
    let backup = TempDir::new().unwrap();

    // A library in the pre-1.4 JSON files, made with the old CLI flow.
    {
        let mut json = JsonStore::open(old.path()).unwrap();
        use libris::domain::book::Book;
        use libris::domain::member::{Member, MemberId};
        use libris::repository::MemberRepository;
        use libris::service::library::LibraryService;
        let book = Book::builder()
            .id(BookId(1))
            .title("Dune")
            .author("Frank Herbert")
            .year(1965)
            .pages(412)
            .build()
            .unwrap();
        json.add_book(book).unwrap();
        json.add_member(Member::new(MemberId(1), "Alice", "alice@example.com").unwrap())
            .unwrap();
        let mut service = LibraryService::new(json);
        let today = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let by = libris::domain::event::Origin::new(libris::domain::event::Actor::CommandLine, 0);
        service
            .lend_book(&by, BookId(1), MemberId(1), today)
            .unwrap();
    }

    let from = old.path().to_str().unwrap();
    let imported = run(data.path(), &["import", "--from", from]);
    assert!(succeeded(&imported));
    assert!(
        String::from_utf8_lossy(&imported.stdout)
            .contains("1 books, 1 members, 1 loans and 1 events")
    );

    // Importing twice would merge two libraries: refused, nothing changes.
    let again = run(data.path(), &["import", "--from", from]);
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("empty"));

    let to = backup.path().to_str().unwrap();
    assert!(succeeded(&run(data.path(), &["export", "--to", to])));
    // The audit log (the lend, above) goes along too.
    for file in ["books.json", "members.json", "loans.json", "events.json"] {
        let before = std::fs::read_to_string(old.path().join(file)).unwrap();
        let after = std::fs::read_to_string(backup.path().join(file)).unwrap();
        assert_eq!(before, after, "{file} changed on the way through");
    }
}

#[test]
fn old_json_data_gets_a_hint_to_import() {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("books.json"), "[]").unwrap();
    let output = run(dir.path(), &["list-books"]);
    assert!(succeeded(&output));
    assert!(String::from_utf8_lossy(&output.stderr).contains("import --from"));
}

/// Runs `libris user add <name> --password-stdin`, typing `password`.
fn add_user(dir: &Path, name: &str, password: &str) -> Output {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_libris"))
        .arg("--data-dir")
        .arg(dir)
        .args(["user", "add", name, "--password-stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "{password}").unwrap();
    drop(stdin);
    child.wait_with_output().unwrap()
}

#[test]
fn accounts_are_managed_from_the_command_line() {
    let dir = TempDir::new().unwrap();
    let password = "correct horse battery staple";

    assert!(succeeded(&add_user(dir.path(), "Alice", password)));
    let duplicate = add_user(dir.path(), "alice", password);
    assert!(!duplicate.status.success());
    assert!(String::from_utf8_lossy(&duplicate.stderr).contains("already exists"));
    let short = add_user(dir.path(), "bob", "hunter2");
    assert!(!short.status.success());
    assert!(String::from_utf8_lossy(&short.stderr).contains("at least 12"));

    let listed = run(dir.path(), &["user", "list"]);
    assert_eq!(String::from_utf8_lossy(&listed.stdout).trim(), "alice");

    assert!(succeeded(&run(dir.path(), &["user", "remove", "alice"])));
    let listed = run(dir.path(), &["user", "list"]);
    assert_eq!(String::from_utf8_lossy(&listed.stdout).trim(), "no users");
}

#[test]
fn the_password_is_nowhere_in_the_data_directory() {
    let dir = TempDir::new().unwrap();
    let password = "a very particular passphrase";
    assert!(succeeded(&add_user(dir.path(), "alice", password)));

    // Every file Libris left behind: the database and any WAL files.
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        let found = bytes
            .windows(password.len())
            .any(|window| window == password.as_bytes());
        assert!(!found, "the plain password was written to disk");
    }
}

#[test]
fn api_tokens_are_managed_from_the_command_line() {
    let dir = TempDir::new().unwrap();
    assert!(succeeded(&add_user(
        dir.path(),
        "alice",
        "correct horse battery staple"
    )));

    let created = run(
        dir.path(),
        &[
            "token",
            "create",
            "--user",
            "alice",
            "--name",
            "ci",
            "--read-only",
        ],
    );
    assert!(succeeded(&created));
    // stdout is the token alone, so a script can capture it.
    let token = String::from_utf8_lossy(&created.stdout).trim().to_string();
    assert!(token.starts_with("lbr_") && token.len() == 68, "{token}");
    assert!(String::from_utf8_lossy(&created.stderr).contains("shown only this once"));

    // Listed by name, never the token itself.
    let listed = String::from_utf8_lossy(&run(dir.path(), &["token", "list"]).stdout).to_string();
    assert!(listed.contains("alice\tci\tread-only"));
    assert!(!listed.contains(&token[4..]));

    // The token is nowhere in the data directory either.
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        let found = bytes.windows(64).any(|w| w == &token.as_bytes()[4..]);
        assert!(!found, "the plain token was written to disk");
    }

    let revoke = ["token", "revoke", "--user", "alice", "--name", "ci"];
    assert!(succeeded(&run(dir.path(), &revoke)));
    assert!(!run(dir.path(), &revoke).status.success());
    let listed = run(dir.path(), &["token", "list"]);
    assert_eq!(String::from_utf8_lossy(&listed.stdout).trim(), "no tokens");
}

#[test]
fn the_command_line_shows_the_audit_log() {
    let dir = TempDir::new().unwrap();
    assert!(succeeded(
        &add_book(dir.path(), "1").wait_with_output().unwrap()
    ));
    assert!(succeeded(&run(dir.path(), &["mark-damaged", "--id", "1"])));

    let output = run(dir.path(), &["activity", "--limit", "5"]);
    assert!(succeeded(&output));
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    // Newest first, each naming who did it.
    assert!(
        lines[0].contains("command line  book.damaged  book 1 \"Dune\""),
        "{text}"
    );
    assert!(lines[1].contains("command line  book.added"), "{text}");
}
