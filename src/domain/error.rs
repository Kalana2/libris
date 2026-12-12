use thiserror::Error;

use super::book::BookId;
use super::loan::LoanId;
use super::member::MemberId;
use super::user::Username;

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

    // Repository
    #[error("book {0} not found")]
    BookNotFound(BookId),
    #[error("book {0} already exists")]
    DuplicateBook(BookId),
    #[error("member {0} not found")]
    MemberNotFound(MemberId),
    #[error("member {0} already exists")]
    DuplicateMember(MemberId),
    #[error("loan {0} already exists")]
    DuplicateLoan(LoanId),

    // Service
    #[error("loan {0} not found")]
    LoanNotFound(LoanId),
    #[error("book {0} is still on loan")]
    BookStillBorrowed(BookId),
    #[error("date is out of range")]
    DateOutOfRange,

    // Accounts
    #[error(
        "username must be 3 to 32 characters: letters, digits, '.', '_' or '-', \
         starting with a letter"
    )]
    InvalidUsername,
    #[error("password must be at least 12 characters")]
    PasswordTooShort,
    #[error("password must be at most 256 characters")]
    PasswordTooLong,
    #[error("user {0} not found")]
    UserNotFound(Username),
    #[error("user {0} already exists")]
    DuplicateUser(Username),
    /// Deliberately vague: it does not say whether the name or the password
    /// was wrong, so nobody can use it to find out which usernames exist.
    #[error("wrong username or password")]
    InvalidCredentials,
    /// No valid session: not signed in, signed out, or the session expired.
    #[error("sign in first")]
    Unauthenticated,
    #[error("token name must be 1 to 64 visible characters")]
    InvalidTokenName,
    #[error("{0} already has a token called {1:?}")]
    DuplicateToken(Username, String),
    #[error("{0} has no token called {1:?}")]
    TokenNotFound(Username, String),
    /// A read-only token tried to change something.
    #[error("this token is read-only")]
    ReadOnlyToken,

    // Storage
    #[error("storage error: {0}")]
    Storage(String),

    // Builder
    #[error("missing required field: {0}")]
    MissingField(&'static str),
    #[error("book must have at least one page")]
    InvalidPages,
}
