# Libris

A small command-line library manager written in Rust. Books, members and
loans are stored as JSON files.

It is also a learning project: a layered codebase that applies SOLID
principles, design patterns and Rust best practices.

## Usage

```bash
cargo run -- add-book --id 1 --title Dune --author "Frank Herbert" --year 1965 --pages 412
cargo run -- add-member --id 1 --name Alice --email alice@example.com
cargo run -- lend --book 1 --member 1
cargo run -- overdue
cargo run -- return --loan 1
```

| Command | What it does |
|---|---|
| `add-book`, `list-books`, `find-book`, `remove-book` | Manage books. `find-book` matches title or author, ignoring case. A book on loan cannot be removed. |
| `add-member`, `list-members` | Manage members |
| `lend`, `return` | Lend a book to a member and take it back (`--date YYYY-MM-DD` overrides today) |
| `overdue` | List open loans past their due date, most overdue first |

Run `cargo run -- --help` for the options of each command.

Data is saved in `./data` (`books.json`, `members.json`, `loans.json`).
Use `--data-dir <DIR>` to keep it somewhere else.

## Architecture

```
CLI (src/cli, main.rs) -> Service -> Repository (traits) -> Domain
                                          ^
                            InMemory / Json implementations
```

| Layer | Responsibility |
|---|---|
| `domain/` | Entities (`Book`, `Member`, `Loan`), the `LibrisError` enum, and the rules that apply to one entity |
| `repository/` | Storage behind traits, with in-memory and JSON implementations |
| `service/` | `LibraryService`: use cases that involve several entities, such as lending a book |
| `cli/` | Argument parsing with `clap` and output formatting, with no business rules |

The library crate (`src/lib.rs`) has no dependency on the CLI, so it can be
reused, for example by a server.

## Development

```bash
cargo test                                  # unit, integration and doc tests
cargo clippy --all-targets -- -D warnings   # lint
cargo fmt --all                             # format
```

Commits follow [Conventional Commits](https://www.conventionalcommits.org/).
