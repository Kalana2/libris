# Libris

A small library manager written in Rust, with a command-line interface and
an HTTP JSON API. Books, members and loans are stored as JSON files.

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
| `mark-lost`, `mark-damaged`, `repair` | Change a book's condition. A book on loan must be returned first; only a damaged book can be repaired. |
| `add-member`, `list-members` | Manage members |
| `lend`, `return` | Lend a book to a member and take it back (`--date YYYY-MM-DD` overrides today) |
| `overdue` | List open loans past their due date, most overdue first |
| `serve` | Start the HTTP API (see below) |

Run `cargo run -- --help` for the options of each command.

Data is saved in `./data` (`books.json`, `members.json`, `loans.json`).
Use `--data-dir <DIR>` to keep it somewhere else.

## HTTP API

```bash
cargo run -- serve              # http://127.0.0.1:3000
cargo run -- serve --port 8080
```

The server uses the same data directory as the CLI (`--data-dir`). It listens
on `127.0.0.1` only and has no authentication, so it is meant for your own
machine. Don't run the server and CLI commands against the same data
directory at the same time: each one rewrites the whole JSON files.

| Method and path | Body | Success |
|---|---|---|
| `GET /api/health` | | `200` |
| `GET /api/books` (`?q=text` to search) | | `200` list |
| `GET /api/books/{id}` | | `200` |
| `POST /api/books` | `{"id", "title", "author", "year", "pages"}` | `201` |
| `DELETE /api/books/{id}` | | `204` |
| `POST /api/books/{id}/lost`, `/damaged`, `/repair` | | `200` |
| `GET /api/members` | | `200` list |
| `POST /api/members` | `{"id", "name", "email"}` | `201` |
| `GET /api/loans` | | `200` list |
| `GET /api/loans/{id}` | | `200` |
| `GET /api/loans/overdue` (`?date=YYYY-MM-DD`) | | `200` list with `days_overdue` |
| `POST /api/loans` | `{"book_id", "member_id", "date"?}` | `201` |
| `POST /api/loans/{id}/return` | `{"date"?}` (send `{}` for today) | `200` |

Dates are `YYYY-MM-DD` and default to today. Unknown fields in a body are
rejected.

Example session:

```bash
curl -X POST localhost:3000/api/books -H 'content-type: application/json' \
  -d '{"id": 1, "title": "Dune", "author": "Frank Herbert", "year": 1965, "pages": 412}'
curl -X POST localhost:3000/api/members -H 'content-type: application/json' \
  -d '{"id": 1, "name": "Alice", "email": "alice@example.com"}'
curl -X POST localhost:3000/api/loans -H 'content-type: application/json' \
  -d '{"book_id": 1, "member_id": 1}'
curl localhost:3000/api/loans/overdue
```

### Errors

Every error has the same JSON shape, with a stable `error` code to check
and a readable `message`:

```json
{ "error": "book_not_found", "message": "book 99 not found" }
```

| Status | When |
|---|---|
| `400` | The body is not valid JSON, or a path or query value has the wrong type |
| `404` | The book, member or loan does not exist, or no endpoint matches the URL (`route_not_found`) |
| `409` | It breaks a rule: duplicate ID, book already borrowed or still on loan, loan already returned, book not damaged |
| `415` | The body was sent without `content-type: application/json` |
| `422` | Invalid data: missing or unknown field, empty name, bad email, zero pages, dates in the wrong order |
| `500` | Storage failed (details are only written to the server log) |

### Browser front ends

CORS allows a front-end dev server on `http://localhost:5173` (and
`127.0.0.1:5173`) to call the API. Other web pages are blocked by the
browser.

## Architecture

```
CLI (src/cli) ----.
                   +-> Service -> Repository (traits) -> Domain
HTTP (src/web) ---'                     ^
                          InMemory / Json implementations
```

| Layer | Responsibility |
|---|---|
| `domain/` | Entities (`Book`, `Member`, `Loan`), the `LibrisError` enum, and the rules that apply to one entity |
| `repository/` | Storage behind traits, with in-memory and JSON implementations |
| `service/` | `LibraryService`: use cases that involve several entities, such as lending a book |
| `cli/` | Argument parsing with `clap` and output formatting, with no business rules |
| `web/` | HTTP API with `axum`: routes, JSON request and response shapes, error-to-status mapping, with no business rules |

`cli/` and `web/` live in the binary. The library crate (`src/lib.rs`) does
not depend on either, or on `clap`, `axum` or `tokio`, so it can be reused,
for example by an MCP server.

## Development

```bash
cargo test                                  # unit, integration and doc tests
cargo clippy --all-targets -- -D warnings   # lint
cargo fmt --all                             # format
```

Commits follow [Conventional Commits](https://www.conventionalcommits.org/).
