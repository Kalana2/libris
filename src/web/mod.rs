//! The HTTP JSON API. Like `cli`, it is a thin delivery layer: it turns
//! requests into calls on the library and results into responses.

mod auth;
mod dto;
mod error;
mod extract;
mod handlers;

use std::error::Error;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::http::{HeaderValue, Method, header};
use axum::middleware;
use axum::routing::{get, post};
use libris::repository::{SessionRepository, Store, TokenRepository, UserRepository};
use libris::service::accounts::AccountService;
use libris::service::library::LibraryService;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};

/// The one service every request shares. `Arc` lets many requests own it
/// at once; `Mutex` lets only one of them use it at a time.
pub type AppState<S> = Arc<Mutex<LibraryService<S>>>;

/// Serves the library on `127.0.0.1:port` until the process stops. If `web_dir` holds a built front end
/// (`index.html`), the same server also serves the web UI at `/`.
///
/// `main` is synchronous, so this builds the tokio runtime itself and
/// blocks on the async server.
///
/// Every library route needs a signed-in librarian (see `auth`).
pub fn serve<S, A>(
    service: LibraryService<S>,
    accounts: AccountService<A>,
    web_dir: &Path,
    port: u16,
) -> Result<(), Box<dyn Error>>
where
    S: Store + Send + 'static,
    A: UserRepository + SessionRepository + TokenRepository + Send + 'static,
{
    let has_ui = web_dir.join("index.html").is_file();
    let app = router(service, accounts, has_ui.then_some(web_dir));

    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
        let address = listener.local_addr()?;
        println!("Libris API listening on http://{address}/api");
        if has_ui {
            println!("Web UI on http://{address}/ (from {})", web_dir.display());
        } else {
            println!(
                "No web UI in {} (run `npm run build` in web/); serving the API only",
                web_dir.display()
            );
        }
        axum::serve(listener, app).await?;
        Ok(())
    })
}

/// The whole app, over any store. `main` passes the SQLite one; tests pass
/// the in-memory one.
///
/// The API lives under `/api` and answers unknown API URLs with its JSON
/// 404. With a `web_dir`, every other path serves the built front end; a
/// path that is not a file (such as `/books`) gets `index.html`, so the
/// browser-side router can show that page, even after a reload.
fn router<S, A>(
    service: LibraryService<S>,
    accounts: AccountService<A>,
    web_dir: Option<&Path>,
) -> Router
where
    S: Store + Send + 'static,
    A: UserRepository + SessionRepository + TokenRepository + Send + 'static,
{
    let state: AppState<S> = Arc::new(Mutex::new(service));
    // The MCP tools share the web API's service: one library, one lock.
    let mcp_tools = crate::mcp::http_service(state.clone());
    let auth_state: auth::AuthState<A> = Arc::new(Mutex::new(accounts));

    // Open to everyone: whether the server is up, and how to sign in.
    let public = Router::new()
        .route("/health", get(handlers::health))
        .route("/login", post(auth::login::<A>))
        .route("/logout", post(auth::logout::<A>))
        .route("/me", get(auth::me::<A>))
        .with_state(auth_state.clone());

    // The library: every route behind `require_auth`. `route_layer`
    // wraps only these routes, so an unknown URL is still a 404, not a 401.
    let library = Router::new()
        .route(
            "/books",
            get(handlers::list_books::<S>).post(handlers::add_book::<S>),
        )
        .route(
            "/books/{id}",
            get(handlers::get_book::<S>).delete(handlers::remove_book::<S>),
        )
        .route("/books/{id}/lost", post(handlers::mark_lost::<S>))
        .route("/books/{id}/damaged", post(handlers::mark_damaged::<S>))
        .route("/books/{id}/repair", post(handlers::repair::<S>))
        .route(
            "/members",
            get(handlers::list_members::<S>).post(handlers::add_member::<S>),
        )
        .route(
            "/loans",
            get(handlers::list_loans::<S>).post(handlers::lend_book::<S>),
        )
        .route("/loans/overdue", get(handlers::overdue_loans::<S>))
        .route("/loans/{id}", get(handlers::get_loan::<S>))
        .route("/loans/{id}/return", post(handlers::return_book::<S>))
        .route("/events", get(handlers::list_events::<S>))
        .route_layer(middleware::from_fn_with_state(
            auth_state.clone(),
            auth::require_auth::<A>,
        ))
        .with_state(state);

    // MCP over HTTP (Lesson 39): the same tools as `libris mcp`, for agents
    // on other machines, behind the same sign-in as the library.
    let mcp =
        Router::new()
            .route_service("/mcp", mcp_tools)
            .route_layer(middleware::from_fn_with_state(
                auth_state,
                auth::require_auth_for_mcp::<A>,
            ));

    let api = public
        .merge(library)
        .merge(mcp)
        .fallback(handlers::route_not_found);

    let app = Router::new().nest("/api", api);
    let app = match web_dir {
        Some(dir) => app
            .fallback_service(ServeDir::new(dir).fallback(ServeFile::new(dir.join("index.html")))),
        None => app.fallback(handlers::route_not_found),
    };
    app.layer(cors())
}

/// Front ends allowed to call the API from a browser: a dev server on the
/// usual Vite port. Browsers block calls from any other web page, so a
/// random site you visit cannot read or change your library.
const ALLOWED_ORIGINS: [&str; 2] = ["http://localhost:5173", "http://127.0.0.1:5173"];

fn cors() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(ALLOWED_ORIGINS.map(HeaderValue::from_static))
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE])
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use chrono::NaiveDate;
    use http_body_util::BodyExt;
    use libris::domain::book::{Book, BookId};
    use libris::domain::event::{Actor, Origin};
    use libris::domain::member::{Member, MemberId};
    use libris::repository::in_memory::InMemoryStore;
    use libris::service::accounts::AccountService;
    use serde_json::{Value, json};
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

    const PASSWORD: &str = "correct horse battery staple";

    /// Who sets up the test library.
    fn by() -> Origin {
        Origin::new(Actor::CommandLine, 1_800_000_000)
    }

    /// A router plus the cookie of a librarian who is already signed in.
    /// The request helpers below send that cookie; `send_as` sends any.
    struct TestApp {
        router: Router,
        cookie: String,
        /// An API token of the librarian, and a read-only one.
        token: String,
        read_only_token: String,
    }

    /// The app over `service`, with one account, `librarian`, signed in.
    fn test_app(service: LibraryService<InMemoryStore>, web_dir: Option<&Path>) -> TestApp {
        let mut accounts = AccountService::new(InMemoryStore::new());
        accounts.add_user("librarian", PASSWORD).unwrap();
        let now = chrono::Utc::now().timestamp();
        let (session, _) = accounts.login("librarian", PASSWORD, now).unwrap();
        let token = accounts
            .create_token("librarian", "script", false, now)
            .unwrap();
        let read_only_token = accounts
            .create_token("librarian", "reports", true, now)
            .unwrap();
        TestApp {
            router: router(service, accounts, web_dir),
            cookie: format!("{}={session}", auth::COOKIE),
            token,
            read_only_token,
        }
    }

    /// Two books and one member; Dune is lent on 2026-01-01 (due 01-15).
    fn app() -> TestApp {
        let mut s = LibraryService::new(InMemoryStore::new());
        s.add_book(&by(), book(1, "Dune", "Frank Herbert")).unwrap();
        s.add_book(&by(), book(2, "Emma", "Jane Austen")).unwrap();
        s.add_member(
            &by(),
            Member::new(MemberId(1), "Alice", "alice@example.com").unwrap(),
        )
        .unwrap();
        s.lend_book(&by(), BookId(1), MemberId(1), date(2026, 1, 1))
            .unwrap();
        test_app(s, None)
    }

    /// Sends one request as the signed-in librarian. `body` is sent as JSON.
    async fn send(
        app: &TestApp,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, _, body) = send_as(app, Some(&app.cookie), method, uri, body).await;
        (status, body)
    }

    /// Sends one request with the given cookie (or none). Also returns the
    /// `Set-Cookie` header of the response, if any.
    async fn send_as(
        app: &TestApp,
        cookie: Option<&str>,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Option<String>, Value) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(cookie) = cookie {
            request = request.header("cookie", cookie);
        }
        let request = match body {
            Some(json) => request
                .header("content-type", "application/json")
                .body(Body::from(json.to_string())),
            None => request.body(Body::empty()),
        };
        let response = app.router.clone().oneshot(request.unwrap()).await.unwrap();
        let status = response.status();
        let set_cookie = response
            .headers()
            .get("set-cookie")
            .map(|v| v.to_str().unwrap().to_string());
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            set_cookie,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn get(app: &TestApp, uri: &str) -> (StatusCode, Value) {
        send(app, "GET", uri, None).await
    }

    async fn post(app: &TestApp, uri: &str, body: Value) -> (StatusCode, Value) {
        send(app, "POST", uri, Some(body)).await
    }

    /// Sends a raw body with the given content type, for malformed-input tests.
    async fn post_raw(
        app: &TestApp,
        uri: &str,
        content_type: &str,
        body: &str,
    ) -> (StatusCode, Value) {
        let request = Request::post(uri)
            .header("cookie", &app.cookie)
            .header("content-type", content_type)
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = app.router.clone().oneshot(request).await.unwrap();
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
    async fn unknown_route_is_a_json_404() {
        let (status, body) = get(&app(), "/api/nope").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "route_not_found");
    }

    #[tokio::test]
    async fn bad_path_and_query_values_are_json_400s() {
        let app = app();
        let (status, body) = get(&app, "/api/books/abc").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_path");
        let (status, body) = get(&app, "/api/loans/overdue?date=tomorrow").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_query");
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

    // ---------------- Writes

    fn new_book(id: u32) -> Value {
        json!({ "id": id, "title": "Clean Code", "author": "Robert C. Martin", "year": 2008, "pages": 464 })
    }

    #[tokio::test]
    async fn add_book_returns_201_and_the_book_is_listed() {
        let app = app();
        let (status, body) = post(&app, "/api/books", new_book(3)).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["title"], "Clean Code");
        assert_eq!(body["status"], "available");
        let (_, list) = get(&app, "/api/books").await;
        assert_eq!(list.as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn add_book_with_taken_id_is_409() {
        let (status, body) = post(&app(), "/api/books", new_book(1)).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"], "duplicate_book");
    }

    #[tokio::test]
    async fn add_book_runs_the_builder_rules() {
        let app = app();
        let mut zero_pages = new_book(3);
        zero_pages["pages"] = json!(0);
        let (status, body) = post(&app, "/api/books", zero_pages).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"], "invalid_pages");

        let mut blank_title = new_book(3);
        blank_title["title"] = json!("   ");
        let (status, body) = post(&app, "/api/books", blank_title).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"], "missing_field");
    }

    #[tokio::test]
    async fn bad_json_bodies_get_json_errors() {
        let app = app();
        let (status, body) = post_raw(&app, "/api/books", "application/json", "{ not json").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_json");

        let (status, body) = post(&app, "/api/books", json!({ "id": 3, "title": "X" })).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"], "invalid_json");

        let mut typo = new_book(3);
        typo["titel"] = json!("oops");
        let (status, _) = post(&app, "/api/books", typo).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

        let (status, body) = post_raw(&app, "/api/books", "text/plain", "hello").await;
        assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(body["error"], "invalid_json");
    }

    #[tokio::test]
    async fn remove_book_is_204_then_404() {
        let app = app();
        let (status, _) = send(&app, "DELETE", "/api/books/2", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = send(&app, "DELETE", "/api/books/2", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn cannot_remove_a_book_on_loan() {
        let (status, body) = send(&app(), "DELETE", "/api/books/1", None).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"], "book_still_borrowed");
    }

    #[tokio::test]
    async fn add_member_returns_201_or_422() {
        let app = app();
        let (status, body) = post(
            &app,
            "/api/members",
            json!({ "id": 2, "name": "Nimal", "email": "nimal@example.com" }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["name"], "Nimal");
        let (status, body) = post(
            &app,
            "/api/members",
            json!({ "id": 3, "name": "Bad", "email": "nope" }),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"], "invalid_email");
    }

    #[tokio::test]
    async fn lend_returns_201_with_due_date() {
        let app = app();
        let (status, body) = post(
            &app,
            "/api/loans",
            json!({ "book_id": 2, "member_id": 1, "date": "2026-03-01" }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["id"], 2);
        assert_eq!(body["due_date"], "2026-03-15");
        let (_, book) = get(&app, "/api/books/2").await;
        assert_eq!(book["status"], "borrowed");
    }

    #[tokio::test]
    async fn lend_errors_map_to_404_and_409() {
        let app = app();
        let (status, body) =
            post(&app, "/api/loans", json!({ "book_id": 1, "member_id": 1 })).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"], "book_already_borrowed");
        let (status, body) =
            post(&app, "/api/loans", json!({ "book_id": 2, "member_id": 9 })).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "member_not_found");
    }

    #[tokio::test]
    async fn return_closes_the_loan_once() {
        let app = app();
        let (status, body) =
            post(&app, "/api/loans/1/return", json!({ "date": "2026-01-10" })).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["return_date"], "2026-01-10");
        let (_, book) = get(&app, "/api/books/1").await;
        assert_eq!(book["status"], "available");

        let (status, body) = post(&app, "/api/loans/1/return", json!({})).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"], "loan_already_returned");
    }

    #[tokio::test]
    async fn return_without_date_uses_today() {
        let (status, body) = post(&app(), "/api/loans/1/return", json!({})).await;
        assert_eq!(status, StatusCode::OK);
        let today = chrono::Local::now().date_naive().to_string();
        assert_eq!(body["return_date"], today);
    }

    // ---------------- Book state

    #[tokio::test]
    async fn damage_then_repair_then_lose_a_book() {
        let app = app();
        let (status, body) = post(&app, "/api/books/2/damaged", json!({})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "damaged");
        let (_, body) = post(&app, "/api/books/2/repair", json!({})).await;
        assert_eq!(body["status"], "available");
        let (_, body) = post(&app, "/api/books/2/lost", json!({})).await;
        assert_eq!(body["status"], "lost");
    }

    #[tokio::test]
    async fn book_state_errors_are_json() {
        let app = app();
        let (status, body) = post(&app, "/api/books/1/lost", json!({})).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"], "book_still_borrowed");
        let (status, body) = post(&app, "/api/books/2/repair", json!({})).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"], "book_not_damaged");
        let (status, body) = post(&app, "/api/books/9/damaged", json!({})).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "book_not_found");
    }

    // ---------------- CORS

    /// The browser's "may I?" request sent before a cross-origin POST.
    async fn preflight(app: &TestApp, origin: &str) -> Option<String> {
        let request = Request::builder()
            .method("OPTIONS")
            .uri("/api/books")
            .header("origin", origin)
            .header("access-control-request-method", "POST")
            .header("access-control-request-headers", "content-type")
            .body(Body::empty())
            .unwrap();
        let response = app.router.clone().oneshot(request).await.unwrap();
        response
            .headers()
            .get("access-control-allow-origin")
            .map(|v| v.to_str().unwrap().to_string())
    }

    #[tokio::test]
    async fn dev_front_end_is_allowed() {
        assert_eq!(
            preflight(&app(), "http://localhost:5173").await.as_deref(),
            Some("http://localhost:5173")
        );
    }

    #[tokio::test]
    async fn other_websites_are_not_allowed() {
        assert_eq!(preflight(&app(), "https://evil.example").await, None);
    }

    // ---------------- Web UI

    /// A tiny "built front end": index.html plus one asset.
    fn built_ui() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("index.html"),
            "<!doctype html><title>Libris</title>",
        )
        .unwrap();
        std::fs::create_dir(dir.path().join("assets")).unwrap();
        std::fs::write(dir.path().join("assets/app.js"), "console.log('libris')").unwrap();
        dir
    }

    async fn get_text(app: &TestApp, uri: &str) -> (StatusCode, String, String) {
        let response = app
            .router
            .clone()
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let kind = response
            .headers()
            .get("content-type")
            .map(|v| v.to_str().unwrap().to_string())
            .unwrap_or_default();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, kind, String::from_utf8_lossy(&bytes).into_owned())
    }

    fn ui_app(dir: &Path) -> TestApp {
        test_app(LibraryService::new(InMemoryStore::new()), Some(dir))
    }

    #[tokio::test]
    async fn serves_the_built_ui_and_its_assets() {
        let dir = built_ui();
        let app = ui_app(dir.path());
        let (status, kind, body) = get_text(&app, "/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(kind.starts_with("text/html"));
        assert!(body.contains("<title>Libris</title>"));
        let (status, kind, _) = get_text(&app, "/assets/app.js").await;
        assert_eq!(status, StatusCode::OK);
        assert!(kind.contains("javascript"));
    }

    #[tokio::test]
    async fn browser_routes_get_index_html() {
        let dir = built_ui();
        let app = ui_app(dir.path());
        let (status, kind, body) = get_text(&app, "/books?book=6").await;
        // 200, not 404: /books is a real page of the app, rendered in the browser.
        assert_eq!(status, StatusCode::OK);
        assert!(kind.starts_with("text/html"));
        assert!(body.contains("<title>Libris</title>"));
    }

    #[tokio::test]
    async fn the_api_still_answers_under_api() {
        let dir = built_ui();
        let app = ui_app(dir.path());
        let (status, body) = get(&app, "/api/books").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!([]));
        // An unknown API URL is a JSON 404, never the web page.
        let (status, body) = get(&app, "/api/nope").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "route_not_found");
    }

    #[tokio::test]
    async fn without_a_ui_other_paths_are_json_404s() {
        let (status, body) = get(&app(), "/books").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "route_not_found");
    }

    // ---------------- Signing in

    /// The `name=value` part of a `Set-Cookie` header, as the browser would
    /// send it back.
    fn cookie_pair(set_cookie: &str) -> String {
        set_cookie.split(';').next().unwrap().to_string()
    }

    #[tokio::test]
    async fn library_routes_need_a_session() {
        let app = app();
        for uri in [
            "/api/books",
            "/api/members",
            "/api/loans",
            "/api/loans/overdue",
        ] {
            let (status, _, body) = send_as(&app, None, "GET", uri, None).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
            assert_eq!(body["error"], "unauthenticated");
        }
        let forged = format!("{}={}", auth::COOKIE, "0".repeat(64));
        let (status, _, _) = send_as(&app, Some(&forged), "GET", "/api/books", None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        // A write is refused before it reaches the library.
        let (status, _, _) =
            send_as(&app, None, "POST", "/api/books/2/lost", Some(json!({}))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(get(&app, "/api/books/2").await.1["status"], "available");
    }

    #[tokio::test]
    async fn health_and_unknown_urls_do_not_need_a_session() {
        let app = app();
        let (status, _, _) = send_as(&app, None, "GET", "/api/health", None).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, body) = send_as(&app, None, "GET", "/api/nope", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "route_not_found");
    }

    #[tokio::test]
    async fn signing_in_sets_a_protective_cookie_that_opens_the_library() {
        let app = app();
        let login = json!({"username": "Librarian", "password": PASSWORD});
        let (status, set_cookie, body) =
            send_as(&app, None, "POST", "/api/login", Some(login)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({"username": "librarian"}));
        let set_cookie = set_cookie.unwrap();
        for part in ["HttpOnly", "Secure", "SameSite=Strict", "Path=/"] {
            assert!(set_cookie.contains(part), "{part} missing");
        }

        let cookie = cookie_pair(&set_cookie);
        let (status, _, _) = send_as(&app, Some(&cookie), "GET", "/api/books", None).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, body) = send_as(&app, Some(&cookie), "GET", "/api/me", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["username"], "librarian");
    }

    #[tokio::test]
    async fn a_wrong_password_gets_no_cookie() {
        let app = app();
        for login in [
            json!({"username": "librarian", "password": "not the password"}),
            json!({"username": "nobody", "password": PASSWORD}),
        ] {
            let (status, set_cookie, body) =
                send_as(&app, None, "POST", "/api/login", Some(login)).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
            assert_eq!(body["error"], "invalid_credentials");
            assert_eq!(set_cookie, None);
        }
    }

    #[tokio::test]
    async fn signing_out_ends_the_session_on_the_server() {
        let app = app();
        let (status, set_cookie, _) =
            send_as(&app, Some(&app.cookie), "POST", "/api/logout", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert!(set_cookie.unwrap().contains("Max-Age=0"));

        // A copy of the old cookie no longer works.
        let (status, _, _) = send_as(&app, Some(&app.cookie), "GET", "/api/books", None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _, _) = send_as(&app, Some(&app.cookie), "GET", "/api/me", None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        // Signing out again, or without a cookie, is harmless.
        let (status, _, _) = send_as(&app, None, "POST", "/api/logout", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }

    // ---------------- API tokens

    /// Sends one request with `Authorization: <authorization>` and no cookie
    /// (or with `cookie`, when given).
    async fn send_with(
        app: &TestApp,
        authorization: &str,
        cookie: Option<&str>,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", authorization);
        if let Some(cookie) = cookie {
            request = request.header("cookie", cookie);
        }
        let request = match body {
            Some(json) => request
                .header("content-type", "application/json")
                .body(Body::from(json.to_string())),
            None => request.body(Body::empty()),
        };
        let response = app.router.clone().oneshot(request.unwrap()).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[tokio::test]
    async fn an_api_token_works_like_a_session() {
        let app = app();
        let bearer = format!("Bearer {}", app.token);
        let (status, body) = send_with(&app, &bearer, None, "GET", "/api/books", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body.as_array().unwrap().len(), 2);
        let (status, _) = send_with(
            &app,
            &bearer,
            None,
            "POST",
            "/api/books/2/damaged",
            Some(json!({})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (_, me) = send_with(&app, &bearer, None, "GET", "/api/me", None).await;
        assert_eq!(me, json!({"username": "librarian"}));
    }

    #[tokio::test]
    async fn a_read_only_token_reads_but_cannot_change_anything() {
        let app = app();
        let bearer = format!("Bearer {}", app.read_only_token);
        let (status, _) = send_with(&app, &bearer, None, "GET", "/api/loans", None).await;
        assert_eq!(status, StatusCode::OK);
        let (status, body) = send_with(
            &app,
            &bearer,
            None,
            "POST",
            "/api/books/2/lost",
            Some(json!({})),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"], "token_read_only");
        let (status, _) = send_with(&app, &bearer, None, "DELETE", "/api/books/2", None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        // Nothing changed.
        assert_eq!(get(&app, "/api/books/2").await.1["status"], "available");
        let (_, me) = send_with(&app, &bearer, None, "GET", "/api/me", None).await;
        assert_eq!(me, json!({"username": "librarian", "read_only": true}));
    }

    #[tokio::test]
    async fn a_bad_authorization_header_is_refused_even_with_a_good_cookie() {
        let app = app();
        let made_up = format!("Bearer lbr_{}", "0".repeat(64));
        for authorization in [made_up.as_str(), "Bearer not-a-token", "Basic dXNlcjpwdw=="] {
            let (status, body) = send_with(
                &app,
                authorization,
                Some(&app.cookie),
                "GET",
                "/api/books",
                None,
            )
            .await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{authorization}");
            assert_eq!(body["error"], "unauthenticated");
        }
    }

    // ---------------- MCP over HTTP

    /// Sends one MCP (JSON-RPC) request to `/api/mcp`. `credential` is a
    /// header to sign in with, such as `("cookie", ...)` or
    /// `("authorization", "Bearer lbr_...")`; `None` sends none.
    async fn mcp(
        app: &TestApp,
        credential: Option<(&str, &str)>,
        host: &str,
        method: &str,
        params: Value,
    ) -> (StatusCode, Value) {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let mut request = Request::post("/api/mcp")
            .header("host", host)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream");
        if let Some((name, value)) = credential {
            request = request.header(name, value);
        }
        let request = request.body(Body::from(body.to_string())).unwrap();
        let response = app.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    fn tool_names(reply: &Value) -> Vec<String> {
        let mut names: Vec<String> = reply["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn mcp_over_http_needs_a_sign_in() {
        let app = app();
        let (status, body) = mcp(&app, None, "localhost", "tools/list", json!({})).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "unauthenticated");
    }

    #[tokio::test]
    async fn a_signed_in_agent_gets_every_tool_on_the_shared_library() {
        let app = app();
        let bearer = format!("Bearer {}", app.token);
        let credential = Some(("authorization", bearer.as_str()));

        let (status, reply) = mcp(&app, credential, "localhost", "tools/list", json!({})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(tool_names(&reply).len(), 14);

        let call = json!({"name": "mark_book_damaged", "arguments": {"book_id": 2}});
        let (_, reply) = mcp(&app, credential, "localhost", "tools/call", call).await;
        assert_eq!(reply["result"]["structuredContent"]["status"], "damaged");
        // The web API sees the change: MCP and the API share one library.
        assert_eq!(get(&app, "/api/books/2").await.1["status"], "damaged");

        // A session cookie works too, like on every other API route.
        let cookie = Some(("cookie", app.cookie.as_str()));
        let (status, _) = mcp(&app, cookie, "localhost", "tools/list", json!({})).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn a_read_only_token_sees_and_calls_only_the_read_only_tools() {
        let app = app();
        let bearer = format!("Bearer {}", app.read_only_token);
        let credential = Some(("authorization", bearer.as_str()));

        let (_, reply) = mcp(&app, credential, "localhost", "tools/list", json!({})).await;
        assert_eq!(
            tool_names(&reply),
            [
                "get_book",
                "library_summary",
                "list_loans",
                "list_members",
                "recent_activity",
                "search_books"
            ]
        );

        let read = json!({"name": "library_summary", "arguments": {}});
        let (_, reply) = mcp(&app, credential, "localhost", "tools/call", read).await;
        assert_eq!(reply["result"]["structuredContent"]["books"], 2);

        let write = json!({"name": "mark_book_lost", "arguments": {"book_id": 2}});
        let (_, reply) = mcp(&app, credential, "localhost", "tools/call", write).await;
        assert!(
            reply["error"]["message"]
                .as_str()
                .unwrap()
                .contains("read-only")
        );
        assert_eq!(get(&app, "/api/books/2").await.1["status"], "available");
    }

    // ---------------- The audit log

    #[tokio::test]
    async fn the_audit_log_names_whoever_made_each_change() {
        let app = app();
        // A librarian through the web UI (session cookie)...
        post(&app, "/api/books/2/damaged", json!({})).await;
        // ...a program with one of their API tokens...
        let bearer = format!("Bearer {}", app.token);
        send_with(
            &app,
            &bearer,
            None,
            "POST",
            "/api/books/2/repair",
            Some(json!({})),
        )
        .await;
        // ...and an agent through MCP over HTTP with the same token.
        let call = json!({"name": "mark_book_lost", "arguments": {"book_id": 2}});
        mcp(
            &app,
            Some(("authorization", &bearer)),
            "localhost",
            "tools/call",
            call,
        )
        .await;

        let (status, events) = get(&app, "/api/events?limit=3").await;
        assert_eq!(status, StatusCode::OK);
        let rows: Vec<(String, String)> = events
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["actor"].as_str().unwrap().into(),
                    e["action"].as_str().unwrap().into(),
                )
            })
            .collect();
        let script = "librarian (token \"script\")".to_string();
        assert_eq!(
            rows,
            [
                (script.clone(), "book.lost".to_string()),
                (script, "book.repaired".to_string()),
                ("librarian".to_string(), "book.damaged".to_string()),
            ]
        );
        assert!(events[0]["at"].as_str().unwrap().ends_with('Z'));
    }

    #[tokio::test]
    async fn the_audit_log_needs_a_sign_in_like_the_library() {
        let app = app();
        let (status, _, _) = send_as(&app, None, "GET", "/api/events", None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn mcp_refuses_requests_for_another_host_name() {
        // DNS rebinding: a page on evil.example making the browser call a
        // server on this machine still carries "Host: evil.example".
        let app = app();
        let credential = Some(("cookie", app.cookie.as_str()));
        let (status, _) = mcp(&app, credential, "evil.example", "tools/list", json!({})).await;
        assert!(status.is_client_error(), "{status}");
    }
}
