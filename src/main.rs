mod cli;
mod mcp;
mod web;

use std::error::Error;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};

use clap::Parser;
use cli::{Cli, Command, TokenCommand, TopCommand, UserCommand, commands};
use libris::LibrisError;
use libris::domain::event::{Actor, Origin};
use libris::repository::json::JsonStore;
use libris::repository::sqlite::SqliteStore;
use libris::repository::transfer::copy_all;
use libris::service::accounts::AccountService;
use libris::service::library::LibraryService;

/// The database file inside the data directory.
const DATABASE: &str = "libris.db";

fn database_path(data_dir: &Path) -> PathBuf {
    data_dir.join(DATABASE)
}

/// Opens the library every front door uses. This is the one place that
/// decides which `Store` the app runs on (the composition root).
fn open_library(data_dir: &Path) -> Result<LibraryService<SqliteStore>, LibrisError> {
    let database = database_path(data_dir);
    // Before v1.4 the library was three JSON files. Point at `import`
    // instead of silently starting an empty database next to them.
    if !database.exists() && data_dir.join("books.json").exists() {
        eprintln!(
            "note: {dir} holds JSON files from an older Libris. Move them into the \
             database with:\n  libris --data-dir {dir} import --from {dir}",
            dir = data_dir.display()
        );
    }
    Ok(LibraryService::new(SqliteStore::open(database)?))
}

fn run_command(data_dir: &Path, command: Command) -> Result<String, LibrisError> {
    let mut service = open_library(data_dir)?;
    let now = chrono::Local::now();
    // Someone at this machine's command line: the audit log says so.
    let origin = Origin::new(Actor::CommandLine, now.timestamp());
    commands::execute(&mut service, command, &origin, now.date_naive())
}

/// `libris import --from <dir>`: JSON files into the database.
fn import(data_dir: &Path, from: &Path) -> Result<String, LibrisError> {
    if !from.is_dir() {
        return Err(LibrisError::Storage(format!(
            "{} is not a directory",
            from.display()
        )));
    }
    let source = JsonStore::open(from)?;
    let database = database_path(data_dir);
    let copied = copy_all(&source, &mut SqliteStore::open(&database)?)?;
    Ok(format!(
        "imported {} books, {} members, {} loans and {} events from {} into {}",
        copied.books,
        copied.members,
        copied.loans,
        copied.events,
        from.display(),
        database.display()
    ))
}

/// `libris export --to <dir>`: the database out to JSON files.
fn export(data_dir: &Path, to: &Path) -> Result<String, LibrisError> {
    let database = database_path(data_dir);
    let source = SqliteStore::open(&database)?;
    let copied = copy_all(&source, &mut JsonStore::open(to)?)?;
    Ok(format!(
        "exported {} books, {} members, {} loans and {} events from {} to {}",
        copied.books,
        copied.members,
        copied.loans,
        copied.events,
        database.display(),
        to.display()
    ))
}

/// `libris user ...`. Accounts live in the same database as the library.
fn user(data_dir: &Path, command: UserCommand) -> Result<String, Box<dyn Error>> {
    let mut accounts = AccountService::new(SqliteStore::open(database_path(data_dir))?);
    match command {
        UserCommand::Add {
            name,
            password_stdin,
        } => {
            let password = if password_stdin {
                password_from_stdin()?
            } else {
                password_from_terminal()?
            };
            let name = accounts.add_user(&name, &password)?;
            Ok(format!("added user {name}"))
        }
        UserCommand::List => {
            let users = accounts.list_users()?;
            if users.is_empty() {
                return Ok("no users".to_string());
            }
            let names: Vec<String> = users.iter().map(|u| u.name().to_string()).collect();
            Ok(names.join("\n"))
        }
        UserCommand::Remove { name } => {
            let user = accounts.remove_user(&name)?;
            Ok(format!("removed user {}", user.name()))
        }
    }
}

/// `libris token ...`. Tokens live in the same database as the accounts.
fn token(data_dir: &Path, command: TokenCommand) -> Result<String, Box<dyn Error>> {
    let mut accounts = AccountService::new(SqliteStore::open(database_path(data_dir))?);
    match command {
        TokenCommand::Create {
            user,
            name,
            read_only,
        } => {
            let now = chrono::Utc::now().timestamp();
            let token = accounts.create_token(&user, &name, read_only, now)?;
            // The warning goes to stderr, so `TOKEN=$(libris token create ...)`
            // captures the token alone.
            eprintln!(
                "Created {} token {name:?} for {user}. Copy it now: it is shown only this once.",
                if read_only { "a read-only" } else { "a" }
            );
            Ok(token)
        }
        TokenCommand::List => {
            let tokens = accounts.list_tokens()?;
            if tokens.is_empty() {
                return Ok("no tokens".to_string());
            }
            let lines: Vec<String> = tokens
                .iter()
                .map(|t| {
                    let created = chrono::DateTime::from_timestamp(t.created_at(), 0)
                        .map(|d| d.format("%Y-%m-%d").to_string())
                        .unwrap_or_default();
                    let access = if t.read_only() {
                        "read-only"
                    } else {
                        "read-write"
                    };
                    format!("{}\t{}\t{access}\tcreated {created}", t.user(), t.name())
                })
                .collect();
            Ok(lines.join("\n"))
        }
        TokenCommand::Revoke { user, name } => {
            let revoked = accounts.revoke_token(&user, &name)?;
            Ok(format!(
                "revoked token {:?} of {}",
                revoked.name(),
                revoked.user()
            ))
        }
    }
}

/// Asks twice on the terminal, with typing hidden, so the password never
/// appears on screen, in the shell history or in the process list.
fn password_from_terminal() -> Result<String, Box<dyn Error>> {
    let password = rpassword::prompt_password("Password: ")?;
    let again = rpassword::prompt_password("Password again: ")?;
    if password != again {
        return Err("the passwords do not match".into());
    }
    Ok(password)
}

/// The first line of standard input, without its line ending:
/// `printf '%s\n' "$PW" | libris user add alice --password-stdin`.
fn password_from_stdin() -> Result<String, Box<dyn Error>> {
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

fn run(cli: Cli) -> Result<(), Box<dyn Error>> {
    let Cli { data_dir, command } = cli;
    match command {
        TopCommand::Serve { port, web_dir } => {
            let accounts = AccountService::new(SqliteStore::open(database_path(&data_dir))?);
            web::serve(open_library(&data_dir)?, accounts, &web_dir, port)
        }
        TopCommand::Mcp => mcp::serve(open_library(&data_dir)?, &database_path(&data_dir)),
        TopCommand::Import { from } => {
            println!("{}", import(&data_dir, &from)?);
            Ok(())
        }
        TopCommand::Export { to } => {
            println!("{}", export(&data_dir, &to)?);
            Ok(())
        }
        TopCommand::Token { command } => {
            println!("{}", token(&data_dir, command)?);
            Ok(())
        }
        TopCommand::User { command } => {
            println!("{}", user(&data_dir, command)?);
            Ok(())
        }
        TopCommand::Library(command) => {
            println!("{}", run_command(&data_dir, command)?);
            Ok(())
        }
    }
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
