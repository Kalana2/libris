//! Request handlers. Each one locks the shared service, calls it, and turns
//! the result into JSON. No business rules live here.

use std::sync::{MutexGuard, PoisonError};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::NaiveDate;
use libris::domain::book::{Book, BookId};
use libris::domain::loan::LoanId;
use libris::domain::member::{Member, MemberId};
use libris::repository::{BookRepository, LoanRepository, MemberRepository};
use libris::service::library::LibraryService;
use serde::Deserialize;
use serde_json::{Value, json};

use super::AppState;
use super::dto::{BookDto, LoanDto, MemberDto, OverdueDto};
use super::error::ApiError;
use super::extract::{AppJson, AppPath, AppQuery};

/// Locks the shared service.
///
/// A lock is "poisoned" if a thread panicked while holding it. Libris code
/// does not panic, and every repository write replaces a whole value, so the
/// data is still consistent and we keep going instead of panicking again.
fn lock<B, M, L>(state: &AppState<B, M, L>) -> MutexGuard<'_, LibraryService<B, M, L>>
where
    B: BookRepository,
    M: MemberRepository,
    L: LoanRepository,
{
    state.lock().unwrap_or_else(PoisonError::into_inner)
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
pub async fn list_books<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppQuery(query): AppQuery<BookQuery>,
) -> Json<Vec<BookDto>>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let service = lock(&state);
    let search = query.q.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let books = match search {
        Some(text) => service.find_books(text),
        None => service.list_books(),
    };
    Json(books.into_iter().map(BookDto::from).collect())
}

/// `GET /api/books/{id}`
pub async fn get_book<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppPath(id): AppPath<u32>,
) -> Result<Json<BookDto>, ApiError>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let service = lock(&state);
    let book = service.get_book(BookId(id))?;
    Ok(Json(BookDto::from(book)))
}

/// `GET /api/members`
pub async fn list_members<B, M, L>(State(state): State<AppState<B, M, L>>) -> Json<Vec<MemberDto>>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let service = lock(&state);
    Json(
        service
            .list_members()
            .into_iter()
            .map(MemberDto::from)
            .collect(),
    )
}

/// `GET /api/loans`
pub async fn list_loans<B, M, L>(State(state): State<AppState<B, M, L>>) -> Json<Vec<LoanDto>>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let service = lock(&state);
    Json(service.loans().into_iter().map(LoanDto::from).collect())
}

/// `GET /api/loans/{id}`
pub async fn get_loan<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppPath(id): AppPath<u32>,
) -> Result<Json<LoanDto>, ApiError>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let service = lock(&state);
    let loan = service.get_loan(LoanId(id))?;
    Ok(Json(LoanDto::from(loan)))
}

#[derive(Debug, Deserialize)]
pub struct DateQuery {
    date: Option<NaiveDate>,
}

/// `GET /api/loans/overdue`, or `?date=YYYY-MM-DD` to check another day.
pub async fn overdue_loans<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppQuery(query): AppQuery<DateQuery>,
) -> Json<Vec<OverdueDto>>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let service = lock(&state);
    let today = date_or_today(query.date);
    Json(
        service
            .overdue_loans(today)
            .into_iter()
            .map(|(loan, days)| OverdueDto::new(loan, days))
            .collect(),
    )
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
pub async fn add_book<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppJson(new): AppJson<NewBook>,
) -> Result<(StatusCode, Json<BookDto>), ApiError>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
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
    lock(&state).add_book(book)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// `DELETE /api/books/{id}`: 204 with no body. A book on loan is refused.
pub async fn remove_book<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppPath(id): AppPath<u32>,
) -> Result<StatusCode, ApiError>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    lock(&state).remove_book(BookId(id))?;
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
pub async fn add_member<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppJson(new): AppJson<NewMember>,
) -> Result<(StatusCode, Json<MemberDto>), ApiError>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let member = Member::new(MemberId(new.id), new.name, new.email)?;
    let dto = MemberDto::from(&member);
    lock(&state).add_member(member)?;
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
pub async fn lend_book<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppJson(new): AppJson<NewLoan>,
) -> Result<(StatusCode, Json<LoanDto>), ApiError>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let mut service = lock(&state);
    let id = service.lend_book(
        BookId(new.book_id),
        MemberId(new.member_id),
        date_or_today(new.date),
    )?;
    let loan = service.get_loan(id)?;
    Ok((StatusCode::CREATED, Json(LoanDto::from(loan))))
}

/// Body of `POST /api/loans/{id}/return`. Send `{}` to return it today.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReturnLoan {
    date: Option<NaiveDate>,
}

/// `POST /api/loans/{id}/return`: 200 with the closed loan.
pub async fn return_book<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppPath(id): AppPath<u32>,
    AppJson(body): AppJson<ReturnLoan>,
) -> Result<Json<LoanDto>, ApiError>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let mut service = lock(&state);
    service.return_book(LoanId(id), date_or_today(body.date))?;
    let loan = service.get_loan(LoanId(id))?;
    Ok(Json(LoanDto::from(loan)))
}

/// `POST /api/books/{id}/lost`: 200 with the updated book.
pub async fn mark_lost<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppPath(id): AppPath<u32>,
) -> Result<Json<BookDto>, ApiError>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let mut service = lock(&state);
    service.mark_book_lost(BookId(id))?;
    Ok(Json(BookDto::from(service.get_book(BookId(id))?)))
}

/// `POST /api/books/{id}/damaged`: 200 with the updated book.
pub async fn mark_damaged<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppPath(id): AppPath<u32>,
) -> Result<Json<BookDto>, ApiError>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let mut service = lock(&state);
    service.mark_book_damaged(BookId(id))?;
    Ok(Json(BookDto::from(service.get_book(BookId(id))?)))
}

/// `POST /api/books/{id}/repair`: 200 with the updated book.
pub async fn repair<B, M, L>(
    State(state): State<AppState<B, M, L>>,
    AppPath(id): AppPath<u32>,
) -> Result<Json<BookDto>, ApiError>
where
    B: BookRepository + Send + 'static,
    M: MemberRepository + Send + 'static,
    L: LoanRepository + Send + 'static,
{
    let mut service = lock(&state);
    service.repair_book(BookId(id))?;
    Ok(Json(BookDto::from(service.get_book(BookId(id))?)))
}
