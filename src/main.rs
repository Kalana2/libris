mod cli;
mod mcp;
mod web;

use std::error::Error;
use std::path::Path;

use clap::Parser;
use cli::{Cli, Command, TopCommand, commands};
use libris::LibrisError;
use libris::repository::json::{JsonBookRepository, JsonLoanRepository, JsonMemberRepository};
use libris::service::library::LibraryService;

fn run_command(data_dir: &Path, command: Command) -> Result<String, LibrisError> {
    let mut service = LibraryService::new(
        JsonBookRepository::open(data_dir.join("books.json"))?,
        JsonMemberRepository::open(data_dir.join("members.json"))?,
        JsonLoanRepository::open(data_dir.join("loans.json"))?,
    );
    let today = chrono::Local::now().date_naive();
    commands::execute(&mut service, command, today)
}

fn run(cli: Cli) -> Result<(), Box<dyn Error>> {
    let Cli { data_dir, command } = cli;
    match command {
        TopCommand::Serve { port, web_dir } => web::serve(&data_dir, &web_dir, port),
        TopCommand::Mcp => mcp::serve(&data_dir),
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
