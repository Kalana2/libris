//! The JSON shapes the API sends. They live in the web layer, not in the
//! domain, so the domain stays free of serde and the wire format can change
//! without touching `Book`, `Member` or `Loan`.

use chrono::NaiveDate;
use libris::domain::book::{Book, BookStatus};
use libris::domain::loan::Loan;
use libris::domain::member::Member;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct BookDto {
    id: u32,
    title: String,
    author: String,
    year: u16,
    pages: u16,
    status: &'static str,
}

impl From<&Book> for BookDto {
    fn from(book: &Book) -> Self {
        Self {
            id: book.id().0,
            title: book.title().to_string(),
            author: book.author().to_string(),
            year: book.year(),
            pages: book.pages(),
            status: status_name(book.status()),
        }
    }
}

/// The API's names for the book states, fixed here so renaming a domain
/// variant never silently changes the API.
fn status_name(status: BookStatus) -> &'static str {
    match status {
        BookStatus::Available => "available",
        BookStatus::Borrowed => "borrowed",
        BookStatus::Lost => "lost",
        BookStatus::Damaged => "damaged",
    }
}

#[derive(Debug, Serialize)]
pub struct MemberDto {
    id: u32,
    name: String,
    email: String,
    borrow_limit: u8,
}

impl From<&Member> for MemberDto {
    fn from(member: &Member) -> Self {
        Self {
            id: member.id().0,
            name: member.name().to_string(),
            email: member.email().to_string(),
            borrow_limit: member.borrow_limit(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct LoanDto {
    id: u32,
    book_id: u32,
    member_id: u32,
    loan_date: NaiveDate,
    due_date: NaiveDate,
    return_date: Option<NaiveDate>,
}

impl From<&Loan> for LoanDto {
    fn from(loan: &Loan) -> Self {
        Self {
            id: loan.id().0,
            book_id: loan.book_id().0,
            member_id: loan.member_id().0,
            loan_date: loan.loan_date(),
            due_date: loan.due_date(),
            return_date: loan.return_date(),
        }
    }
}

/// A loan plus how many days it is late. `flatten` puts the loan's fields
/// at the top level instead of nesting them under `"loan"`.
#[derive(Debug, Serialize)]
pub struct OverdueDto {
    #[serde(flatten)]
    loan: LoanDto,
    days_overdue: i64,
}

impl OverdueDto {
    pub fn new(loan: &Loan, days_overdue: i64) -> Self {
        Self {
            loan: LoanDto::from(loan),
            days_overdue,
        }
    }
}
