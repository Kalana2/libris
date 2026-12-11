mod cli;
mod mcp;
mod web;

use std::error::Error;
use std::path::{Path, PathBuf};

use clap::Parser;
use cli::{Cli, Command, TopCommand, commands};
use libris::LibrisError;
use libris::repository::json::JsonStore;
use libris::repository::sqlite::SqliteStore;
use libris::repository::transfer::copy_all;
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
    let today = chrono::Local::now().date_naive();
    commands::execute(&mut service, command, today)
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
        "imported {} books, {} members and {} loans from {} into {}",
        copied.books,
        copied.members,
        copied.loans,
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
        "exported {} books, {} members and {} loans from {} to {}",
        copied.books,
        copied.members,
        copied.loans,
        database.display(),
        to.display()
    ))
}

fn run(cli: Cli) -> Result<(), Box<dyn Error>> {
    let Cli { data_dir, command } = cli;
    match command {
        TopCommand::Serve { port, web_dir } => web::serve(open_library(&data_dir)?, &web_dir, port),
        TopCommand::Mcp => mcp::serve(open_library(&data_dir)?, &database_path(&data_dir)),
        TopCommand::Import { from } => {
            println!("{}", import(&data_dir, &from)?);
            Ok(())
        }
        TopCommand::Export { to } => {
            println!("{}", export(&data_dir, &to)?);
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
