use thiserror::Error;

/// Every error Libris can return.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LibrisError {
    // Book state
    #[error("book is already borrowed")]
    BookAlreadyBorrowed,
    #[error("book is not borrowed")]
    BookNotBorrowed,
    #[error("book is lost")]
    BookLost,
    #[error("book is damaged")]
    BookDamaged,
    #[error("book is not damaged")]
    BookNotDamaged,

    // Member validation
    #[error("name must not be empty")]
    EmptyName,
    #[error("name is too long")]
    NameTooLong,
    #[error("email must contain '@'")]
    InvalidEmail,

    // Loan rules
    #[error("due date is before loan date")]
    DueBeforeLoan,
    #[error("return date is before loan date")]
    ReturnBeforeLoan,
    #[error("loan is already returned")]
    LoanAlreadyReturned,
}
