//! The HTTP JSON API. Like `cli`, it is a thin delivery layer: it turns
//! requests into calls on the library and results into responses.

mod dto;
mod error;
mod handlers;

use std::error::Error;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::routing::get;
use libris::repository::json::{JsonBookRepository, JsonLoanRepository, JsonMemberRepository};
use libris::repository::{BookRepository, LoanRepository, MemberRepository};
use libris::service::library::LibraryService;

/// The one service every request shares. `Arc` lets many requests own it
/// at once; `Mutex` lets only one of them use it at a time.
pub type AppState<B, M, L> = Arc<Mutex<LibraryService<B, M, L>>>;

/// Opens the JSON data in `data_dir` and serves it on `127.0.0.1:port`
/// until the process stops.
///
/// `main` is synchronous, so this builds the tokio runtime itself and
/// blocks on the async server.
pub fn serve(data_dir: &Path, port: u16) -> Result<(), Box<dyn Error>> {
    let service = LibraryService::new(
        JsonBookRepository::open(data_dir.join("books.json"))?,
        JsonMemberRepository::open(data_dir.join("members.json"))?,
        JsonLoanRepository::open(data_dir.join("loans.json"))?,
    );
    let app = router(service);

    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
        println!("Libris API listening on http://{}", listener.local_addr()?);
        axum::serve(listener, app).await?;
        Ok(())
    })
}

/// All routes of the API, over any repositories. `serve` passes the JSON
/// ones; tests pass the in-memory ones.
fn router<B, M, L>(service: LibraryService<B, M, L>) -> Router
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let state: AppState<B, M, L> = Arc::new(Mutex::new(service));
    Router::new()
        .route("/api/health", get(handlers::health))
        .route("/api/books", get(handlers::list_books::<B, M, L>))
        .route("/api/books/{id}", get(handlers::get_book::<B, M, L>))
        .route("/api/members", get(handlers::list_members::<B, M, L>))
        .route("/api/loans", get(handlers::list_loans::<B, M, L>))
        .route(
            "/api/loans/overdue",
            get(handlers::overdue_loans::<B, M, L>),
        )
        .route("/api/loans/{id}", get(handlers::get_loan::<B, M, L>))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use chrono::NaiveDate;
    use http_body_util::BodyExt;
    use libris::domain::book::{Book, BookId};
    use libris::domain::member::{Member, MemberId};
    use libris::repository::in_memory::{
        InMemoryBookRepository, InMemoryLoanRepository, InMemoryMemberRepository,
    };
    use serde_json::Value;
    use tower::ServiceExt;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn book(id: u32, title: &str, author: &str) -> Book {
        Book::builder()
            .id(BookId(id))
            .title(title)
            .author(author)
            .year(1965)
            .pages(412)
            .build()
            .unwrap()
    }

    /// Two books and one member; Dune is lent on 2026-01-01 (due 01-15).
    fn app() -> Router {
        let mut s = LibraryService::new(
            InMemoryBookRepository::new(),
            InMemoryMemberRepository::new(),
            InMemoryLoanRepository::new(),
        );
        s.add_book(book(1, "Dune", "Frank Herbert")).unwrap();
        s.add_book(book(2, "Emma", "Jane Austen")).unwrap();
        s.add_member(Member::new(MemberId(1), "Alice", "alice@example.com").unwrap())
            .unwrap();
        s.lend_book(BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        router(s)
    }

    async fn get(app: &Router, uri: &str) -> (StatusCode, Value) {
        let response = app
            .clone()
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[tokio::test]
    async fn health_reports_ok_and_version() {
        let (status, body) = get(&app(), "/api/health").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "ok");
        assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
    }

    #[tokio::test]
    async fn unknown_route_is_404() {
        let (status, _) = get(&app(), "/api/nope").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn books_are_listed_with_their_status() {
        let (status, body) = get(&app(), "/api/books").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body.as_array().unwrap().len(), 2);
        assert_eq!(body[0]["title"], "Dune");
        assert_eq!(body[0]["status"], "borrowed");
        assert_eq!(body[1]["status"], "available");
    }

    #[tokio::test]
    async fn books_can_be_searched_ignoring_case() {
        let app = app();
        let (_, body) = get(&app, "/api/books?q=AUSTEN").await;
        assert_eq!(body.as_array().unwrap().len(), 1);
        assert_eq!(body[0]["id"], 2);
        let (_, body) = get(&app, "/api/books?q=").await;
        assert_eq!(body.as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn members_are_listed() {
        let (status, body) = get(&app(), "/api/members").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body[0]["name"], "Alice");
        assert_eq!(body[0]["borrow_limit"], 3);
    }

    #[tokio::test]
    async fn loans_are_listed_with_iso_dates() {
        let (status, body) = get(&app(), "/api/loans").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body[0]["due_date"], "2026-01-15");
        assert_eq!(body[0]["return_date"], Value::Null);
    }

    #[tokio::test]
    async fn overdue_uses_the_given_date() {
        let app = app();
        let (status, body) = get(&app, "/api/loans/overdue?date=2026-02-01").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body[0]["id"], 1);
        assert_eq!(body[0]["days_overdue"], 17);
        let (_, body) = get(&app, "/api/loans/overdue?date=2026-01-15").await;
        assert_eq!(body.as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn one_book_or_a_json_404() {
        let app = app();
        let (status, body) = get(&app, "/api/books/1").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["title"], "Dune");
        let (status, body) = get(&app, "/api/books/99").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "book_not_found");
        assert_eq!(body["message"], "book 99 not found");
    }

    #[tokio::test]
    async fn one_loan_or_a_json_404() {
        let app = app();
        let (status, body) = get(&app, "/api/loans/1").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["book_id"], 1);
        let (status, body) = get(&app, "/api/loans/9").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "loan_not_found");
    }

    #[tokio::test]
    async fn malformed_date_is_400() {
        let (status, _) = get(&app(), "/api/loans/overdue?date=tomorrow").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}
