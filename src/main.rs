mod cli;

use clap::Parser;
use cli::{Cli, commands};
use libris::LibrisError;
use libris::repository::json::{JsonBookRepository, JsonLoanRepository, JsonMemberRepository};
use libris::service::library::LibraryService;

fn run(cli: Cli) -> Result<String, LibrisError> {
    let Cli { data_dir, command } = cli;
    let mut service = LibraryService::new(
        JsonBookRepository::open(data_dir.join("books.json"))?,
        JsonMemberRepository::open(data_dir.join("members.json"))?,
        JsonLoanRepository::open(data_dir.join("loans.json"))?,
    );
    let today = chrono::Local::now().date_naive();
    commands::execute(&mut service, command, today)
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
