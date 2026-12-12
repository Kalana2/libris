# Libris

A small library manager written in Rust, with a command-line interface, an
HTTP JSON API, a web UI and an MCP server for AI agents. Books, members and
loans are stored in an SQLite database.

It is also a learning project: a layered codebase that applies SOLID
principles, design patterns and Rust best practices.

## Quick start

```bash
cd web && npm install && npm run build && cd ..   # build the web UI once
cargo run -- serve                                 # then open http://127.0.0.1:3000
```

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
| `activity [--limit N]` | The audit log: who changed what, and when, newest first |
| `serve` | Start the HTTP API and the web UI (see below) |
| `mcp` | Serve the library to an AI agent over MCP (see below) |
| `import --from <DIR>`, `export --to <DIR>` | Move a library between JSON files and the database (see below) |
| `user add <NAME>`, `user list`, `user remove <NAME>` | Manage librarian accounts (see below) |
| `token create --user U --name N [--read-only]`, `token list`, `token revoke --user U --name N` | Manage API tokens for scripts and agents (see the HTTP API) |

Run `cargo run -- --help` for the options of each command.

Data is saved in `./data/libris.db`. Use `--data-dir <DIR>` to keep it
somewhere else.

### Storage

The library lives in one SQLite file. Every change that touches more than
one thing (lending a book updates the book *and* adds a loan) is a single
transaction: after a crash or a full disk, either all of it is saved or none
of it is.

Several Libris processes can use the same data directory at once: the CLI
while `serve` runs, the web UI and an AI agent over MCP side by side. Each
sees the others' changes immediately, and writes wait their turn, so nothing
is lost and the same book cannot be lent twice.

Before v1.4, the library was three JSON files. To move it into the database
(once, into an empty database):

```bash
libris --data-dir data import --from data
```

To write the database out as JSON files, for a backup or to read and diff
by hand (into a directory with no library yet):

```bash
libris --data-dir data export --to backup-2026-12-11
```

### The audit log

Every change (adding, lending, returning, marking lost or damaged,
repairing, removing) records who made it and when, in the same database
transaction as the change itself, so the log can never miss a change or
record one that did not happen. The actor is the signed-in librarian, a
librarian's API token (`alice (token "backup")`), `command line`, or `local
MCP agent`. Read it with `libris activity`, `GET /api/events`, the
`recent_activity` MCP tool, or the dashboard. `export` and `import` carry it
along (`events.json`).

### Librarian accounts

```bash
libris user add alice          # asks for the password twice, without showing it
libris user list
libris user remove alice
printf '%s\n' "$PASSWORD" | libris user add bob --password-stdin   # for scripts
```

Usernames are 3 to 32 characters (`a-z`, `0-9`, `.`, `_`, `-`, starting with a
letter) and are not case-sensitive. Passwords need at least 12 characters;
that is the only rule. Libris stores an Argon2id hash of each password, never
the password itself. A password is never accepted as a command-line argument,
because those end up in shell history and in the process list.

Accounts live in the same database as the library, but `import` and `export`
copy the library only.

## Web UI

A browser interface for everything the CLI does, in React and TypeScript
(`web/`), styled after the Figma design in light and dark:

- **Dashboard:** what needs attention first (overdue loans, loans due this
  week, each with Return), key numbers, and the collection by status.
- **Books:** a table with views (Available, On loan, Needs repair, Lost),
  search by title or author, the current borrower, multi-select with bulk
  actions, and a drawer per book with its loan history and actions.
- **Loans** and **Overdue:** open, overdue and returned loans; lend and return.
- **Members:** each member's open loans against their limit.
- **⌘K / Ctrl+K:** a command palette to jump anywhere, open any book, or start
  an action.
- **Recent activity:** the dashboard lists the latest changes and who made
  them, from the audit log.
- **Sign-in:** a librarian signs in with an account from `libris user add`;
  the sidebar shows who is signed in, with a sign-out button. A visitor who is
  not signed in (or whose 12-hour session ran out) lands on the sign-in page
  and returns to the page they wanted afterwards.

`libris serve` serves the built UI from `web/dist` at `/` (change it with
`--web-dir`). Without a build it serves the API only and says so. The UI only
calls the API: every rule (what can be lent, repaired or removed) is checked
by the Rust service, and the UI shows the server's message when it refuses.

To work on the UI with instant reload, run the API and the Vite dev server
side by side; `/api` is proxied to the Rust server:

```bash
cargo run -- serve              # API on :3000
cd web && npm run dev           # UI on http://localhost:5173
```

## HTTP API

```bash
cargo run -- serve              # API at http://127.0.0.1:3000/api
cargo run -- serve --port 8080
```

The server uses the same data directory as the CLI (`--data-dir`), and both
can run at the same time. It listens on `127.0.0.1` only.

### Signing in

Every library endpoint needs a signed-in librarian. Create an account with
`libris user add <name>`, then sign in:

```bash
curl -c cookies.txt -H 'content-type: application/json' \
  -d '{"username": "alice", "password": "your password"}' localhost:3000/api/login
curl -b cookies.txt localhost:3000/api/books     # the cookie signs the request in
curl -b cookies.txt -X POST localhost:3000/api/logout
```

`POST /api/login` answers with a session cookie (`HttpOnly`, `Secure`,
`SameSite=Strict`) that lasts 12 hours. The server keeps only a SHA-256 hash
of it, and signing out deletes the session, so a copied cookie stops working.
Without a valid session, library endpoints answer `401`
`{"error": "unauthenticated"}`. A wrong name or password is `401`
`invalid_credentials`, without saying which part was wrong.

### API tokens

Scripts and AI agents can't fill in a sign-in form, so they use an API
token instead. Every request carries it in an `Authorization` header:

```bash
TOKEN=$(libris token create --user alice --name backup-script)   # shown only once
curl -H "Authorization: Bearer $TOKEN" localhost:3000/api/books
libris token list                                         # names, never the tokens
libris token revoke --user alice --name backup-script     # stops working at once
```

Tokens start with `lbr_`, act as their user, and last until revoked. Libris
stores only a SHA-256 hash of each one. A `--read-only` token can read
everything but gets `403 token_read_only` for any change: give a program only
the access it needs. If a request has an `Authorization` header that is not a
valid token, it is refused even if it also carries a valid session cookie.

| Method and path | Body | Success |
|---|---|---|
| `GET /api/health` (no sign-in needed) | | `200` |
| `POST /api/login` (no sign-in needed) | `{"username", "password"}` | `200` + session cookie |
| `POST /api/logout` | | `204` |
| `GET /api/me` | | `200` `{"username"}`, or `401` |
| `GET /api/events` (`?limit=N`, default 20, at most 200) | | `200` the audit log, newest first: `{"at", "actor", "action", "subject"}` |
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

Example session (after signing in as above):

```bash
curl -b cookies.txt -X POST localhost:3000/api/books -H 'content-type: application/json' \
  -d '{"id": 1, "title": "Dune", "author": "Frank Herbert", "year": 1965, "pages": 412}'
curl -b cookies.txt -X POST localhost:3000/api/members -H 'content-type: application/json' \
  -d '{"id": 1, "name": "Alice", "email": "alice@example.com"}'
curl -b cookies.txt -X POST localhost:3000/api/loans -H 'content-type: application/json' \
  -d '{"book_id": 1, "member_id": 1}'
curl -b cookies.txt localhost:3000/api/loans/overdue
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

## MCP server (for AI agents)

`libris mcp` makes the library available to AI agents through the
[Model Context Protocol](https://modelcontextprotocol.io). The agent app starts
it as a child process and talks to it over stdin/stdout (the stdio transport),
so nothing listens on the network.

Add it to Claude Code (any MCP client works the same way):

```bash
cargo build
claude mcp add libris -- "$PWD/target/debug/libris" --data-dir "$PWD/data" mcp
claude mcp list            # libris: ... ✔ Connected
```

Then ask in plain language, for example *"What's overdue, and who should I
chase first?"* or *"Lend Dune to Alice."*

| Tool | What it does | Hints |
|---|---|---|
| `library_summary` | Counts: books by state, members, overdue loans | read-only |
| `search_books` | Find books by text and/or state; each comes with its borrower and due date | read-only |
| `get_book` | One book with its full loan history | read-only |
| `list_loans` | Open, overdue, returned or all loans, with titles, names and days late (`as_of` for another date) | read-only |
| `list_members` | Members with their open and overdue loans | read-only |
| `recent_activity` | The audit log: who changed what, and when | read-only |
| `add_book`, `add_member` | Add one (the next free ID if none is given) | write |
| `lend_book`, `return_loan` | Lend for 14 days; return | write |
| `mark_book_damaged`, `repair_book` | Change a book's condition | write |
| `mark_book_lost`, `remove_book` | Cannot be undone | write, **destructive** |

### Over HTTP

`libris serve` also serves the same tools at `/api/mcp` (MCP's streamable
HTTP transport), so an agent on another machine can use the library. It
needs an API token, like any other API client:

```bash
libris token create --user alice --name claude --read-only    # or without --read-only
claude mcp add --transport http libris http://127.0.0.1:3000/api/mcp \
  --header "Authorization: Bearer lbr_..."
```

A read-only token sees and can call only the five read-only tools; a full
token gets all thirteen. The endpoint is stateless (each request is a
complete MCP exchange answered with JSON), and it only accepts requests
addressed to `localhost` or `127.0.0.1` for now, which blocks DNS rebinding
attacks. Over stdio, `libris mcp` needs no token: whoever can run it already
has the database file.

Every tool calls the same `LibraryService` as the CLI and the web UI, so the
same rules apply and a refusal comes back with the same message (for example
*"book 1 is still on loan"*), which the model reads and can act on. The hints
let agent apps decide what needs your confirmation; destructive tools also ask
the model to confirm with you first.

## Architecture

```
Web UI (web/) --HTTP--> HTTP API (src/web) --.
                        CLI (src/cli) -------+-> Service -> Store (traits) -> Domain
AI agent ----stdio----> MCP (src/mcp) -------'                 ^
                                  InMemoryStore / JsonStore / SqliteStore
```

| Layer | Responsibility |
|---|---|
| `domain/` | Entities (`Book`, `Member`, `Loan`), the `LibrisError` enum, and the rules that apply to one entity |
| `repository/` | Storage behind traits, combined in a `Store` with transactions (all-or-nothing writes), with in-memory, JSON and SQLite implementations that pass one shared contract test suite |
| `service/` | `LibraryService`: use cases that involve several entities, such as lending a book |
| `cli/` | Argument parsing with `clap` and output formatting, with no business rules |
| `src/web/` | HTTP API with `axum`: routes, JSON request and response shapes, error-to-status mapping, serving the built UI, with no business rules |
| `src/mcp/` | MCP server with `rmcp`: tools with JSON schemas from `schemars`, results shaped for a language model, effect hints, with no business rules |
| `web/` (front end) | React + TypeScript UI built with Vite and Tailwind; talks only to the HTTP API |

`src/cli/`, `src/web/` and `src/mcp/` live in the binary. The library crate
(`src/lib.rs`) does not depend on any of them, or on `clap`, `axum`, `tokio` or
`rmcp`, so it can be reused by yet another front door.

## Development

```bash
cargo test                                  # unit, integration and doc tests
cargo clippy --all-targets -- -D warnings   # lint
cargo fmt --all                             # format

cd web
npm run check                               # tsc + oxlint + prettier + vitest
npm run format                              # format the front end
npm run build                               # production build into web/dist
```

The pre-commit hooks run the Rust checks for Rust changes and `npm run check`
for changes under `web/`. GitHub Actions (`.github/workflows/ci.yml`) runs
all of them again, on a clean machine, for every pull request and every push
to `master`.

Commits follow [Conventional Commits](https://www.conventionalcommits.org/).
