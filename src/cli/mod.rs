pub mod commands;

use std::path::PathBuf;

use chrono::NaiveDate;
use clap::{Parser, Subcommand};

/// Libris: a small library manager.
#[derive(Debug, Parser)]
#[command(name = "libris", version, about)]
pub struct Cli {
    /// Directory that holds the library database (libris.db)
    #[arg(long, global = true, default_value = "data")]
    pub data_dir: PathBuf,

    #[command(subcommand)]
    pub command: TopCommand,
}

/// The top level: run a server, move data in or out, or run one library
/// command.
#[derive(Debug, Subcommand)]
pub enum TopCommand {
    /// Start the HTTP JSON API
    Serve {
        /// Port to listen on (on 127.0.0.1)
        #[arg(long, default_value_t = 3000)]
        port: u16,
        /// Built web front end to serve at / (from `npm run build` in web/)
        #[arg(long, default_value = "web/dist")]
        web_dir: PathBuf,
    },
    /// Serve the library to AI agents over MCP (stdio)
    Mcp,
    /// Copy a library saved as JSON files (books.json, members.json,
    /// loans.json) into the database. The database must be empty.
    Import {
        /// Directory that holds the JSON files
        #[arg(long)]
        from: PathBuf,
    },
    /// Copy the library out to JSON files, for a backup or to read by hand.
    /// The target directory must not hold a library already.
    Export {
        /// Directory to write the JSON files to (created if needed)
        #[arg(long)]
        to: PathBuf,
    },
    /// Manage the librarian accounts that may sign in
    User {
        #[command(subcommand)]
        command: UserCommand,
    },
    /// Manage API tokens, for scripts and AI agents that call the HTTP API
    Token {
        #[command(subcommand)]
        command: TokenCommand,
    },
    #[command(flatten)]
    Library(Command),
}

/// `libris token ...`: API tokens.
#[derive(Debug, Subcommand)]
pub enum TokenCommand {
    /// Create a token and print it. It is shown only this once.
    Create {
        /// The account the token acts for
        #[arg(long)]
        user: String,
        /// A name to tell your tokens apart, such as "backup-script"
        #[arg(long)]
        name: String,
        /// The token may only read, never change anything
        #[arg(long)]
        read_only: bool,
    },
    /// List the tokens (their names, never the tokens themselves)
    List,
    /// Revoke a token: it stops working at once
    Revoke {
        #[arg(long)]
        user: String,
        #[arg(long)]
        name: String,
    },
}

/// `libris user ...`: librarian accounts.
#[derive(Debug, Subcommand)]
pub enum UserCommand {
    /// Create an account. Asks for the password twice, without showing it.
    Add {
        /// Sign-in name: 3 to 32 of a-z, 0-9, '.', '_', '-', starting with a letter
        name: String,
        /// Read the password from the first line of standard input instead
        /// of asking (for scripts). Never put a password in the command line.
        #[arg(long)]
        password_stdin: bool,
    },
    /// List the accounts
    List,
    /// Delete an account
    Remove { name: String },
}

/// Everything the CLI can do with the library.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add a book to the library
    AddBook {
        #[arg(long)]
        id: u32,
        #[arg(long)]
        title: String,
        #[arg(long)]
        author: String,
        #[arg(long)]
        year: u16,
        #[arg(long)]
        pages: u16,
    },
    /// List all books
    ListBooks,
    /// Find books whose title or author contains the text (ignoring case)
    FindBook {
        #[arg(long)]
        text: String,
    },
    /// Remove a book that is not on loan
    RemoveBook {
        #[arg(long)]
        id: u32,
    },
    /// Mark a book as lost (it must not be on loan)
    MarkLost {
        #[arg(long)]
        id: u32,
    },
    /// Mark a book as damaged (it must not be on loan)
    MarkDamaged {
        #[arg(long)]
        id: u32,
    },
    /// Repair a damaged book so it can be lent again
    Repair {
        #[arg(long)]
        id: u32,
    },
    /// Register a member
    AddMember {
        #[arg(long)]
        id: u32,
        #[arg(long)]
        name: String,
        #[arg(long)]
        email: String,
    },
    /// List all members
    ListMembers,
    /// Lend a book to a member
    Lend {
        /// ID of the book to lend
        #[arg(long)]
        book: u32,
        /// ID of the member borrowing it
        #[arg(long)]
        member: u32,
        /// Loan date as YYYY-MM-DD (defaults to today)
        #[arg(long)]
        date: Option<NaiveDate>,
    },
    /// List open loans that are past their due date
    Overdue {
        /// Date to check against as YYYY-MM-DD (defaults to today)
        #[arg(long)]
        date: Option<NaiveDate>,
    },
    /// Show the audit log: who changed what, and when, newest first
    Activity {
        /// How many changes to show
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Return a loaned book
    Return {
        /// ID of the loan
        #[arg(long)]
        loan: u32,
        /// Return date as YYYY-MM-DD (defaults to today)
        #[arg(long)]
        date: Option<NaiveDate>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use std::path::Path;

    /// The library command inside a parsed `Cli`; panics for the others.
    fn library(cli: Cli) -> Command {
        match cli.command {
            TopCommand::Library(command) => command,
            TopCommand::Serve { .. }
            | TopCommand::Mcp
            | TopCommand::Import { .. }
            | TopCommand::Export { .. }
            | TopCommand::User { .. }
            | TopCommand::Token { .. } => panic!("expected a library command"),
        }
    }

    #[test]
    fn parses_user_commands() {
        let cli = Cli::try_parse_from(["libris", "user", "add", "alice"]).unwrap();
        assert!(matches!(
            cli.command,
            TopCommand::User { command: UserCommand::Add { name, password_stdin: false } }
                if name == "alice"
        ));
        let cli =
            Cli::try_parse_from(["libris", "user", "add", "bob", "--password-stdin"]).unwrap();
        assert!(matches!(
            cli.command,
            TopCommand::User {
                command: UserCommand::Add {
                    password_stdin: true,
                    ..
                }
            }
        ));
        let cli = Cli::try_parse_from(["libris", "user", "remove", "bob"]).unwrap();
        assert!(matches!(
            cli.command,
            TopCommand::User { command: UserCommand::Remove { name } } if name == "bob"
        ));
        // A password is never a command-line argument.
        assert!(Cli::try_parse_from(["libris", "user", "add", "bob", "--password", "x"]).is_err());
    }

    #[test]
    fn parses_token_commands() {
        let cli = Cli::try_parse_from([
            "libris",
            "token",
            "create",
            "--user",
            "alice",
            "--name",
            "ci",
            "--read-only",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            TopCommand::Token { command: TokenCommand::Create { user, name, read_only: true } }
                if user == "alice" && name == "ci"
        ));
        let cli = Cli::try_parse_from(["libris", "token", "revoke", "--user", "a", "--name", "ci"])
            .unwrap();
        assert!(matches!(
            cli.command,
            TopCommand::Token {
                command: TokenCommand::Revoke { .. }
            }
        ));
    }

    #[test]
    fn parses_import_and_export() {
        let cli = Cli::try_parse_from(["libris", "import", "--from", "old"]).unwrap();
        assert!(matches!(cli.command, TopCommand::Import { from } if from == Path::new("old")));
        let cli = Cli::try_parse_from(["libris", "export", "--to", "backup"]).unwrap();
        assert!(matches!(cli.command, TopCommand::Export { to } if to == Path::new("backup")));
    }

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_add_book() {
        let cli = Cli::try_parse_from([
            "libris",
            "add-book",
            "--id",
            "1",
            "--title",
            "Dune",
            "--author",
            "Frank Herbert",
            "--year",
            "1965",
            "--pages",
            "412",
        ])
        .unwrap();
        assert!(matches!(
            library(cli),
            Command::AddBook {
                id: 1,
                year: 1965,
                pages: 412,
                ..
            }
        ));
    }

    #[test]
    fn parses_list_commands() {
        let cli = Cli::try_parse_from(["libris", "list-books"]).unwrap();
        assert!(matches!(library(cli), Command::ListBooks));
        let cli = Cli::try_parse_from(["libris", "list-members"]).unwrap();
        assert!(matches!(library(cli), Command::ListMembers));
    }

    #[test]
    fn parses_add_member() {
        let cli = Cli::try_parse_from([
            "libris",
            "add-member",
            "--id",
            "2",
            "--name",
            "Alice",
            "--email",
            "alice@example.com",
        ])
        .unwrap();
        assert!(matches!(library(cli), Command::AddMember { id: 2, .. }));
    }

    #[test]
    fn lend_date_is_optional() {
        let cli = Cli::try_parse_from(["libris", "lend", "--book", "1", "--member", "2"]).unwrap();
        assert!(matches!(
            library(cli),
            Command::Lend {
                book: 1,
                member: 2,
                date: None
            }
        ));
    }

    #[test]
    fn parses_lend_with_date() {
        let cli = Cli::try_parse_from([
            "libris",
            "lend",
            "--book",
            "1",
            "--member",
            "2",
            "--date",
            "2026-01-01",
        ])
        .unwrap();
        let expected = NaiveDate::from_ymd_opt(2026, 1, 1);
        assert!(matches!(library(cli), Command::Lend { date, .. } if date == expected));
    }

    #[test]
    fn parses_serve_with_default_and_custom_port() {
        let cli = Cli::try_parse_from(["libris", "serve"]).unwrap();
        assert!(
            matches!(cli.command, TopCommand::Serve { port: 3000, ref web_dir } if web_dir == &PathBuf::from("web/dist"))
        );
        let cli = Cli::try_parse_from(["libris", "serve", "--port", "8080"]).unwrap();
        assert!(matches!(cli.command, TopCommand::Serve { port: 8080, .. }));
    }

    #[test]
    fn parses_mcp() {
        let cli = Cli::try_parse_from(["libris", "mcp"]).unwrap();
        assert!(matches!(cli.command, TopCommand::Mcp));
        let cli = Cli::try_parse_from(["libris", "--data-dir", "x", "mcp"]).unwrap();
        assert_eq!(cli.data_dir, PathBuf::from("x"));
    }

    #[test]
    fn data_dir_defaults_to_data() {
        let cli = Cli::try_parse_from(["libris", "list-books"]).unwrap();
        assert_eq!(cli.data_dir, PathBuf::from("data"));
    }

    #[test]
    fn data_dir_can_be_set_before_or_after_the_command() {
        let before = Cli::try_parse_from(["libris", "--data-dir", "x", "list-books"]).unwrap();
        assert_eq!(before.data_dir, PathBuf::from("x"));
        let after = Cli::try_parse_from(["libris", "list-books", "--data-dir", "y"]).unwrap();
        assert_eq!(after.data_dir, PathBuf::from("y"));
    }

    #[test]
    fn parses_find_and_remove_book() {
        let cli = Cli::try_parse_from(["libris", "find-book", "--text", "dune"]).unwrap();
        assert!(matches!(library(cli), Command::FindBook { ref text } if text == "dune"));
        let cli = Cli::try_parse_from(["libris", "remove-book", "--id", "4"]).unwrap();
        assert!(matches!(library(cli), Command::RemoveBook { id: 4 }));
    }

    #[test]
    fn parses_book_state_commands() {
        let cli = Cli::try_parse_from(["libris", "mark-lost", "--id", "3"]).unwrap();
        assert!(matches!(library(cli), Command::MarkLost { id: 3 }));
        let cli = Cli::try_parse_from(["libris", "mark-damaged", "--id", "4"]).unwrap();
        assert!(matches!(library(cli), Command::MarkDamaged { id: 4 }));
        let cli = Cli::try_parse_from(["libris", "repair", "--id", "4"]).unwrap();
        assert!(matches!(library(cli), Command::Repair { id: 4 }));
    }

    #[test]
    fn parses_overdue() {
        let cli = Cli::try_parse_from(["libris", "overdue"]).unwrap();
        assert!(matches!(library(cli), Command::Overdue { date: None }));
    }

    #[test]
    fn parses_return() {
        let cli = Cli::try_parse_from(["libris", "return", "--loan", "3"]).unwrap();
        assert!(matches!(
            library(cli),
            Command::Return {
                loan: 3,
                date: None
            }
        ));
    }

    #[test]
    fn rejects_invalid_date() {
        for bad in ["01/01/2026", "2026-13-40", "tomorrow"] {
            let result = Cli::try_parse_from([
                "libris", "lend", "--book", "1", "--member", "2", "--date", bad,
            ]);
            assert!(result.is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn rejects_non_numeric_year() {
        let result = Cli::try_parse_from([
            "libris", "add-book", "--id", "1", "--title", "Dune", "--author", "A", "--year",
            "nineteen", "--pages", "1",
        ]);
        assert!(result.is_err());
    }

    #[test]
    fn rejects_missing_flag() {
        assert!(Cli::try_parse_from(["libris", "add-book", "--id", "1"]).is_err());
    }
}
