//! What the MCP tools return. Unlike the web API's DTOs, these are shaped for
//! a language model: related facts are joined in (a book comes with who has
//! it and when it is due), so the agent can answer in one call instead of
//! several. Every `///` comment on a field becomes part of the JSON schema the
//! model reads, so they are written for it.

use chrono::NaiveDate;
use libris::domain::book::{Book, BookStatus};
use libris::domain::loan::Loan;
use libris::domain::member::Member;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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

/// A book's state. Also accepted as a filter by `search_books`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// On the shelf, can be lent.
    Available,
    /// Lent to a member right now.
    Borrowed,
    /// Needs repair; cannot be lent until repaired.
    Damaged,
    /// Marked as lost; cannot be lent.
    Lost,
}

impl From<BookStatus> for Status {
    fn from(status: BookStatus) -> Self {
        match status {
            BookStatus::Available => Status::Available,
            BookStatus::Borrowed => Status::Borrowed,
            BookStatus::Damaged => Status::Damaged,
            BookStatus::Lost => Status::Lost,
        }
    }
}

/// Who has a book right now.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Borrower {
    pub member_id: u32,
    pub name: String,
    pub loan_id: u32,
    /// When the book must be back (YYYY-MM-DD).
    pub due_date: NaiveDate,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BookView {
    pub id: u32,
    pub title: String,
    pub author: String,
    pub year: u16,
    pub pages: u16,
    pub status: Status,
    /// Present only while the book is on loan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub borrower: Option<Borrower>,
}

impl BookView {
    pub fn new(book: &Book, borrower: Option<Borrower>) -> Self {
        Self {
            id: book.id().0,
            title: book.title().to_string(),
            author: book.author().to_string(),
            year: book.year(),
            pages: book.pages(),
            status: book.status().into(),
            borrower,
        }
    }
}

/// The result of `search_books`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct BookList {
    /// How many books matched, before `limit` was applied.
    pub total: usize,
    /// The matching books, ordered by ID, at most `limit` of them.
    pub books: Vec<BookView>,
}

/// A loan's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LoanStatus {
    /// Not returned yet, and not past its due date.
    Open,
    /// Not returned yet, and past its due date.
    Overdue,
    /// Returned.
    Returned,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LoanView {
    pub loan_id: u32,
    pub book_id: u32,
    pub book_title: String,
    pub member_id: u32,
    pub member_name: String,
    pub status: LoanStatus,
    pub loan_date: NaiveDate,
    pub due_date: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub return_date: Option<NaiveDate>,
    /// For overdue loans: how many days past the due date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days_overdue: Option<i64>,
}

impl LoanView {
    pub fn new(
        loan: &Loan,
        book_title: String,
        member_name: String,
        days_overdue: Option<i64>,
    ) -> Self {
        let status = match (loan.return_date(), days_overdue) {
            (Some(_), _) => LoanStatus::Returned,
            (None, Some(_)) => LoanStatus::Overdue,
            (None, None) => LoanStatus::Open,
        };
        Self {
            loan_id: loan.id().0,
            book_id: loan.book_id().0,
            book_title,
            member_id: loan.member_id().0,
            member_name,
            status,
            loan_date: loan.loan_date(),
            due_date: loan.due_date(),
            return_date: loan.return_date(),
            days_overdue,
        }
    }
}

/// The result of `get_book`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct BookDetails {
    pub book: BookView,
    /// Every loan of this book, newest first.
    pub loans: Vec<LoanView>,
}

/// The result of `list_loans`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct LoanList {
    /// The date "overdue" was judged against (YYYY-MM-DD).
    pub as_of: NaiveDate,
    pub total: usize,
    /// Overdue loans first (most days late first), then open loans by due
    /// date, then returned loans, most recent first.
    pub loans: Vec<LoanView>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MemberView {
    pub id: u32,
    pub name: String,
    pub email: String,
    /// How many books this member may have at once.
    pub borrow_limit: u8,
    /// Books they have right now.
    pub open_loans: usize,
    /// Of those, how many are past their due date.
    pub overdue_loans: usize,
}

impl MemberView {
    pub fn new(member: &Member, open_loans: usize, overdue_loans: usize) -> Self {
        Self {
            id: member.id().0,
            name: member.name().to_string(),
            email: member.email().to_string(),
            borrow_limit: member.borrow_limit(),
            open_loans,
            overdue_loans,
        }
    }
}

/// The result of `list_members`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct MemberList {
    pub members: Vec<MemberView>,
}

/// The result of `remove_book`: what was removed.
#[derive(Debug, Serialize, JsonSchema)]
pub struct RemovedBook {
    pub id: u32,
    pub title: String,
}
