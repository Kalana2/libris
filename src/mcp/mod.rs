//! The MCP server: Libris as a set of tools an AI agent can call.
//!
//! Like `cli` and `web`, this is a thin delivery layer over `LibraryService`.
//! It speaks the Model Context Protocol over stdio: the agent app starts
//! `libris mcp` as a child process and exchanges JSON-RPC messages with it on
//! stdin and stdout.
//!
//! Because stdout *is* the protocol channel, nothing in this module may print
//! to it. Diagnostics go to stderr, which agent apps show in their logs.

mod views;

use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chrono::NaiveDate;
use libris::domain::book::{BookId, BookStatus};
use libris::repository::json::{JsonBookRepository, JsonLoanRepository, JsonMemberRepository};
use libris::repository::{BookRepository, LoanRepository, MemberRepository};
use libris::service::library::LibraryService;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{Json, ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;

use views::{
    BookDetails, BookList, BookView, Borrower, LibrarySummary, LoanList, LoanStatus, LoanView,
    MemberList, MemberView, Status,
};

/// What an agent is told about this server when it connects.
const INSTRUCTIONS: &str = "Libris manages a small library: books, members and loans. \
Start with library_summary for an overview. Use search_books to find books (by text and/or \
status), get_book for one book's details and loan history, list_loans for who has what and \
what is overdue, and list_members for borrowers. IDs in results can be passed to other tools.";

/// Most results a list tool returns when the caller doesn't say.
const DEFAULT_LIMIT: usize = 25;
/// Most results a list tool ever returns, to protect the model's context.
const MAX_LIMIT: usize = 100;

/// The MCP server. It is cloned for every connection by the SDK, so the
/// library itself sits behind `Arc<Mutex<..>>`, as in the web server.
#[derive(Clone)]
pub struct LibrisServer<B, M, L>
where
    B: BookRepository,
    M: MemberRepository,
    L: LoanRepository,
{
    service: Arc<Mutex<LibraryService<B, M, L>>>,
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

/// The requested list size, defaulted and capped.
fn clamp_limit(limit: Option<usize>) -> usize {
    limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}

/// Today, read from the clock at the edge, as in the CLI and web handlers.
fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

impl<B, M, L> LibrisServer<B, M, L>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    pub fn new(service: LibraryService<B, M, L>) -> Self {
        Self {
            service: Arc::new(Mutex::new(service)),
            tool_router: Self::tool_router(),
        }
    }

    /// Locks the library. As in the web server, a poisoned lock is recovered:
    /// Libris code does not panic, and every write replaces a whole value.
    fn lock(&self) -> MutexGuard<'_, LibraryService<B, M, L>> {
        self.service.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Every loan as a `LoanView` (with book title, member name and lateness as
/// of `as_of`), so tools never make the agent join lists itself.
fn loan_views<B, M, L>(service: &LibraryService<B, M, L>, as_of: NaiveDate) -> Vec<LoanView>
where
    B: BookRepository,
    M: MemberRepository,
    L: LoanRepository,
{
    // "Overdue" is the service's rule: ask it, don't recompute it here.
    let late: HashMap<u32, i64> = service
        .overdue_loans(as_of)
        .into_iter()
        .map(|(loan, days)| (loan.id().0, days))
        .collect();
    let titles: HashMap<u32, String> = service
        .list_books()
        .into_iter()
        .map(|b| (b.id().0, b.title().to_string()))
        .collect();
    let names: HashMap<u32, String> = service
        .list_members()
        .into_iter()
        .map(|m| (m.id().0, m.name().to_string()))
        .collect();
    service
        .loans()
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
            LoanView::new(loan, title, name, late.get(&loan.id().0).copied())
        })
        .collect()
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
impl<B, M, L> LibrisServer<B, M, L>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    #[tool(
        description = "Get an overview of the library: how many books there are in each state \
(available, on loan, damaged, lost), how many members, and how many loans are overdue today.",
        annotations(title = "Library summary", read_only_hint = true)
    )]
    async fn library_summary(&self) -> Result<Json<LibrarySummary>, String> {
        let service = self.lock();
        let books = service.list_books();
        let count = |status: BookStatus| books.iter().filter(|b| b.status() == status).count();
        // The clock is read here, at the edge, as in the CLI and web handlers.
        let today = today();
        Ok(Json(LibrarySummary {
            books: books.len(),
            available: count(BookStatus::Available),
            on_loan: count(BookStatus::Borrowed),
            damaged: count(BookStatus::Damaged),
            lost: count(BookStatus::Lost),
            members: service.list_members().len(),
            overdue_loans: service.overdue_loans(today).len(),
        }))
    }

    #[tool(
        description = "Find books by text in the title or author (case-insensitive) and/or by \
state. Each book says who has it and when it is due, if it is on loan. With no arguments, \
lists all books (up to the limit).",
        annotations(title = "Search books", read_only_hint = true)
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
        };
        let matching: Vec<_> = found
            .into_iter()
            .filter(|b| args.status.is_none_or(|s| Status::from(b.status()) == s))
            .collect();
        let mut on_loan = borrowers(&loan_views(&service, today()));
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
        annotations(title = "Get book", read_only_hint = true)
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
        let mut loans: Vec<LoanView> = loan_views(&service, today())
            .into_iter()
            .filter(|l| l.book_id == args.book_id)
            .collect();
        loans.sort_by_key(|l| std::cmp::Reverse(l.loan_date));
        let borrower = borrowers(&loans).remove(&args.book_id);
        Ok(Json(BookDetails {
            book: BookView::new(book, borrower),
            loans,
        }))
    }

    #[tool(
        description = "List loans with the book title and member name. `which` picks open \
(not returned, the default), overdue, returned or all. Overdue loans come first, most days \
late first. `as_of` judges lateness on another date (YYYY-MM-DD).",
        annotations(title = "List loans", read_only_hint = true)
    )]
    async fn list_loans(
        &self,
        Parameters(args): Parameters<ListLoans>,
    ) -> Result<Json<LoanList>, String> {
        let service = self.lock();
        let as_of = args.as_of.unwrap_or_else(today);
        let mut loans: Vec<LoanView> = loan_views(&service, as_of)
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
        annotations(title = "List members", read_only_hint = true)
    )]
    async fn list_members(&self) -> Result<Json<MemberList>, String> {
        let service = self.lock();
        let loans = loan_views(&service, today());
        let members = service
            .list_members()
            .into_iter()
            .map(|m| {
                let theirs = loans.iter().filter(|l| l.member_id == m.id().0);
                let open = theirs
                    .clone()
                    .filter(|l| l.status != LoanStatus::Returned)
                    .count();
                let overdue = theirs.filter(|l| l.status == LoanStatus::Overdue).count();
                MemberView::new(m, open, overdue)
            })
            .collect();
        Ok(Json(MemberList { members }))
    }
}

#[tool_handler]
impl<B, M, L> ServerHandler for LibrisServer<B, M, L>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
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

/// Opens the JSON data in `data_dir` and serves it over stdin/stdout until
/// the agent app closes the connection.
pub fn serve(data_dir: &Path) -> Result<(), Box<dyn Error>> {
    let service = LibraryService::new(
        JsonBookRepository::open(data_dir.join("books.json"))?,
        JsonMemberRepository::open(data_dir.join("members.json"))?,
        JsonLoanRepository::open(data_dir.join("loans.json"))?,
    );
    let server = LibrisServer::new(service);

    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        eprintln!("libris mcp: serving {} over stdio", data_dir.display());
        let running = server.serve(rmcp::transport::stdio()).await?;
        running.waiting().await?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use libris::domain::book::{Book, BookId};
    use libris::domain::member::{Member, MemberId};
    use libris::repository::in_memory::{
        InMemoryBookRepository, InMemoryLoanRepository, InMemoryMemberRepository,
    };
    use serde_json::{Value, json};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    type TestServer =
        LibrisServer<InMemoryBookRepository, InMemoryMemberRepository, InMemoryLoanRepository>;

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
        let mut s = LibraryService::new(
            InMemoryBookRepository::new(),
            InMemoryMemberRepository::new(),
            InMemoryLoanRepository::new(),
        );
        for (id, title) in [(1, "Dune"), (2, "Emma"), (3, "Sapiens")] {
            s.add_book(book(id, title)).unwrap();
        }
        s.add_member(Member::new(MemberId(1), "Alice", "alice@example.com").unwrap())
            .unwrap();
        let long_ago = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
        s.lend_book(BookId(1), MemberId(1), long_ago).unwrap();
        // Emma was lent and returned once, so it has history but is available.
        let emma_loan = s.lend_book(BookId(2), MemberId(1), long_ago).unwrap();
        s.return_book(emma_loan, NaiveDate::from_ymd_opt(2020, 1, 5).unwrap())
            .unwrap();
        s.mark_book_damaged(BookId(3)).unwrap();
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
    async fn lists_the_read_tools_marked_read_only_with_schemas() {
        let mut wire = Wire::start().await;
        let reply = wire.request(2, "tools/list", json!({})).await;
        let tools = reply["result"]["tools"].as_array().unwrap();
        let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "get_book",
                "library_summary",
                "list_loans",
                "list_members",
                "search_books"
            ]
        );
        for tool in tools {
            assert_eq!(
                tool["annotations"]["readOnlyHint"], true,
                "{}",
                tool["name"]
            );
            assert_eq!(tool["inputSchema"]["type"], "object");
        }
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
}
