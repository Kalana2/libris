//! The MCP server: Libris as a set of tools an AI agent can call.
//!
//! Like `cli` and `web`, this is a thin delivery layer over `LibraryService`.
//! It speaks the Model Context Protocol over stdio: the agent app starts
//! `libris mcp` as a child process and exchanges JSON-RPC messages with it on
//! stdin and stdout.
//!
//! Because stdout *is* the protocol channel, nothing in this module may print
//! to it. Diagnostics go to stderr, which agent apps show in their logs.
//!
//! The same tools are also served over HTTP at `/api/mcp` (Lesson 39), behind
//! the API's sign-in: see `http_service`.

mod views;

use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::http::request::Parts;
use chrono::NaiveDate;
use libris::domain::book::{Book, BookId, BookStatus};
use libris::domain::event::{Actor, Origin};
use libris::domain::loan::LoanId;
use libris::domain::member::{Member, MemberId};
use libris::repository::Store;
use libris::service::library::LibraryService;
use rmcp::handler::server::common::reject_cursor;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::tool::ToolCallContext;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, Extensions, Implementation, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{
    ErrorData, Json, RoleServer, ServerHandler, ServiceExt, tool, tool_handler, tool_router,
};
use schemars::JsonSchema;
use serde::Deserialize;

use views::{
    ActivityList, ActivityView, BookDetails, BookList, BookView, Borrower, LibrarySummary,
    LoanList, LoanStatus, LoanView, MemberList, MemberView, RemovedBook, Status,
};

/// What an agent is told about this server when it connects.
const INSTRUCTIONS: &str = "Libris manages a small library: books, members and loans. \
Start with library_summary for an overview. Use search_books to find books (by text and/or \
status), get_book for one book's details and loan history, list_loans for who has what and \
what is overdue, list_members for borrowers, and recent_activity for who changed what and \
when. IDs in results can be passed to other tools. \
To change the library use add_book, add_member, lend_book, return_loan, mark_book_damaged, \
repair_book, mark_book_lost and remove_book; the library enforces its own rules and explains \
any refusal. Marking a book lost and removing a book cannot be undone: confirm with the user \
first.";

/// Most results a list tool returns when the caller doesn't say.
const DEFAULT_LIMIT: usize = 25;
/// Most results a list tool ever returns, to protect the model's context.
const MAX_LIMIT: usize = 100;

/// The MCP server. It is cloned for every connection by the SDK, so the
/// library itself sits behind `Arc<Mutex<..>>`, as in the web server.
#[derive(Clone)]
pub struct LibrisServer<S>
where
    S: Store,
{
    service: Arc<Mutex<LibraryService<S>>>,
    /// Read by the code `#[tool_handler]` generates, not by our own code.
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

/// Arguments of `search_books`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SearchBooks {
    /// Text to look for in titles and authors, ignoring case. Leave out to
    /// match every book.
    #[serde(default)]
    pub query: Option<String>,
    /// Only books in this state.
    #[serde(default)]
    pub status: Option<Status>,
    /// Return at most this many books (default 25, at most 100).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// Arguments of `get_book`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetBook {
    /// The book's ID, as returned by `search_books`.
    pub book_id: u32,
}

/// Which loans `list_loans` returns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LoanFilter {
    /// Not returned yet (includes overdue ones). The default.
    #[default]
    Open,
    /// Not returned and past the due date.
    Overdue,
    /// Already returned.
    Returned,
    /// Every loan.
    All,
}

/// Arguments of `list_loans`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ListLoans {
    /// Which loans to list. Default: open.
    #[serde(default)]
    pub which: LoanFilter,
    /// Judge "overdue" as of this date (YYYY-MM-DD) instead of today, for
    /// questions like "what will be overdue next Monday?".
    #[serde(default)]
    pub as_of: Option<NaiveDate>,
    /// Return at most this many loans (default 25, at most 100).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// Arguments of `recent_activity`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct RecentActivity {
    /// Return at most this many changes (default 25, at most 100).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// Arguments of `add_book`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddBook {
    /// A new, unused book ID. Leave out to use the next free one.
    #[serde(default)]
    pub id: Option<u32>,
    pub title: String,
    pub author: String,
    /// Year of publication.
    pub year: u16,
    /// Number of pages, at least 1.
    pub pages: u16,
}

/// Arguments of `add_member`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddMember {
    /// A new, unused member ID. Leave out to use the next free one.
    #[serde(default)]
    pub id: Option<u32>,
    pub name: String,
    pub email: String,
}

/// Arguments of `lend_book`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct LendBook {
    pub book_id: u32,
    pub member_id: u32,
    /// The loan date (YYYY-MM-DD). Leave out for today. The book is due 14
    /// days later.
    #[serde(default)]
    pub date: Option<NaiveDate>,
}

/// Arguments of `return_loan`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReturnLoan {
    /// The loan's ID (from `list_loans` or a book's `borrower.loan_id`).
    pub loan_id: u32,
    /// The return date (YYYY-MM-DD). Leave out for today.
    #[serde(default)]
    pub date: Option<NaiveDate>,
}

/// Arguments of the tools that act on one book.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct BookRef {
    pub book_id: u32,
}

/// One past the highest ID in use: the default ID for something new.
fn next_id(ids: impl Iterator<Item = u32>) -> u32 {
    ids.max().map_or(1, |max| max.saturating_add(1))
}

/// The requested list size, defaulted and capped.
fn clamp_limit(limit: Option<usize>) -> usize {
    limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}

/// Today, read from the clock at the edge, as in the CLI and web handlers.
fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

impl<S> LibrisServer<S>
where
    S: Store + Send + 'static,
{
    pub fn new(service: LibraryService<S>) -> Self {
        Self::shared(Arc::new(Mutex::new(service)))
    }

    /// A server over a library that others use too: over HTTP, the MCP
    /// tools and the web API share one service, as one process.
    pub fn shared(service: Arc<Mutex<LibraryService<S>>>) -> Self {
        Self {
            service,
            tool_router: Self::tool_router(),
        }
    }

    /// Locks the library. As in the web server, a poisoned lock is recovered:
    /// Libris code does not panic, and every write replaces a whole value.
    fn lock(&self) -> MutexGuard<'_, LibraryService<S>> {
        self.service.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs one change on a book through the service, then returns the book
    /// as it is now. Shared by the damaged, repair and lost tools.
    fn change_book(
        &self,
        book_id: u32,
        change: impl FnOnce(&mut LibraryService<S>, BookId) -> Result<(), libris::LibrisError>,
    ) -> Result<Json<BookView>, String> {
        let mut service = self.lock();
        let id = BookId(book_id);
        change(&mut service, id).map_err(|e| e.to_string())?;
        let book = service.get_book(id).map_err(|e| e.to_string())?;
        Ok(Json(book_view(&service, &book)?))
    }
}

/// Every loan as a `LoanView` (with book title, member name and lateness as
/// of `as_of`), so tools never make the agent join lists itself.
///
/// A storage failure comes back as a tool error (`Err(String)`), like any
/// other refusal, so the agent sees why instead of an empty list.
fn loan_views<S>(service: &LibraryService<S>, as_of: NaiveDate) -> Result<Vec<LoanView>, String>
where
    S: Store,
{
    // "Overdue" is the service's rule: ask it, don't recompute it here.
    let late: HashMap<u32, i64> = service
        .overdue_loans(as_of)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(loan, days)| (loan.id().0, days))
        .collect();
    let titles: HashMap<u32, String> = service
        .list_books()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|b| (b.id().0, b.title().to_string()))
        .collect();
    let names: HashMap<u32, String> = service
        .list_members()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|m| (m.id().0, m.name().to_string()))
        .collect();
    let loans = service.loans().map_err(|e| e.to_string())?;
    Ok(loans
        .into_iter()
        .map(|loan| {
            let title = titles
                .get(&loan.book_id().0)
                .cloned()
                .unwrap_or_else(|| format!("(removed book #{})", loan.book_id().0));
            let name = names
                .get(&loan.member_id().0)
                .cloned()
                .unwrap_or_else(|| format!("(member #{})", loan.member_id().0));
            LoanView::new(&loan, title, name, late.get(&loan.id().0).copied())
        })
        .collect())
}

/// One book as the model sees it, with its current borrower if any.
fn book_view<S>(service: &LibraryService<S>, book: &Book) -> Result<BookView, String>
where
    S: Store,
{
    let borrower = borrowers(&loan_views(service, today())?).remove(&book.id().0);
    Ok(BookView::new(book, borrower))
}

/// One loan as the model sees it.
fn loan_view<S>(service: &LibraryService<S>, id: LoanId) -> Result<LoanView, String>
where
    S: Store,
{
    loan_views(service, today())?
        .into_iter()
        .find(|l| l.loan_id == id.0)
        .ok_or_else(|| format!("loan {} not found", id.0))
}

/// For each book on loan right now, who has it.
fn borrowers(loans: &[LoanView]) -> HashMap<u32, Borrower> {
    loans
        .iter()
        .filter(|l| l.status != LoanStatus::Returned)
        .map(|l| {
            let borrower = Borrower {
                member_id: l.member_id,
                name: l.member_name.clone(),
                loan_id: l.loan_id,
                due_date: l.due_date,
            };
            (l.book_id, borrower)
        })
        .collect()
}

#[tool_router]
impl<S> LibrisServer<S>
where
    S: Store + Send + 'static,
{
    #[tool(
        description = "Get an overview of the library: how many books there are in each state \
(available, on loan, damaged, lost), how many members, and how many loans are overdue today.",
        annotations(
            title = "Library summary",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn library_summary(&self) -> Result<Json<LibrarySummary>, String> {
        let service = self.lock();
        let books = service.list_books().map_err(|e| e.to_string())?;
        let count = |status: BookStatus| books.iter().filter(|b| b.status() == status).count();
        // The clock is read here, at the edge, as in the CLI and web handlers.
        let today = today();
        Ok(Json(LibrarySummary {
            books: books.len(),
            available: count(BookStatus::Available),
            on_loan: count(BookStatus::Borrowed),
            damaged: count(BookStatus::Damaged),
            lost: count(BookStatus::Lost),
            members: service.list_members().map_err(|e| e.to_string())?.len(),
            overdue_loans: service
                .overdue_loans(today)
                .map_err(|e| e.to_string())?
                .len(),
        }))
    }

    #[tool(
        description = "Find books by text in the title or author (case-insensitive) and/or by \
state. Each book says who has it and when it is due, if it is on loan. With no arguments, \
lists all books (up to the limit).",
        annotations(title = "Search books", read_only_hint = true, open_world_hint = false)
    )]
    async fn search_books(
        &self,
        Parameters(args): Parameters<SearchBooks>,
    ) -> Result<Json<BookList>, String> {
        let service = self.lock();
        let text = args
            .query
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        // The search rule is the service's (`find_books`), as for the web UI.
        let found = match text {
            Some(text) => service.find_books(text),
            None => service.list_books(),
        }
        .map_err(|e| e.to_string())?;
        let matching: Vec<_> = found
            .into_iter()
            .filter(|b| args.status.is_none_or(|s| Status::from(b.status()) == s))
            .collect();
        let mut on_loan = borrowers(&loan_views(&service, today())?);
        let books = matching
            .iter()
            .take(clamp_limit(args.limit))
            .map(|b| BookView::new(b, on_loan.remove(&b.id().0)))
            .collect();
        Ok(Json(BookList {
            total: matching.len(),
            books,
        }))
    }

    #[tool(
        description = "Get one book by ID: its details, who has it now, and its full loan history.",
        annotations(title = "Get book", read_only_hint = true, open_world_hint = false)
    )]
    async fn get_book(
        &self,
        Parameters(args): Parameters<GetBook>,
    ) -> Result<Json<BookDetails>, String> {
        let service = self.lock();
        // A missing book is a tool error the model can read and recover from.
        let book = service
            .get_book(BookId(args.book_id))
            .map_err(|e| e.to_string())?;
        let mut loans: Vec<LoanView> = loan_views(&service, today())?
            .into_iter()
            .filter(|l| l.book_id == args.book_id)
            .collect();
        loans.sort_by_key(|l| std::cmp::Reverse(l.loan_date));
        let borrower = borrowers(&loans).remove(&args.book_id);
        Ok(Json(BookDetails {
            book: BookView::new(&book, borrower),
            loans,
        }))
    }

    #[tool(
        description = "List loans with the book title and member name. `which` picks open \
(not returned, the default), overdue, returned or all. Overdue loans come first, most days \
late first. `as_of` judges lateness on another date (YYYY-MM-DD).",
        annotations(title = "List loans", read_only_hint = true, open_world_hint = false)
    )]
    async fn list_loans(
        &self,
        Parameters(args): Parameters<ListLoans>,
    ) -> Result<Json<LoanList>, String> {
        let service = self.lock();
        let as_of = args.as_of.unwrap_or_else(today);
        let mut loans: Vec<LoanView> = loan_views(&service, as_of)?
            .into_iter()
            .filter(|l| match args.which {
                LoanFilter::Open => l.status != LoanStatus::Returned,
                LoanFilter::Overdue => l.status == LoanStatus::Overdue,
                LoanFilter::Returned => l.status == LoanStatus::Returned,
                LoanFilter::All => true,
            })
            .collect();
        // Overdue (most late first), then open (soonest due), then returned (newest).
        let rank = |status: LoanStatus| match status {
            LoanStatus::Overdue => 0,
            LoanStatus::Open => 1,
            LoanStatus::Returned => 2,
        };
        loans.sort_by(|a, b| {
            rank(a.status)
                .cmp(&rank(b.status))
                .then_with(|| match a.status {
                    LoanStatus::Overdue => b.days_overdue.cmp(&a.days_overdue),
                    LoanStatus::Open => a.due_date.cmp(&b.due_date),
                    LoanStatus::Returned => b.return_date.cmp(&a.return_date),
                })
        });
        let total = loans.len();
        loans.truncate(clamp_limit(args.limit));
        Ok(Json(LoanList {
            as_of,
            total,
            loans,
        }))
    }

    #[tool(
        description = "List every member with their borrowing limit and how many books they have \
right now, and how many of those are overdue.",
        annotations(title = "List members", read_only_hint = true, open_world_hint = false)
    )]
    async fn list_members(&self) -> Result<Json<MemberList>, String> {
        let service = self.lock();
        let loans = loan_views(&service, today())?;
        let members = service
            .list_members()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|m| {
                let theirs = loans.iter().filter(|l| l.member_id == m.id().0);
                let open = theirs
                    .clone()
                    .filter(|l| l.status != LoanStatus::Returned)
                    .count();
                let overdue = theirs.filter(|l| l.status == LoanStatus::Overdue).count();
                MemberView::new(&m, open, overdue)
            })
            .collect();
        Ok(Json(MemberList { members }))
    }

    #[tool(
        description = "The audit log: the most recent changes to the library, newest first, \
with who made each one and when. Use it for questions like \"who marked this book lost?\" or \
\"what happened today?\".",
        annotations(
            title = "Recent activity",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn recent_activity(
        &self,
        Parameters(args): Parameters<RecentActivity>,
    ) -> Result<Json<ActivityList>, String> {
        let events = self
            .lock()
            .recent_events(clamp_limit(args.limit))
            .map_err(|e| e.to_string())?;
        Ok(Json(ActivityList {
            events: events.iter().map(ActivityView::from).collect(),
        }))
    }

    // -----------------------------------------------------------------------
    // Writes. Each one calls a `LibraryService` method, which enforces every
    // rule; a refusal comes back as a tool error with the service's reason.
    // The hints tell agent apps which actions need the user's confirmation.
    // -----------------------------------------------------------------------

    #[tool(
        description = "Add a book to the collection. It starts as available. Returns the new book.",
        annotations(
            title = "Add book",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_book(
        &self,
        Parameters(args): Parameters<AddBook>,
        extensions: Extensions,
    ) -> Result<Json<BookView>, String> {
        let mut service = self.lock();
        let id = match args.id {
            Some(id) => id,
            None => {
                let books = service.list_books().map_err(|e| e.to_string())?;
                next_id(books.iter().map(|b| b.id().0))
            }
        };
        // The builder checks the book (title, author, pages), as for the CLI and web.
        let book = Book::builder()
            .id(BookId(id))
            .title(args.title)
            .author(args.author)
            .year(args.year)
            .pages(args.pages)
            .build()
            .map_err(|e| e.to_string())?;
        service
            .add_book(&origin(&extensions), book)
            .map_err(|e| e.to_string())?;
        let book = service.get_book(BookId(id)).map_err(|e| e.to_string())?;
        Ok(Json(book_view(&service, &book)?))
    }

    #[tool(
        description = "Register a member who can borrow books. Returns the new member.",
        annotations(
            title = "Add member",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_member(
        &self,
        Parameters(args): Parameters<AddMember>,
        extensions: Extensions,
    ) -> Result<Json<MemberView>, String> {
        let mut service = self.lock();
        let id = match args.id {
            Some(id) => id,
            None => {
                let members = service.list_members().map_err(|e| e.to_string())?;
                next_id(members.iter().map(|m| m.id().0))
            }
        };
        let member = Member::new(MemberId(id), args.name, args.email).map_err(|e| e.to_string())?;
        service
            .add_member(&origin(&extensions), member)
            .map_err(|e| e.to_string())?;
        let view = service
            .list_members()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|m| m.id().0 == id)
            .map(|m| MemberView::new(&m, 0, 0))
            .ok_or_else(|| format!("member {id} not found"))?;
        Ok(Json(view))
    }

    #[tool(
        description = "Lend an available book to a member. The loan is due 14 days after the loan \
date. Returns the new loan; its loan_id is needed to return the book.",
        annotations(
            title = "Lend book",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn lend_book(
        &self,
        Parameters(args): Parameters<LendBook>,
        extensions: Extensions,
    ) -> Result<Json<LoanView>, String> {
        let mut service = self.lock();
        let id = service
            .lend_book(
                &origin(&extensions),
                BookId(args.book_id),
                MemberId(args.member_id),
                args.date.unwrap_or_else(today),
            )
            .map_err(|e| e.to_string())?;
        Ok(Json(loan_view(&service, id)?))
    }

    #[tool(
        description = "Return a loaned book, closing the loan and making the book available again.",
        annotations(
            title = "Return book",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn return_loan(
        &self,
        Parameters(args): Parameters<ReturnLoan>,
        extensions: Extensions,
    ) -> Result<Json<LoanView>, String> {
        let mut service = self.lock();
        let id = LoanId(args.loan_id);
        service
            .return_book(&origin(&extensions), id, args.date.unwrap_or_else(today))
            .map_err(|e| e.to_string())?;
        Ok(Json(loan_view(&service, id)?))
    }

    #[tool(
        description = "Mark a book as damaged so it can't be lent until repaired. A book on loan \
must be returned first.",
        annotations(
            title = "Mark book damaged",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn mark_book_damaged(
        &self,
        Parameters(args): Parameters<BookRef>,
        extensions: Extensions,
    ) -> Result<Json<BookView>, String> {
        let by = origin(&extensions);
        self.change_book(args.book_id, |s, id| s.mark_book_damaged(&by, id))
    }

    #[tool(
        description = "Repair a damaged book, making it available again.",
        annotations(
            title = "Repair book",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn repair_book(
        &self,
        Parameters(args): Parameters<BookRef>,
        extensions: Extensions,
    ) -> Result<Json<BookView>, String> {
        let by = origin(&extensions);
        self.change_book(args.book_id, |s, id| s.repair_book(&by, id))
    }

    #[tool(
        description = "Mark a book as lost. This cannot be undone: confirm with the user first. A \
book on loan must be returned first.",
        annotations(
            title = "Mark book lost",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn mark_book_lost(
        &self,
        Parameters(args): Parameters<BookRef>,
        extensions: Extensions,
    ) -> Result<Json<BookView>, String> {
        let by = origin(&extensions);
        self.change_book(args.book_id, |s, id| s.mark_book_lost(&by, id))
    }

    #[tool(
        description = "Remove a book from the collection for good. This cannot be undone: confirm \
with the user first. A book on loan cannot be removed.",
        annotations(
            title = "Remove book",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn remove_book(
        &self,
        Parameters(args): Parameters<BookRef>,
        extensions: Extensions,
    ) -> Result<Json<RemovedBook>, String> {
        let book = self
            .lock()
            .remove_book(&origin(&extensions), BookId(args.book_id))
            .map_err(|e| e.to_string())?;
        Ok(Json(RemovedBook {
            id: book.id().0,
            title: book.title().to_string(),
        }))
    }
}

/// Who is calling a tool, for the audit log. Over HTTP the web layer puts the
/// signed-in actor (a librarian or one of their tokens) on the request, and
/// rmcp passes the request's `Parts` to the tool in its `Extensions` (a tool
/// asks for them by taking an `Extensions` argument). Over stdio there is no HTTP
/// request: the caller is an agent started on this machine.
fn origin(extensions: &Extensions) -> Origin {
    let actor = extensions
        .get::<Parts>()
        .and_then(|parts| parts.extensions.get::<Actor>())
        .cloned()
        .unwrap_or(Actor::LocalAgent);
    Origin::new(actor, chrono::Utc::now().timestamp())
}

/// Put on an HTTP request by the web layer when it was made with a read-only
/// API token. Such a request sees, and may call, only the read-only tools.
#[derive(Debug, Clone, Copy)]
pub struct ReadOnlyAccess;

/// True if this MCP request came over HTTP with a read-only token. rmcp puts
/// the HTTP request's `Parts` into the context, so the web layer's marker is
/// visible here. Over stdio there are no `Parts`: whoever runs the binary
/// already has the data file, so they get every tool.
fn is_read_only(context: &RequestContext<RoleServer>) -> bool {
    context
        .extensions
        .get::<Parts>()
        .is_some_and(|parts| parts.extensions.get::<ReadOnlyAccess>().is_some())
}

/// Whether a tool may be used: everything, or with a read-only token only
/// the tools marked `read_only_hint = true` (Lesson 29's annotations).
fn allowed(tool: &Tool, read_only: bool) -> bool {
    !read_only
        || tool
            .annotations
            .as_ref()
            .and_then(|a| a.read_only_hint)
            .unwrap_or(false)
}

/// The MCP tools as an HTTP service, for `/api/mcp`.
///
/// Stateless and JSON: each HTTP request is a complete MCP exchange and gets
/// a plain JSON answer, with no MCP session kept in memory. Libris tools
/// answer at once and never push messages to the client, so nothing is lost,
/// and a restarted (or second) server answers the next request just the same.
///
/// rmcp checks the `Host` header against loopback names by default, which
/// stops DNS rebinding (a web page tricking your browser into calling a
/// server on your machine). A server on a public name must list it.
pub fn http_service<S>(
    service: Arc<Mutex<LibraryService<S>>>,
) -> StreamableHttpService<LibrisServer<S>, LocalSessionManager>
where
    S: Store + Send + 'static,
{
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true);
    StreamableHttpService::new(
        move || Ok(LibrisServer::shared(service.clone())),
        Arc::new(LocalSessionManager::default()),
        config,
    )
}

#[tool_handler]
impl<S> ServerHandler for LibrisServer<S>
where
    S: Store + Send + 'static,
{
    // `#[tool_handler]` would write these two; they are written by hand so a
    // read-only token sees and calls only the read-only tools.

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        reject_cursor(request.as_ref())?;
        let read_only = is_read_only(&context);
        let tools = self
            .tool_router
            .list_all()
            .into_iter()
            .filter(|tool| allowed(tool, read_only))
            .collect();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let read_only = is_read_only(&context);
        let permitted = self
            .tool_router
            .get(&request.name)
            .is_some_and(|tool| allowed(tool, read_only));
        if read_only && !permitted {
            return Err(ErrorData::invalid_request(
                format!(
                    "tool {} needs a token that may write; this token is read-only",
                    request.name
                ),
                None,
            ));
        }
        self.tool_router
            .call(ToolCallContext::new(self, request, context))
            .await
    }

    fn get_info(&self) -> ServerConfig {
        // `from_build_env` would name the SDK itself ("rmcp"), so set ours.
        let mut info = Implementation::from_build_env();
        info.name = "libris".to_string();
        info.version = env!("CARGO_PKG_VERSION").to_string();
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(info)
            .with_instructions(INSTRUCTIONS)
    }
}

/// Serves the library over stdin/stdout until the agent app closes the
/// connection. `source` (where the data lives) is only for the log line.
pub fn serve<S>(service: LibraryService<S>, source: &Path) -> Result<(), Box<dyn Error>>
where
    S: Store + Send + 'static,
{
    let server = LibrisServer::new(service);

    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        eprintln!("libris mcp: serving {} over stdio", source.display());
        let running = server.serve(rmcp::transport::stdio()).await?;
        running.waiting().await?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Who makes the changes when a test sets up a library directly.
    fn by() -> Origin {
        Origin::new(Actor::CommandLine, 1_800_000_000)
    }
    use chrono::NaiveDate;
    use libris::domain::book::{Book, BookId};
    use libris::domain::member::{Member, MemberId};
    use libris::repository::in_memory::InMemoryStore;
    use serde_json::{Value, json};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    type TestServer = LibrisServer<InMemoryStore>;

    fn book(id: u32, title: &str) -> Book {
        Book::builder()
            .id(BookId(id))
            .title(title)
            .author("Someone")
            .year(2000)
            .pages(100)
            .build()
            .unwrap()
    }

    /// Three books (Dune lent long ago, so overdue; Emma lent and returned;
    /// Sapiens damaged) and one member.
    fn server() -> TestServer {
        let mut s = LibraryService::new(InMemoryStore::new());
        for (id, title) in [(1, "Dune"), (2, "Emma"), (3, "Sapiens")] {
            s.add_book(&by(), book(id, title)).unwrap();
        }
        s.add_member(
            &by(),
            Member::new(MemberId(1), "Alice", "alice@example.com").unwrap(),
        )
        .unwrap();
        let long_ago = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
        s.lend_book(&by(), BookId(1), MemberId(1), long_ago)
            .unwrap();
        // Emma was lent and returned once, so it has history but is available.
        let emma_loan = s
            .lend_book(&by(), BookId(2), MemberId(1), long_ago)
            .unwrap();
        s.return_book(
            &by(),
            emma_loan,
            NaiveDate::from_ymd_opt(2020, 1, 5).unwrap(),
        )
        .unwrap();
        s.mark_book_damaged(&by(), BookId(3)).unwrap();
        LibrisServer::new(s)
    }

    #[tokio::test]
    async fn summary_counts_books_members_and_overdue_loans() {
        let Json(summary) = server().library_summary().await.unwrap();
        assert_eq!(summary.books, 3);
        assert_eq!(summary.available, 1);
        assert_eq!(summary.on_loan, 1);
        assert_eq!(summary.damaged, 1);
        assert_eq!(summary.lost, 0);
        assert_eq!(summary.members, 1);
        assert_eq!(summary.overdue_loans, 1);
    }

    /// Speaks raw MCP (newline-delimited JSON-RPC) to the server through an
    /// in-memory pipe, exactly as an agent app does over stdin/stdout.
    struct Wire {
        to_server: tokio::io::WriteHalf<tokio::io::DuplexStream>,
        from_server: tokio::io::Lines<BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>>,
    }

    impl Wire {
        async fn start() -> Self {
            let (client, server_end) = tokio::io::duplex(64 * 1024);
            tokio::spawn(async move {
                let running = server().serve(tokio::io::split(server_end)).await.unwrap();
                running.waiting().await.unwrap();
            });
            let (read, write) = tokio::io::split(client);
            let mut wire = Self {
                to_server: write,
                from_server: BufReader::new(read).lines(),
            };
            let init = wire
                .request(
                    1,
                    "initialize",
                    json!({
                        "protocolVersion": "2025-06-18",
                        "capabilities": {},
                        "clientInfo": { "name": "test", "version": "0" }
                    }),
                )
                .await;
            assert_eq!(init["result"]["serverInfo"]["name"], "libris");
            wire.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
                .await;
            wire
        }

        async fn send(&mut self, message: Value) {
            let line = format!("{message}\n");
            self.to_server.write_all(line.as_bytes()).await.unwrap();
        }

        async fn request(&mut self, id: u32, method: &str, params: Value) -> Value {
            self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
                .await;
            let line = self.from_server.next_line().await.unwrap().unwrap();
            serde_json::from_str(&line).unwrap()
        }
    }

    #[tokio::test]
    async fn introduces_itself_as_libris_with_our_version() {
        let (client, server_end) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move {
            let _ = server().serve(tokio::io::split(server_end)).await;
        });
        let (read, mut write) = tokio::io::split(client);
        let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": { "name": "test", "version": "0" } } });
        write
            .write_all(format!("{init}\n").as_bytes())
            .await
            .unwrap();
        let line = BufReader::new(read)
            .lines()
            .next_line()
            .await
            .unwrap()
            .unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["result"]["serverInfo"]["name"], "libris");
        assert_eq!(
            reply["result"]["serverInfo"]["version"],
            env!("CARGO_PKG_VERSION")
        );
        assert!(reply["result"]["capabilities"]["tools"].is_object());
    }

    #[tokio::test]
    async fn every_tool_declares_its_effects() {
        let mut wire = Wire::start().await;
        let reply = wire.request(2, "tools/list", json!({})).await;
        let tools = reply["result"]["tools"].as_array().unwrap();
        let hints = |name: &str| {
            let tool = tools.iter().find(|t| t["name"] == name).unwrap();
            let a = &tool["annotations"];
            assert_eq!(a["openWorldHint"], false, "{name} only touches the library");
            (a["readOnlyHint"].as_bool(), a["destructiveHint"].as_bool())
        };
        // Reads: read-only (destructiveHint is meaningless for them).
        for name in [
            "library_summary",
            "search_books",
            "get_book",
            "list_loans",
            "list_members",
            "recent_activity",
        ] {
            assert_eq!(hints(name).0, Some(true), "{name}");
        }
        // Writes that Libris itself can undo: not destructive.
        for name in [
            "add_book",
            "add_member",
            "lend_book",
            "return_loan",
            "mark_book_damaged",
            "repair_book",
        ] {
            assert_eq!(hints(name), (Some(false), Some(false)), "{name}");
        }
        // Writes that cannot be undone: destructive, so agent apps ask first.
        for name in ["mark_book_lost", "remove_book"] {
            assert_eq!(hints(name), (Some(false), Some(true)), "{name}");
        }
        assert_eq!(tools.len(), 14);

        let summary = tools
            .iter()
            .find(|t| t["name"] == "library_summary")
            .unwrap();
        // Field doc comments become descriptions the model can read.
        assert_eq!(
            summary["outputSchema"]["properties"]["overdue_loans"]["description"],
            "Loans past their due date and not yet returned."
        );
    }

    #[tokio::test]
    async fn recent_activity_shows_who_changed_what_newest_first() {
        let s = server();
        s.mark_book_damaged(Parameters(BookRef { book_id: 3 }), Extensions::default())
            .await
            .unwrap();
        let Json(activity) = s
            .recent_activity(Parameters(RecentActivity { limit: Some(2) }))
            .await
            .unwrap();
        assert_eq!(activity.events.len(), 2);
        let newest = &activity.events[0];
        assert_eq!(newest.action, "book.damaged");
        // Called directly, as over stdio: no HTTP request, so a local agent.
        assert_eq!(newest.actor, "local MCP agent");
        assert!(newest.subject.starts_with("book 3 "), "{}", newest.subject);
    }

    #[tokio::test]
    async fn search_by_text_and_status_with_the_borrower_joined_in() {
        let s = server();
        let Json(all) = s
            .search_books(Parameters(SearchBooks::default()))
            .await
            .unwrap();
        assert_eq!(all.total, 3);
        let dune = &all.books[0];
        assert_eq!(dune.title, "Dune");
        let borrower = dune.borrower.as_ref().unwrap();
        assert_eq!(borrower.name, "Alice");
        assert_eq!(
            borrower.due_date,
            NaiveDate::from_ymd_opt(2020, 1, 15).unwrap()
        );
        assert!(all.books[1].borrower.is_none()); // Emma was returned

        let damaged = SearchBooks {
            status: Some(Status::Damaged),
            ..Default::default()
        };
        let Json(found) = s.search_books(Parameters(damaged)).await.unwrap();
        assert_eq!(found.books.iter().map(|b| b.id).collect::<Vec<_>>(), [3]);

        let text = SearchBooks {
            query: Some("EMMA".into()),
            ..Default::default()
        };
        let Json(found) = s.search_books(Parameters(text)).await.unwrap();
        assert_eq!(found.books.len(), 1);
    }

    #[tokio::test]
    async fn search_reports_the_total_beyond_the_limit() {
        let one = SearchBooks {
            limit: Some(1),
            ..Default::default()
        };
        let Json(found) = server().search_books(Parameters(one)).await.unwrap();
        assert_eq!(found.total, 3);
        assert_eq!(found.books.len(), 1);
    }

    #[tokio::test]
    async fn get_book_includes_its_loan_history() {
        let Json(details) = server()
            .get_book(Parameters(GetBook { book_id: 2 }))
            .await
            .unwrap();
        assert_eq!(details.book.title, "Emma");
        assert_eq!(details.loans.len(), 1);
        assert_eq!(details.loans[0].status, LoanStatus::Returned);
        assert_eq!(details.loans[0].member_name, "Alice");
    }

    #[tokio::test]
    async fn an_unknown_book_is_a_tool_error_the_model_can_read() {
        let Err(error) = server().get_book(Parameters(GetBook { book_id: 9 })).await else {
            panic!("expected a tool error for an unknown book");
        };
        assert_eq!(error, "book 9 not found");
    }

    #[tokio::test]
    async fn list_loans_filters_and_judges_overdue_as_of_a_date() {
        let s = server();
        let Json(open) = s
            .list_loans(Parameters(ListLoans::default()))
            .await
            .unwrap();
        assert_eq!(open.total, 1);
        assert_eq!(open.loans[0].status, LoanStatus::Overdue);
        assert!(open.loans[0].days_overdue.unwrap() > 1000);

        let returned = ListLoans {
            which: LoanFilter::Returned,
            ..Default::default()
        };
        let Json(done) = s.list_loans(Parameters(returned)).await.unwrap();
        assert_eq!(done.loans[0].book_title, "Emma");

        // On 2020-01-10 Dune was not due yet: open, not overdue.
        let early = ListLoans {
            which: LoanFilter::Overdue,
            as_of: NaiveDate::from_ymd_opt(2020, 1, 10),
            ..Default::default()
        };
        let Json(late) = s.list_loans(Parameters(early)).await.unwrap();
        assert_eq!(late.total, 0);
    }

    #[tokio::test]
    async fn members_show_open_and_overdue_counts() {
        let Json(list) = server().list_members().await.unwrap();
        let alice = &list.members[0];
        assert_eq!((alice.open_loans, alice.overdue_loans), (1, 1));
        assert_eq!(alice.borrow_limit, 3);
    }

    #[tokio::test]
    async fn bad_arguments_come_back_as_a_readable_tool_error() {
        let mut wire = Wire::start().await;
        let reply = wire
            .request(
                2,
                "tools/call",
                json!({ "name": "search_books", "arguments": { "status": "banana" } }),
            )
            .await;
        // Not a protocol error: a tool result the model reads, listing the
        // valid values so it can correct itself and call again.
        let result = &reply["result"];
        assert_eq!(result["isError"], true);
        let message = result["content"][0]["text"].as_str().unwrap();
        assert!(message.contains("expected one of `available`, `borrowed`, `damaged`, `lost`"));
    }

    #[tokio::test]
    async fn calling_the_tool_returns_structured_json() {
        let mut wire = Wire::start().await;
        let reply = wire
            .request(
                2,
                "tools/call",
                json!({ "name": "library_summary", "arguments": {} }),
            )
            .await;
        let result = &reply["result"];
        assert_eq!(result["isError"], false);
        assert_eq!(result["structuredContent"]["books"], 3);
        assert_eq!(result["structuredContent"]["overdue_loans"], 1);
    }

    #[tokio::test]
    async fn an_unknown_tool_is_a_protocol_error() {
        let mut wire = Wire::start().await;
        let reply = wire
            .request(2, "tools/call", json!({ "name": "nope", "arguments": {} }))
            .await;
        assert!(reply["error"].is_object());
        assert!(reply.get("result").is_none());
    }

    // ---------------- Writes

    #[tokio::test]
    async fn add_book_picks_the_next_free_id_and_validates() {
        let s = server();
        let args = AddBook {
            id: None,
            title: "Project Hail Mary".into(),
            author: "Andy Weir".into(),
            year: 2021,
            pages: 476,
        };
        let Json(book) = s
            .add_book(Parameters(args), Extensions::default())
            .await
            .unwrap();
        assert_eq!((book.id, book.status), (4, Status::Available));

        let zero_pages = AddBook {
            id: None,
            title: "X".into(),
            author: "Y".into(),
            year: 2000,
            pages: 0,
        };
        let Err(error) = s
            .add_book(Parameters(zero_pages), Extensions::default())
            .await
        else {
            panic!("a book with zero pages must be refused");
        };
        assert_eq!(error, "book must have at least one page");
    }

    #[tokio::test]
    async fn add_member_validates_like_the_cli() {
        let s = server();
        let ok = AddMember {
            id: None,
            name: "Nimal".into(),
            email: "nimal@example.com".into(),
        };
        let Json(member) = s
            .add_member(Parameters(ok), Extensions::default())
            .await
            .unwrap();
        assert_eq!((member.id, member.borrow_limit), (2, 3));

        let bad = AddMember {
            id: None,
            name: "Kasun".into(),
            email: "nope".into(),
        };
        let Err(error) = s.add_member(Parameters(bad), Extensions::default()).await else {
            panic!("an email without @ must be refused");
        };
        assert_eq!(error, "email must contain '@'");
    }

    #[tokio::test]
    async fn lend_then_return_round_trip() {
        let s = server();
        let lend = LendBook {
            book_id: 2,
            member_id: 1,
            date: NaiveDate::from_ymd_opt(2026, 3, 1),
        };
        let Json(loan) = s
            .lend_book(Parameters(lend), Extensions::default())
            .await
            .unwrap();
        assert_eq!(loan.book_title, "Emma");
        assert_eq!(loan.due_date, NaiveDate::from_ymd_opt(2026, 3, 15).unwrap());

        let back = ReturnLoan {
            loan_id: loan.loan_id,
            date: NaiveDate::from_ymd_opt(2026, 3, 10),
        };
        let Json(closed) = s
            .return_loan(Parameters(back), Extensions::default())
            .await
            .unwrap();
        assert_eq!(closed.status, LoanStatus::Returned);

        let again = ReturnLoan {
            loan_id: loan.loan_id,
            date: None,
        };
        let Err(error) = s
            .return_loan(Parameters(again), Extensions::default())
            .await
        else {
            panic!("returning twice must be refused");
        };
        assert_eq!(error, "loan is already returned");
    }

    #[tokio::test]
    async fn lending_a_borrowed_book_explains_why_not() {
        let lend = LendBook {
            book_id: 1,
            member_id: 1,
            date: None,
        };
        let Err(error) = server()
            .lend_book(Parameters(lend), Extensions::default())
            .await
        else {
            panic!("Dune is already on loan");
        };
        assert_eq!(error, "book is already borrowed");
    }

    #[tokio::test]
    async fn damage_repair_and_lose_follow_the_service_rules() {
        let s = server();
        let Json(book) = s
            .repair_book(Parameters(BookRef { book_id: 3 }), Extensions::default())
            .await
            .unwrap();
        assert_eq!(book.status, Status::Available);
        let Json(book) = s
            .mark_book_damaged(Parameters(BookRef { book_id: 3 }), Extensions::default())
            .await
            .unwrap();
        assert_eq!(book.status, Status::Damaged);
        let Json(book) = s
            .mark_book_lost(Parameters(BookRef { book_id: 3 }), Extensions::default())
            .await
            .unwrap();
        assert_eq!(book.status, Status::Lost);

        // Dune is on loan: it must come back before its condition changes.
        let Err(error) = s
            .mark_book_lost(Parameters(BookRef { book_id: 1 }), Extensions::default())
            .await
        else {
            panic!("a borrowed book can't be marked lost");
        };
        assert_eq!(error, "book 1 is still on loan");
    }

    #[tokio::test]
    async fn remove_book_refuses_a_book_on_loan() {
        let s = server();
        let Json(removed) = s
            .remove_book(Parameters(BookRef { book_id: 2 }), Extensions::default())
            .await
            .unwrap();
        assert_eq!(removed.title, "Emma");
        let Err(error) = s
            .remove_book(Parameters(BookRef { book_id: 1 }), Extensions::default())
            .await
        else {
            panic!("Dune is on loan");
        };
        assert_eq!(error, "book 1 is still on loan");
    }

    #[tokio::test]
    async fn a_write_is_visible_to_the_next_read() {
        let mut wire = Wire::start().await;
        let call =
            |id: u32, name: &str, args: Value| (id, json!({ "name": name, "arguments": args }));
        let (id, params) = call(2, "lend_book", json!({ "book_id": 2, "member_id": 1 }));
        let lent = wire.request(id, "tools/call", params).await;
        assert_eq!(lent["result"]["isError"], false);
        let (id, params) = call(3, "get_book", json!({ "book_id": 2 }));
        let book = wire.request(id, "tools/call", params).await;
        let content = &book["result"]["structuredContent"]["book"];
        assert_eq!(content["status"], "borrowed");
        assert_eq!(content["borrower"]["name"], "Alice");
    }
}
