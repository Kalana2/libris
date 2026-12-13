//! Request handlers. Each one locks the shared service, calls it, and turns
//! the result into JSON. No business rules live here.

use std::sync::{MutexGuard, PoisonError};

use axum::Extension;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::NaiveDate;
use libris::domain::book::{Book, BookId};
use libris::domain::event::{Actor, Origin};
use libris::domain::loan::LoanId;
use libris::domain::member::{Member, MemberId};
use libris::repository::Store;
use libris::service::library::LibraryService;
use serde::Deserialize;
use serde_json::{Value, json};

use super::AppState;
use super::dto::{BookDto, EventDto, LoanDto, MemberDto, OverdueDto};
use super::error::ApiError;
use super::extract::{AppJson, AppPath, AppQuery};

/// Locks the shared service.
///
/// A lock is "poisoned" if a thread panicked while holding it. Libris code
/// does not panic, and every repository write replaces a whole value, so the
/// data is still consistent and we keep going instead of panicking again.
fn lock<S>(state: &AppState<S>) -> MutexGuard<'_, LibraryService<S>>
where
    S: Store,
{
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Who made this change, and when. The actor is put on the request by the
/// sign-in middleware (`auth::require_auth`): a write cannot reach a handler
/// without one, so every change in the audit log names a real person.
fn origin(actor: Actor) -> Origin {
    Origin::new(actor, chrono::Utc::now().timestamp())
}

/// Today's date from the clock, unless the request gives one.
fn date_or_today(date: Option<NaiveDate>) -> NaiveDate {
    date.unwrap_or_else(|| chrono::Local::now().date_naive())
}

/// Any URL that matches no route.
pub async fn route_not_found() -> ApiError {
    ApiError::route_not_found()
}

pub async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

#[derive(Debug, Deserialize)]
pub struct BookQuery {
    q: Option<String>,
}

/// `GET /api/books`, or `GET /api/books?q=text` to search title and author.
pub async fn list_books<S>(
    State(state): State<AppState<S>>,
    AppQuery(query): AppQuery<BookQuery>,
) -> Result<Json<Vec<BookDto>>, ApiError>
where
    S: Store + Send + 'static,
{
    let service = lock(&state);
    let search = query.q.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let books = match search {
        Some(text) => service.find_books(text)?,
        None => service.list_books()?,
    };
    Ok(Json(books.iter().map(BookDto::from).collect()))
}

/// `GET /api/books/{id}`
pub async fn get_book<S>(
    State(state): State<AppState<S>>,
    AppPath(id): AppPath<u32>,
) -> Result<Json<BookDto>, ApiError>
where
    S: Store + Send + 'static,
{
    let service = lock(&state);
    let book = service.get_book(BookId(id))?;
    Ok(Json(BookDto::from(&book)))
}

/// `GET /api/members`
pub async fn list_members<S>(
    State(state): State<AppState<S>>,
) -> Result<Json<Vec<MemberDto>>, ApiError>
where
    S: Store + Send + 'static,
{
    let service = lock(&state);
    let members = service.list_members()?;
    Ok(Json(members.iter().map(MemberDto::from).collect()))
}

/// `GET /api/loans`
pub async fn list_loans<S>(State(state): State<AppState<S>>) -> Result<Json<Vec<LoanDto>>, ApiError>
where
    S: Store + Send + 'static,
{
    let service = lock(&state);
    let loans = service.loans()?;
    Ok(Json(loans.iter().map(LoanDto::from).collect()))
}

/// `GET /api/loans/{id}`
pub async fn get_loan<S>(
    State(state): State<AppState<S>>,
    AppPath(id): AppPath<u32>,
) -> Result<Json<LoanDto>, ApiError>
where
    S: Store + Send + 'static,
{
    let service = lock(&state);
    let loan = service.get_loan(LoanId(id))?;
    Ok(Json(LoanDto::from(&loan)))
}

#[derive(Debug, Deserialize)]
pub struct DateQuery {
    date: Option<NaiveDate>,
}

/// `GET /api/loans/overdue`, or `?date=YYYY-MM-DD` to check another day.
pub async fn overdue_loans<S>(
    State(state): State<AppState<S>>,
    AppQuery(query): AppQuery<DateQuery>,
) -> Result<Json<Vec<OverdueDto>>, ApiError>
where
    S: Store + Send + 'static,
{
    let service = lock(&state);
    let today = date_or_today(query.date);
    let overdue = service.overdue_loans(today)?;
    Ok(Json(
        overdue
            .into_iter()
            .map(|(loan, days)| OverdueDto::new(&loan, days))
            .collect(),
    ))
}

// ---------------------------------------------------------------------------
// Writes. Request bodies are validated by the same domain code the CLI uses
// (`Book::builder()`, `Member::new`, `LibraryService`), never here.
// ---------------------------------------------------------------------------

/// Body of `POST /api/books`. Unknown fields are rejected, so a typo such as
/// `"titel"` fails loudly instead of being ignored.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewBook {
    id: u32,
    title: String,
    author: String,
    year: u16,
    pages: u16,
}

/// `POST /api/books`: 201 with the new book.
pub async fn add_book<S>(
    State(state): State<AppState<S>>,
    Extension(actor): Extension<Actor>,
    AppJson(new): AppJson<NewBook>,
) -> Result<(StatusCode, Json<BookDto>), ApiError>
where
    S: Store + Send + 'static,
{
    // Validate before taking the lock, so other requests are not kept waiting.
    let book = Book::builder()
        .id(BookId(new.id))
        .title(new.title)
        .author(new.author)
        .year(new.year)
        .pages(new.pages)
        .build()?;
    let dto = BookDto::from(&book);
    lock(&state).add_book(&origin(actor), book)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// `DELETE /api/books/{id}`: 204 with no body. A book on loan is refused.
pub async fn remove_book<S>(
    State(state): State<AppState<S>>,
    Extension(actor): Extension<Actor>,
    AppPath(id): AppPath<u32>,
) -> Result<StatusCode, ApiError>
where
    S: Store + Send + 'static,
{
    lock(&state).remove_book(&origin(actor), BookId(id))?;
    Ok(StatusCode::NO_CONTENT)
}

/// Body of `POST /api/members`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewMember {
    id: u32,
    name: String,
    email: String,
}

/// `POST /api/members`: 201 with the new member.
pub async fn add_member<S>(
    State(state): State<AppState<S>>,
    Extension(actor): Extension<Actor>,
    AppJson(new): AppJson<NewMember>,
) -> Result<(StatusCode, Json<MemberDto>), ApiError>
where
    S: Store + Send + 'static,
{
    let member = Member::new(MemberId(new.id), new.name, new.email)?;
    let dto = MemberDto::from(&member);
    lock(&state).add_member(&origin(actor), member)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// Body of `POST /api/loans`. `date` is optional and defaults to today.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewLoan {
    book_id: u32,
    member_id: u32,
    date: Option<NaiveDate>,
}

/// `POST /api/loans`: lends a book, 201 with the new loan.
pub async fn lend_book<S>(
    State(state): State<AppState<S>>,
    Extension(actor): Extension<Actor>,
    AppJson(new): AppJson<NewLoan>,
) -> Result<(StatusCode, Json<LoanDto>), ApiError>
where
    S: Store + Send + 'static,
{
    let mut service = lock(&state);
    let id = service.lend_book(
        &origin(actor),
        BookId(new.book_id),
        MemberId(new.member_id),
        date_or_today(new.date),
    )?;
    let loan = service.get_loan(id)?;
    Ok((StatusCode::CREATED, Json(LoanDto::from(&loan))))
}

/// Body of `POST /api/loans/{id}/return`. Send `{}` to return it today.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReturnLoan {
    date: Option<NaiveDate>,
}

/// `POST /api/loans/{id}/return`: 200 with the closed loan.
pub async fn return_book<S>(
    State(state): State<AppState<S>>,
    Extension(actor): Extension<Actor>,
    AppPath(id): AppPath<u32>,
    AppJson(body): AppJson<ReturnLoan>,
) -> Result<Json<LoanDto>, ApiError>
where
    S: Store + Send + 'static,
{
    let mut service = lock(&state);
    service.return_book(&origin(actor), LoanId(id), date_or_today(body.date))?;
    let loan = service.get_loan(LoanId(id))?;
    Ok(Json(LoanDto::from(&loan)))
}

/// `POST /api/books/{id}/lost`: 200 with the updated book.
pub async fn mark_lost<S>(
    State(state): State<AppState<S>>,
    Extension(actor): Extension<Actor>,
    AppPath(id): AppPath<u32>,
) -> Result<Json<BookDto>, ApiError>
where
    S: Store + Send + 'static,
{
    let mut service = lock(&state);
    service.mark_book_lost(&origin(actor), BookId(id))?;
    Ok(Json(BookDto::from(&service.get_book(BookId(id))?)))
}

/// `POST /api/books/{id}/damaged`: 200 with the updated book.
pub async fn mark_damaged<S>(
    State(state): State<AppState<S>>,
    Extension(actor): Extension<Actor>,
    AppPath(id): AppPath<u32>,
) -> Result<Json<BookDto>, ApiError>
where
    S: Store + Send + 'static,
{
    let mut service = lock(&state);
    service.mark_book_damaged(&origin(actor), BookId(id))?;
    Ok(Json(BookDto::from(&service.get_book(BookId(id))?)))
}

/// `POST /api/books/{id}/repair`: 200 with the updated book.
pub async fn repair<S>(
    State(state): State<AppState<S>>,
    Extension(actor): Extension<Actor>,
    AppPath(id): AppPath<u32>,
) -> Result<Json<BookDto>, ApiError>
where
    S: Store + Send + 'static,
{
    let mut service = lock(&state);
    service.repair_book(&origin(actor), BookId(id))?;
    Ok(Json(BookDto::from(&service.get_book(BookId(id))?)))
}

#[derive(Debug, Deserialize)]
pub struct EventQuery {
    limit: Option<usize>,
}

/// `GET /api/events`, or `?limit=N`: the audit log, newest first (20 by
/// default, at most 200).
pub async fn list_events<S>(
    State(state): State<AppState<S>>,
    AppQuery(query): AppQuery<EventQuery>,
) -> Result<Json<Vec<EventDto>>, ApiError>
where
    S: Store + Send + 'static,
{
    let limit = query.limit.unwrap_or(20).clamp(1, 200);
    let events = lock(&state).recent_events(limit)?;
    Ok(Json(events.iter().map(EventDto::from).collect()))
}
