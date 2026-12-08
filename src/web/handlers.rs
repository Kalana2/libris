//! Request handlers. Each one locks the shared service, calls it, and turns
//! the result into JSON. No business rules live here.

use std::sync::{MutexGuard, PoisonError};

use axum::Json;
use axum::extract::{Path, Query, State};
use chrono::NaiveDate;
use libris::domain::book::BookId;
use libris::domain::loan::LoanId;
use libris::repository::{BookRepository, LoanRepository, MemberRepository};
use libris::service::library::LibraryService;
use serde::Deserialize;
use serde_json::{Value, json};

use super::AppState;
use super::dto::{BookDto, LoanDto, MemberDto, OverdueDto};
use super::error::ApiError;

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
    Query(query): Query<BookQuery>,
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
    Path(id): Path<u32>,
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
    Path(id): Path<u32>,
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
    Query(query): Query<DateQuery>,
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
