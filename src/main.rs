mod cli;

use clap::Parser;
use cli::{Cli, commands};
use libris::LibrisError;
use libris::repository::in_memory::{
    InMemoryBookRepository, InMemoryLoanRepository, InMemoryMemberRepository,
};
use libris::service::library::LibraryService;

fn run(cli: Cli) -> Result<String, LibrisError> {
    let mut service = LibraryService::new(
        InMemoryBookRepository::new(),
        InMemoryMemberRepository::new(),
        InMemoryLoanRepository::new(),
    );
    let today = chrono::Local::now().date_naive();
    commands::execute(&mut service, cli.command, today)
}

fn main() {
    match run(Cli::parse()) {
        Ok(output) => println!("{output}"),
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}
