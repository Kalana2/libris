//! Records: how entities look in storage (the JSON files and the SQLite
//! tables). Shared by every store that saves to disk, so a stored value is
//! turned back into an entity in one place only: through the builder,
//! `Member::new` and `Loan::new`, which reject bad data exactly like bad
//! user input.
//!
//! Private to `repository/`, so the domain never depends on a storage format.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::domain::book::{Book, BookId, BookStatus};
use crate::domain::error::LibrisError;
use crate::domain::event::{Action, Event};
use crate::domain::loan::{Loan, LoanId};
use crate::domain::member::{Member, MemberId};

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct BookRecord {
    pub(super) id: u32,
    pub(super) title: String,
    pub(super) author: String,
    pub(super) year: u16,
    pub(super) pages: u16,
    pub(super) status: StatusRecord,
}

/// The on-disk names of the book states, independent of the domain enum.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum StatusRecord {
    Available,
    Borrowed,
    Lost,
    Damaged,
}

impl StatusRecord {
    /// The stored name, as in the JSON files and the `status` column.
    pub(super) fn as_str(&self) -> &'static str {
        match self {
            StatusRecord::Available => "available",
            StatusRecord::Borrowed => "borrowed",
            StatusRecord::Lost => "lost",
            StatusRecord::Damaged => "damaged",
        }
    }

    /// The opposite of `as_str`. `None` for a name Libris does not know.
    pub(super) fn parse(name: &str) -> Option<Self> {
        match name {
            "available" => Some(StatusRecord::Available),
            "borrowed" => Some(StatusRecord::Borrowed),
            "lost" => Some(StatusRecord::Lost),
            "damaged" => Some(StatusRecord::Damaged),
            _ => None,
        }
    }
}

impl From<BookStatus> for StatusRecord {
    fn from(status: BookStatus) -> Self {
        match status {
            BookStatus::Available => StatusRecord::Available,
            BookStatus::Borrowed => StatusRecord::Borrowed,
            BookStatus::Lost => StatusRecord::Lost,
            BookStatus::Damaged => StatusRecord::Damaged,
        }
    }
}

impl From<&Book> for BookRecord {
    fn from(book: &Book) -> Self {
        Self {
            id: book.id().0,
            title: book.title().to_string(),
            author: book.author().to_string(),
            year: book.year(),
            pages: book.pages(),
            status: book.status().into(),
        }
    }
}

impl TryFrom<BookRecord> for Book {
    type Error = LibrisError;

    /// Rebuilds a book through the builder, so a bad record is rejected
    /// exactly like bad user input.
    fn try_from(record: BookRecord) -> Result<Self, LibrisError> {
        let mut book = Book::builder()
            .id(BookId(record.id))
            .title(record.title)
            .author(record.author)
            .year(record.year)
            .pages(record.pages)
            .build()?;
        match record.status {
            StatusRecord::Available => {}
            StatusRecord::Borrowed => book.lend()?,
            StatusRecord::Lost => book.mark_lost(),
            StatusRecord::Damaged => book.mark_damaged(),
        }
        Ok(book)
    }
}

/// The borrowing limit is not stored: it is a constant of `Member`, so
/// there is nothing in the file that could disagree with the code.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct MemberRecord {
    pub(super) id: u32,
    pub(super) name: String,
    pub(super) email: String,
}

impl From<&Member> for MemberRecord {
    fn from(member: &Member) -> Self {
        Self {
            id: member.id().0,
            name: member.name().to_string(),
            email: member.email().to_string(),
        }
    }
}

impl TryFrom<MemberRecord> for Member {
    type Error = LibrisError;

    /// Goes through `Member::new`, so the name and email rules apply.
    fn try_from(record: MemberRecord) -> Result<Self, LibrisError> {
        Member::new(MemberId(record.id), record.name, record.email)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct LoanRecord {
    pub(super) id: u32,
    pub(super) book_id: u32,
    pub(super) member_id: u32,
    pub(super) loan_date: NaiveDate,
    pub(super) due_date: NaiveDate,
    pub(super) return_date: Option<NaiveDate>,
}

impl From<&Loan> for LoanRecord {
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

impl TryFrom<LoanRecord> for Loan {
    type Error = LibrisError;

    /// Goes through `Loan::new` and `mark_returned`, so the date rules apply.
    fn try_from(record: LoanRecord) -> Result<Self, LibrisError> {
        let mut loan = Loan::new(
            LoanId(record.id),
            BookId(record.book_id),
            MemberId(record.member_id),
            record.loan_date,
            record.due_date,
        )?;
        if let Some(returned) = record.return_date {
            loan.mark_returned(returned)?;
        }
        Ok(loan)
    }
}

/// One audit-log event, as stored. The action is its name, `book.lent`.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct EventRecord {
    pub(super) at: i64,
    pub(super) actor: String,
    pub(super) action: String,
    pub(super) subject: String,
}

impl From<&Event> for EventRecord {
    fn from(event: &Event) -> Self {
        Self {
            at: event.at(),
            actor: event.actor().to_string(),
            action: event.action().as_str().to_string(),
            subject: event.subject().to_string(),
        }
    }
}

impl TryFrom<EventRecord> for Event {
    type Error = LibrisError;

    fn try_from(record: EventRecord) -> Result<Self, LibrisError> {
        let action = Action::parse(&record.action).ok_or_else(|| {
            LibrisError::Storage(format!("unknown event action {:?}", record.action))
        })?;
        Ok(Event::stored(
            record.at,
            record.actor,
            action,
            record.subject,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The JSON files (through serde) and the SQLite column (through
    /// `as_str`) must spell every status the same way.
    #[test]
    fn status_names_agree_everywhere() {
        for status in [
            StatusRecord::Available,
            StatusRecord::Borrowed,
            StatusRecord::Lost,
            StatusRecord::Damaged,
        ] {
            let name = status.as_str();
            assert_eq!(
                serde_json::to_string(&status).unwrap(),
                format!("\"{name}\"")
            );
            assert_eq!(StatusRecord::parse(name).map(|s| s.as_str()), Some(name));
        }
        assert!(StatusRecord::parse("eaten").is_none());
    }
}
