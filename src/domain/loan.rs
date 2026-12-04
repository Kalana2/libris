use std::fmt;

use chrono::NaiveDate;

use super::book::BookId;
use super::error::LibrisError;
use super::member::MemberId;

/// A unique ID for a loan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LoanId(pub u32);

impl fmt::Display for LoanId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A book lent to a member, with its due date and optional return date.
#[derive(Debug, Clone, PartialEq)]
pub struct Loan {
    id: LoanId,
    book_id: BookId,
    member_id: MemberId,
    loan_date: NaiveDate,
    due_date: NaiveDate,
    return_date: Option<NaiveDate>,
}

impl Loan {
    /// Creates an open loan. The due date can't be before the loan date.
    pub fn new(
        id: LoanId,
        book_id: BookId,
        member_id: MemberId,
        loan_date: NaiveDate,
        due_date: NaiveDate,
    ) -> Result<Self, LibrisError> {
        if due_date < loan_date {
            return Err(LibrisError::DueBeforeLoan);
        }
        Ok(Self {
            id,
            book_id,
            member_id,
            loan_date,
            due_date,
            return_date: None,
        })
    }

    pub fn id(&self) -> LoanId {
        self.id
    }

    pub fn book_id(&self) -> BookId {
        self.book_id
    }

    pub fn member_id(&self) -> MemberId {
        self.member_id
    }

    pub fn loan_date(&self) -> NaiveDate {
        self.loan_date
    }

    pub fn due_date(&self) -> NaiveDate {
        self.due_date
    }

    pub fn return_date(&self) -> Option<NaiveDate> {
        self.return_date
    }

    pub fn is_returned(&self) -> bool {
        self.return_date.is_some()
    }

    /// Records the return. A loan can only be returned once, and not
    /// before it started.
    pub fn mark_returned(&mut self, date: NaiveDate) -> Result<(), LibrisError> {
        if self.is_returned() {
            return Err(LibrisError::LoanAlreadyReturned);
        }
        if date < self.loan_date {
            return Err(LibrisError::ReturnBeforeLoan);
        }
        self.return_date = Some(date);
        Ok(())
    }

    /// Days past the due date for an open loan, or `None` if it isn't overdue.
    pub fn days_overdue(&self, today: NaiveDate) -> Option<i64> {
        if self.is_returned() || today <= self.due_date {
            return None;
        }
        Some((today - self.due_date).num_days())
    }

    /// A loan is overdue when it is still open and `today` is after the due date.
    pub fn is_overdue(&self, today: NaiveDate) -> bool {
        self.days_overdue(today).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn loan() -> Loan {
        Loan::new(
            LoanId(1),
            BookId(1),
            MemberId(1),
            date(2026, 1, 1),
            date(2026, 1, 15),
        )
        .unwrap()
    }

    #[test]
    fn new_loan_is_open() {
        let l = loan();
        assert_eq!(l.id(), LoanId(1));
        assert_eq!(l.book_id(), BookId(1));
        assert_eq!(l.member_id(), MemberId(1));
        assert_eq!(l.loan_date(), date(2026, 1, 1));
        assert_eq!(l.due_date(), date(2026, 1, 15));
        assert_eq!(l.return_date(), None);
        assert!(!l.is_returned());
    }

    #[test]
    fn rejects_due_before_loan() {
        let r = Loan::new(
            LoanId(1),
            BookId(1),
            MemberId(1),
            date(2026, 1, 10),
            date(2026, 1, 1),
        );
        assert_eq!(r, Err(LibrisError::DueBeforeLoan));
    }

    #[test]
    fn overdue_only_after_due_date() {
        let l = loan();
        assert!(!l.is_overdue(date(2026, 1, 14)));
        assert!(!l.is_overdue(date(2026, 1, 15))); // due day itself is fine
        assert!(l.is_overdue(date(2026, 1, 16)));
    }

    #[test]
    fn days_overdue_counts_days_past_due() {
        let l = loan();
        assert_eq!(l.days_overdue(date(2026, 1, 14)), None);
        assert_eq!(l.days_overdue(date(2026, 1, 15)), None); // due day itself
        assert_eq!(l.days_overdue(date(2026, 1, 16)), Some(1));
        assert_eq!(l.days_overdue(date(2026, 2, 1)), Some(17));
    }

    #[test]
    fn returned_loan_has_no_days_overdue() {
        let mut l = loan();
        l.mark_returned(date(2026, 1, 20)).unwrap();
        assert_eq!(l.days_overdue(date(2026, 2, 1)), None);
    }

    #[test]
    fn returned_loan_is_never_overdue() {
        let mut l = loan();
        l.mark_returned(date(2026, 1, 20)).unwrap();
        assert!(!l.is_overdue(date(2026, 2, 1)));
    }

    #[test]
    fn cannot_return_twice() {
        let mut l = loan();
        l.mark_returned(date(2026, 1, 5)).unwrap();
        assert_eq!(
            l.mark_returned(date(2026, 1, 6)),
            Err(LibrisError::LoanAlreadyReturned)
        );
    }

    #[test]
    fn cannot_return_before_loan_date() {
        let mut l = loan();
        assert_eq!(
            l.mark_returned(date(2025, 12, 31)),
            Err(LibrisError::ReturnBeforeLoan)
        );
        assert!(!l.is_returned());
    }
}
