//! The MCP server: Libris as a set of tools an AI agent can call.
//!
//! Like `cli` and `web`, this is a thin delivery layer over `LibraryService`.
//! It speaks the Model Context Protocol over stdio: the agent app starts
//! `libris mcp` as a child process and exchanges JSON-RPC messages with it on
//! stdin and stdout.
//!
//! Because stdout *is* the protocol channel, nothing in this module may print
//! to it. Diagnostics go to stderr, which agent apps show in their logs.

use std::error::Error;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use libris::domain::book::BookStatus;
use libris::repository::json::{JsonBookRepository, JsonLoanRepository, JsonMemberRepository};
use libris::repository::{BookRepository, LoanRepository, MemberRepository};
use libris::service::library::LibraryService;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{Json, ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Serialize;

/// What an agent is told about this server when it connects.
const INSTRUCTIONS: &str = "Libris manages a small library: books, members and loans. \
Use these tools to answer questions about the collection and its loans.";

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

/// Counts that give an agent a quick picture of the library.
#[derive(Debug, Serialize, JsonSchema)]
pub struct LibrarySummary {
    /// Every book in the collection.
    pub books: usize,
    /// Books on the shelf and ready to lend.
    pub available: usize,
    /// Books currently lent to a member.
    pub on_loan: usize,
    /// Books that need repair before they can be lent.
    pub damaged: usize,
    /// Books marked as lost.
    pub lost: usize,
    /// Registered members.
    pub members: usize,
    /// Loans past their due date and not yet returned.
    pub overdue_loans: usize,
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

#[tool_router]
impl<B, M, L> LibrisServer<B, M, L>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    #[tool(
        description = "Get an overview of the library: how many books there are in each state \
(available, on loan, damaged, lost), how many members, and how many loans are overdue today."
    )]
    async fn library_summary(&self) -> Result<Json<LibrarySummary>, String> {
        let service = self.lock();
        let books = service.list_books();
        let count = |status: BookStatus| books.iter().filter(|b| b.status() == status).count();
        // The clock is read here, at the edge, as in the CLI and web handlers.
        let today = chrono::Local::now().date_naive();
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

    /// Three books (one lent long ago, so overdue; one damaged) and one member.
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
    async fn lists_the_summary_tool_with_input_and_output_schemas() {
        let mut wire = Wire::start().await;
        let reply = wire.request(2, "tools/list", json!({})).await;
        let tools = reply["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "library_summary");
        assert_eq!(tools[0]["inputSchema"]["type"], "object");
        // Field doc comments become descriptions the model can read.
        assert_eq!(
            tools[0]["outputSchema"]["properties"]["overdue_loans"]["description"],
            "Loans past their due date and not yet returned."
        );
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
