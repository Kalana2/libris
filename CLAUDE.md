# CLAUDE.md — Libris

Technical guide for working on **Libris** with Claude Code. Read this before making changes.

---

## 1. Project overview

**Libris** is a command-line library management system written in Rust. It's a learning project: the goal is to learn Rust from scratch by building a well-structured codebase that applies **SOLID principles**, **design patterns** and **Rust best practices**.

- **Owner:** Kala (GitHub: `Kalana2`)
- **Background:** comfortable with Python and C/C++, new to Rust
- **Version target:** v1 (released as `v1.0.0`) is a CLI app with JSON file persistence. v1.1 adds an HTTP JSON API (`libris serve`). v1.2 adds a web UI (React + TypeScript in `web/`), served by `libris serve`. v1.3 adds an MCP server (`libris mcp`, stdio) so AI agents can use the library; v1.4 moves storage to SQLite (transactions, several processes at once). HTTP for MCP comes later, together with authentication.
- **MCP:** `libris mcp` (Lessons 27–30) is the MCP server from the wider learning plan. Keep the domain and service layers independent of every front door (CLI, web, MCP) so they stay reusable.

### v1 features

- Add, list, find and remove books
- Register and list members
- Lend a book to a member and return it
- Mark books as lost or damaged and repair them
- List overdue loans
- Save to and load from a JSON file (an SQLite database since v1.4; JSON stays for import and export)

---

## 2. How to work with me (teaching mode)

This is a **learning** repo. Follow these rules:

1. **Small lessons.** One concept per change. Don't implement several features at once.
2. **Explain the why.** For every new Rust concept (ownership, traits, lifetimes, `Result`, and so on), add a short explanation in chat that compares it with Python or C/C++ where that helps.
3. **Show code, let me type it.** By default, show the code in chat and let me type it. Only edit files directly when I ask ("write it", "apply it", "give me the code").
4. **Mark changes.** When showing an updated file, mark changed lines with `// NEW` or `// CHANGED`.
5. **End each lesson with an exercise** and the suggested commit message.
6. **Review mode.** When I paste code, review it for correctness, idiomatic Rust, clippy issues and design. Be direct about problems.
7. **Never commit for me** unless I ask. Never use `--no-verify`.

---

## 3. Tech stack and tooling

| Tool | Purpose |
|---|---|
| Rust (stable, edition 2024) | Language |
| Cargo | Build, run, test |
| `rustfmt` | Formatting |
| `clippy` | Linting (warnings are errors) |
| `pre-commit` | Runs fmt, clippy and tests before every commit |
| GitHub Actions (`.github/workflows/ci.yml`) | Runs the pre-commit hooks (by id, so `.pre-commit-config.yaml` is the single list of checks) plus the web build, on a clean machine, for every pull request and push to `master` |
| git | Version control with Conventional Commits |
| Node 22 + npm | Front end tooling (`web/`) |
| React 19 + TypeScript (strict) + Vite | Web UI |
| Tailwind CSS | Styling, with the Figma v2 tokens as CSS variables (`web/src/index.css`) |
| TanStack Query, React Router, cmdk, lucide-react | Server data, pages, ⌘K palette, icons |
| `rmcp` + `schemars` | MCP server (official Rust SDK) and JSON schemas for tool inputs and outputs |
| `rusqlite` (`bundled`, `chrono`) | SQLite storage, with SQLite compiled in (no system library needed) |
| `argon2`, `rpassword` | Password hashing (Argon2id), and reading a password from the terminal without echo |
| `sha2`, `getrandom` | Session tokens: 32 random bytes from the OS, stored only as a SHA-256 hash |
| oxlint, Prettier, Vitest + Testing Library | Lint, format, tests for `web/` |

### Commands

```bash
cargo run                     # build and run
cargo test                    # run all tests
cargo fmt --all               # format
cargo clippy --all-targets -- -D warnings   # lint (same as the hook)
pre-commit run --all-files    # run all hooks without committing

cd web
npm run dev                   # UI with reload on :5173 (needs `cargo run -- serve` for /api)
npm run check                 # tsc + oxlint + prettier --check + vitest (same as the hook)
npm run format                # format the front end
npm run build                 # production build into web/dist, served by `libris serve`
```

### Pre-commit config (`.pre-commit-config.yaml`)

```yaml
repos:
  - repo: local
    hooks:
      - id: cargo-fmt
        name: cargo fmt
        entry: cargo fmt --all
        language: system
        types: [rust]
        pass_filenames: false
      - id: cargo-clippy
        name: cargo clippy
        entry: cargo clippy --all-targets -- -D warnings
        language: system
        types: [rust]
        pass_filenames: false
      - id: cargo-test
        name: cargo test
        entry: cargo test
        language: system
        types: [rust]
        pass_filenames: false
```

A `web-check` hook runs `npm --prefix web run check` for changes under `web/`.

`cargo fmt` **auto-formats** instead of only checking. If it changes files, the commit stops, and you run `git add .` and commit again.

---

## 4. Architecture

Layered architecture. Dependencies point **inward only**:

```
CLI (cli/), HTTP (web/) or MCP (mcp/)  →  Service  →  Store (traits)  →  Domain
                                               ↑
                     InMemoryStore / JsonStore / SqliteStore (implementations)
```

| Layer | Responsibility | Must NOT |
|---|---|---|
| `domain/` | Entities, value types, business rules on a single entity | Do I/O, print, know about storage or the CLI |
| `error.rs` | One `LibrisError` enum for the whole app | — |
| `repository/` | Storage behind traits (`BookRepository`, and so on, combined with transactions in `Store`) | Contain business rules |
| `service/` | Use cases that coordinate several entities ("lend book X to member Y") | Print or parse CLI input |
| `main.rs` / `cli/` | Parse commands, call services, print results | Contain business rules |
| `src/web/` | HTTP routes, JSON request/response shapes (DTOs), mapping `LibrisError` to status codes, serving the built UI | Contain business rules; be used by `lib.rs` |
| `src/mcp/` | MCP tools (stdio, and HTTP at `/api/mcp`): argument types, results shaped for a model (`views.rs`), effect hints, read-only filtering | Contain business rules; print to stdout (it is the protocol channel over stdio) |
| `web/` (front end) | Pages and components that call the HTTP API; derived display data in `web/src/lib/` | Contain business rules: hide impossible actions as a convenience, but let the server decide and show its message |

### Principles in use

- **Single Responsibility:** one job per module and type.
- **Open/Closed:** add a new storage backend by implementing a trait, not by editing the service.
- **Liskov Substitution:** any `Store` implementation must behave the same way from the service's point of view, including rollback on a failed transaction.
- **Interface Segregation:** small, focused traits (one per entity) instead of one huge storage trait.
- **Dependency Inversion:** the service depends on the `Store` **trait**, injected through a generic (`LibraryService<S: Store>`).

### Patterns

| Pattern | Where |
|---|---|
| Newtype | `BookId(u32)`, `MemberId(u32)`, `LoanId(u32)` |
| Encapsulation (private fields + getters) | All entities |
| State via enum | `BookStatus` |
| Repository | `repository/` |
| Builder | `Book::builder()` (planned) |
| Dependency injection via generics | `LibraryService` |
| Unit of Work | `Store::transaction`: every write use case, which also records its audit event in the same transaction |
| Result-based error handling | Everywhere; no panics in non-test code |

---

## 5. Directory structure

### Current

```
libris/
├── .pre-commit-config.yaml
├── Cargo.toml
├── CLAUDE.md
├── README.md
├── src/
│   ├── main.rs                # composition root: opens data/libris.db, runs one command; import/export
│   ├── lib.rs                 # exposes the modules so tests/ and other crates can use them
│   ├── domain/
│   │   ├── mod.rs
│   │   ├── book.rs            # BookId, BookStatus, Book, BookBuilder
│   │   ├── member.rs          # MemberId, Member
│   │   ├── loan.rs            # LoanId, Loan
│   │   ├── event.rs           # Actor, Origin (who + when), Action, Event: the audit log
│   │   ├── user.rs            # Username, User (Debug hides the password hash)
│   │   ├── session.rs         # Session: token hash, user, expiry
│   │   ├── token.rs           # ApiToken: token hash, user, name, read-only
│   │   └── error.rs           # LibrisError (re-exported as libris::LibrisError)
│   ├── repository/
│   │   ├── mod.rs             # BookRepository, MemberRepository, LoanRepository, Store
│   │   ├── records.rs         # stored shapes of the entities, shared by JSON and SQLite
│   │   ├── in_memory.rs       # InMemoryStore
│   │   ├── json.rs            # JsonStore
│   │   ├── sqlite.rs          # SqliteStore, the schema and its migrations
│   │   ├── transfer.rs        # copy_all: a whole library from one store to another
│   │   └── contract.rs        # tests every Store must pass, run against each store
│   ├── service/
│   │   ├── mod.rs
│   │   ├── library.rs         # LibraryService
│   │   └── accounts.rs        # AccountService: accounts, password hashing, sessions, API tokens
│   ├── cli/
│   │   ├── mod.rs             # clap definitions (Cli, TopCommand, Command)
│   │   └── commands.rs        # execute(): runs a command and returns the text
│   ├── mcp/                   # MCP server (rmcp, stdio and HTTP), in the binary only
│   │   ├── mod.rs             # LibrisServer, the tools, serve() (stdio), http_service() (/api/mcp)
│   │   └── views.rs           # tool results shaped for a model (JsonSchema)
│   └── web/                   # HTTP API (axum), in the binary only
│       ├── mod.rs             # serve(), router() (/api + the built UI), AppState, CORS
│       ├── auth.rs            # login/logout/me, session cookie, bearer tokens, require_auth middleware
│       ├── handlers.rs        # one async fn per endpoint
│       ├── dto.rs             # JSON response shapes
│       ├── error.rs           # ApiError: LibrisError -> status + JSON body
│       └── extract.rs         # AppJson / AppPath / AppQuery extractors
├── tests/
│   ├── library_flow.rs        # integration test through the public API
│   ├── persistence.rs         # data survives restarts (JSON and SQLite)
│   └── processes.rs           # several real libris processes on one database
└── web/                       # the web UI (React + TypeScript, Vite)
    ├── package.json           # scripts: dev, build, check, format
    └── src/
        ├── queryClient.ts     # the one QueryClient: a 401 anywhere marks the browser signed out
        ├── api/               # typed fetch client (ApiError) and types mirroring dto.rs
        ├── hooks/             # TanStack Query reads, mutations, theme, toasts, overlays
        ├── lib/               # pure helpers (views, loan state, dates, safe sign-in redirects, activity)
        ├── components/        # AppShell, Sidebar, RequireSignIn, tables, drawer, dialogs, ⌘K palette
        ├── pages/             # Login, Dashboard, Books, Loans/Overdue, Members
        └── test/              # test setup, renderApp() and a fake API (mockApi)
```

### Target (v1)

```
libris/
├── .pre-commit-config.yaml
├── Cargo.toml
├── CLAUDE.md
├── README.md
├── src/
│   ├── main.rs
│   ├── lib.rs                 # exposes modules so tests/ can use them
│   ├── error.rs               # LibrisError
│   ├── domain/
│   │   ├── mod.rs
│   │   ├── book.rs
│   │   ├── member.rs
│   │   └── loan.rs
│   ├── repository/
│   │   ├── mod.rs             # traits
│   │   ├── in_memory.rs
│   │   └── json.rs
│   ├── service/
│   │   ├── mod.rs
│   │   ├── library.rs         # LibraryService
│   │   └── accounts.rs        # AccountService: accounts, password hashing, sessions, API tokens
│   └── cli/
│       ├── mod.rs
│       └── commands.rs
└── tests/
    └── library_flow.rs        # integration tests
```

---

## 6. Domain model

### `BookId`

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BookId(pub u32);
```

A newtype, so a `BookId` can't be passed where a `MemberId` is expected.

### `BookStatus`

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookStatus {
    Available,
    Borrowed,
    Lost,
    Damaged, // Lesson 3 exercise
}
```

It implements `Display` and prints the variant name.

### `Book`

| Field | Type | Notes |
|---|---|---|
| `id` | `BookId` | |
| `title` | `String` | |
| `author` | `String` | |
| `year` | `u16` | |
| `pages` | `u16` | |
| `status` | `BookStatus` | Always `Available` on creation |

All fields are **private**. Read access is through getters: `id()`, `title() -> &str`, `author() -> &str`, `year()`, `pages()`, `status()`, `is_available()`.

**Constructor:** `Book::new(id, title: impl Into<String>, author: impl Into<String>, year, pages)`

**Display:** `[7] Dune by Frank Herbert (1965, 412 pages)`

### Book state rules

Status can only change through these methods:

| Method | From | To | Error otherwise |
|---|---|---|---|
| `lend()` | Available | Borrowed | Borrowed: `"book is already borrowed"` · Lost: `"book is lost"` · Damaged: `"book is damaged"` |
| `return_book()` | Borrowed | Available | Available: `"book is not borrowed"` · Lost: `"book is lost"` · Damaged: `"book is damaged"` |
| `mark_lost()` | any | Lost | — |
| `mark_damaged()` | any | Damaged | — |
| `repair()` | Damaged | Available | any other status is an error |

Errors are `Result<(), LibrisError>` (see `domain/error.rs`).

The method is called `lend`, not `borrow`, to avoid clashing with the standard `Borrow` trait.

### Planned entities

- **`Member`**: `MemberId`, name, email, plus a borrowing limit.
- **`Loan`**: `LoanId`, `BookId`, `MemberId`, loan date, due date, optional return date. `is_overdue(today)`.

---

## 7. Coding conventions

- **Formatting and linting:** code must pass `cargo fmt` and `cargo clippy --all-targets -- -D warnings`.
- **No `unwrap()` or `expect()`** outside tests. Return `Result` and propagate errors with `?`.
- **Private fields by default.** Expose getters. Add setters only when a business rule allows the change.
- **Borrow, don't clone.** Getters return `&str` or `&T` instead of cloning. Clone only when ownership is truly needed.
- **Accept flexible input:** use `impl Into<String>` for owned string parameters.
- **Choose the smallest type that fits** (`u16` for year and pages).
- **Derive what's useful:** `Debug` on everything, `Clone`, `Copy`, `PartialEq`, `Eq`, `Hash` on small value types.
- **`Display` for user output, `Debug` for developers.**
- **Exhaustive `match`:** avoid `_ =>` wildcards on domain enums, so adding a variant forces every case to be handled.
- **Docs:** `///` doc comments on public types and non-obvious functions.
- **Naming:** `snake_case` for functions and modules, `PascalCase` for types, method names as verbs (`lend`, `mark_lost`).

### Known gotcha: dead code fails the build

Clippy runs with `-D warnings`. In a binary crate, an unused `pub fn` or an enum variant that's never constructed triggers `dead_code` and **blocks the commit**. Since Lesson 10, the code lives in a library crate (`src/lib.rs`), where `pub` items are part of the API and are never reported as dead. Only private items that are never used still fail the build.

---

## 8. Testing

- **Unit tests** go in a `#[cfg(test)] mod tests` block at the bottom of each file.
- Use a small fixture helper (for example `fn dune() -> Book`) to avoid repeating setup.
- Test the **happy path and every error branch** of each state transition.
- **Integration tests** (in `tests/`) arrive once `lib.rs` exists and cover full flows: add a book, register a member, lend, return, check overdue loans.
- Tests run on every commit through pre-commit.

---

## 9. Git conventions

[Conventional Commits](https://www.conventionalcommits.org/):

```
<type>(<scope>): <summary>
```

| Type | Use |
|---|---|
| `feat` | new feature |
| `fix` | bug fix |
| `refactor` | code change with no behaviour change |
| `test` | tests only |
| `docs` | documentation |
| `chore` | tooling, config |

Scopes: `domain`, `repo`, `service`, `cli`, `error`, `tooling`, `web` (the front end in `web/`), `auth` (accounts and sign-in).

Examples:

```
chore: initial project with pre-commit hooks
feat(domain): add Book entity with BookId newtype
feat(domain): add BookStatus with lend/return rules
```

### Branches and pull requests

`master` always holds released, working code. Nobody commits to it directly.

1. Start every piece of work on a branch from an up-to-date `master`: `git switch master && git pull && git switch -c <type>/<topic>`. Branch types match the commit types: `feat/http-api`, `fix/overdue-count`, `docs/readme`.
2. Commit in small steps, one Conventional Commit per lesson or logical change, with the pre-commit hooks passing.
3. Push the branch (`git push -u origin <branch>`) and open a pull request into `master` (`gh pr create`). The PR description says what changed, why, and how it was tested.
4. Merge only through the PR, after review **and green CI checks**, then delete the branch. Use a merge commit so each lesson's commit stays visible in history.
5. Never rewrite history that has been pushed (no force-push to `master`). Release by tagging `master` (`git tag -a vX.Y.Z`).

---

## 10. Roadmap (lessons)

| # | Lesson | Concepts | Status |
|---|---|---|---|
| 1 | Project setup and tooling | cargo, git, pre-commit, fmt, clippy | ✅ Done |
| 2 | `Book` struct | modules, structs, private fields, getters, newtype, `Display`, unit tests | ✅ Done |
| 3 | `BookStatus` | `enum`, exhaustive `match`, `&mut self`, `Result`, `if let`, `matches!` | ✅ Done |
| 4 | `Member` + `MemberId` | reusing patterns, validation in constructors | ✅ Done |
| 5 | `Loan` | dates (`chrono`), `Option`, `is_overdue` | ✅ Done |
| 6 | `LibrisError` | custom error enum, `thiserror`, `?` operator | ✅ Done |
| 7 | Repository traits + in-memory implementation | traits, `HashMap`, Interface Segregation | ✅ Done |
| 8 | `LibraryService` | generics, trait bounds, dependency injection | ✅ Done |
| 9 | Builder for `Book` | Builder pattern, method chaining | ✅ Done |
| 10 | `lib.rs` + integration tests | crate layout, `tests/` folder | ✅ Done |
| 11 | CLI | `clap` derive, subcommands | ✅ Done |
| 12 | JSON persistence | `serde`, file I/O, a second repository implementation | ✅ Done |
| 13 | Overdue report + v1 polish | iterators, `filter`/`map`, README, tag `v1.0.0` | ✅ Done |
| 14 | `serve` + first route | `async`/`.await`, tokio runtime, axum `Router` | ✅ Done |
| 15 | Shared state + read endpoints | `Arc<Mutex<..>>`, extractors, DTOs with `Serialize` | ✅ Done |
| 16 | Errors as HTTP responses | orphan rule, newtype + `IntoResponse`, status codes | ✅ Done |
| 17 | Write endpoints | `Deserialize`, `deny_unknown_fields`, custom extractor | ✅ Done |
| 18 | Lost / damaged / repair | closures (`impl FnOnce`), rules spanning entities | ✅ Done |
| 19 | CORS + API docs | `tower-http` layers, consistent JSON errors, README | ✅ Done |
| 20 | Front end scaffold + tokens | Vite, React, TypeScript types vs Rust types, Tailwind tokens, JSX | ✅ Done |
| 21 | API client + app shell | `fetch`, `Promise` vs futures, `ApiError`, TanStack Query, routing | ✅ Done |
| 22 | Books page | derived data, `useMemo`, debouncing, state in the URL | ✅ Done |
| 23 | Book drawer + actions | mutations, cache invalidation, forms, focus management | ✅ Done |
| 24 | Loans, Members, Dashboard | shared table parts, lend/return, pure rendering | ✅ Done |
| 25 | ⌘K palette + bulk actions | context, cmdk, multi-select, partial failures | ✅ Done |
| 26 | One binary | nested routers, static files with an `index.html` fallback | ✅ Done |
| 27 | `libris mcp` over stdio | MCP, JSON-RPC, stdio, procedural macros, `schemars` | ✅ Done |
| 28 | Read-only MCP tools | tools shaped for a model, structured output, tool errors | ✅ Done |
| 29 | Write tools with effect hints | annotations, destructive vs reversible, closures | ✅ Done |
| 30 | Connect a real agent | `claude mcp add`, release v1.3.0 | ✅ Done |
| 31 | Owned values | repositories and service return `Book`, not `&Book` | ✅ Done |
| 32 | Unit of Work | `Store` trait, transactions, rollback, failure injection | ✅ Done |
| 33 | `SqliteStore` | `rusqlite`, schema and migrations, contract tests | ✅ Done |
| 34 | Switch to SQLite | import/export, WAL + `busy_timeout`, multi-process tests, release v1.4.0 | ✅ Done |
| 35 | Librarian accounts | migration 2, Argon2id hashing, salts, timing, `user` CLI | ✅ Done |
| 36 | Sessions + login API | cookies, `SameSite`, hashed session tokens, axum middleware | ✅ Done |
| 37 | Web UI login | auth state on the client, redirect on 401 | ✅ Done |
| 38 | API tokens | bearer tokens, revocation, least privilege | ✅ Done |
| 39 | MCP over HTTP | streamable HTTP transport behind token auth | ✅ Done |
| 40 | Audit log | who did what, written in the same transaction; identity threaded through every layer | ✅ Done |

Update the **Status** column as lessons are completed.

---

## 11. Definition of done (per lesson)

- [ ] Code compiles with no warnings
- [ ] `cargo fmt` and `cargo clippy -- -D warnings` pass
- [ ] New behaviour has unit tests, including error branches
- [ ] Every new public item is used (no dead code)
- [ ] Committed with a Conventional Commit message
- [ ] Roadmap status updated in this file
