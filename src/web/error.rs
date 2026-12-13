//! Turning a `LibrisError` into an HTTP response: a status code plus a JSON
//! body such as `{"error": "book_not_found", "message": "book 9 not found"}`.

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use libris::LibrisError;
use serde_json::json;

/// Everything that can go wrong while handling a request.
///
/// Rust only allows implementing a trait for a type if the trait or the type
/// belongs to this crate (the orphan rule). `IntoResponse` is axum's and
/// `LibrisError` is the library's, so the web layer has its own error type
/// and implements the trait for that.
#[derive(Debug)]
pub enum ApiError {
    /// A lookup or business rule in the library failed.
    Library(LibrisError),
    /// The request itself was wrong before the library was reached: a bad
    /// body, path or query value, or a URL that matches no route.
    InvalidRequest {
        status: StatusCode,
        code: &'static str,
        message: String,
    },
}

impl ApiError {
    /// The answer for a URL that matches no route.
    pub fn route_not_found() -> Self {
        Self::InvalidRequest {
            status: StatusCode::NOT_FOUND,
            code: "route_not_found",
            message: "no such endpoint".to_string(),
        }
    }
}

/// Lets handlers use `?` on any `Result<_, LibrisError>`.
impl From<LibrisError> for ApiError {
    fn from(error: LibrisError) -> Self {
        Self::Library(error)
    }
}

// The three `From<...Rejection>` impls let our extractors (`AppJson`,
// `AppPath`, `AppQuery`) turn axum's plain-text rejections into an
// `ApiError`. axum already picks the right status for each: 400 for broken
// JSON or a bad value, 415 for a missing JSON content type, 422 for wrong or
// missing fields.

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        Self::InvalidRequest {
            status: rejection.status(),
            code: "invalid_json",
            message: rejection.body_text(),
        }
    }
}

impl From<PathRejection> for ApiError {
    fn from(rejection: PathRejection) -> Self {
        Self::InvalidRequest {
            status: rejection.status(),
            code: "invalid_path",
            message: rejection.body_text(),
        }
    }
}

impl From<QueryRejection> for ApiError {
    fn from(rejection: QueryRejection) -> Self {
        Self::InvalidRequest {
            status: rejection.status(),
            code: "invalid_query",
            message: rejection.body_text(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Library(error) => {
                // Storage details (paths, I/O messages) are for the server
                // log, not for clients.
                let message = if let LibrisError::Storage(detail) = &error {
                    eprintln!("storage error: {detail}");
                    "internal storage error".to_string()
                } else {
                    error.to_string()
                };
                (status(&error), code(&error), message)
            }
            Self::InvalidRequest {
                status,
                code,
                message,
            } => (status, code, message),
        };
        (status, Json(json!({ "error": code, "message": message }))).into_response()
    }
}

/// The HTTP status for each error. Exhaustive on purpose: a new
/// `LibrisError` variant does not compile until it has a status.
fn status(error: &LibrisError) -> StatusCode {
    use LibrisError as E;
    match error {
        E::BookNotFound(_)
        | E::MemberNotFound(_)
        | E::LoanNotFound(_)
        | E::UserNotFound(_)
        | E::TokenNotFound(..) => StatusCode::NOT_FOUND,

        E::DuplicateBook(_)
        | E::DuplicateMember(_)
        | E::DuplicateLoan(_)
        | E::BookAlreadyBorrowed
        | E::BookNotBorrowed
        | E::BookLost
        | E::BookDamaged
        | E::BookNotDamaged
        | E::LoanAlreadyReturned
        | E::BookStillBorrowed(_)
        | E::DuplicateUser(_)
        | E::DuplicateToken(..) => StatusCode::CONFLICT,

        E::EmptyName
        | E::NameTooLong
        | E::InvalidEmail
        | E::MissingField(_)
        | E::InvalidPages
        | E::DueBeforeLoan
        | E::ReturnBeforeLoan
        | E::DateOutOfRange
        | E::InvalidUsername
        | E::PasswordTooShort
        | E::PasswordTooLong
        | E::InvalidTokenName => StatusCode::UNPROCESSABLE_ENTITY,

        // Signed in, but this credential may not do that.
        E::ReadOnlyToken => StatusCode::FORBIDDEN,

        E::InvalidCredentials | E::Unauthenticated => StatusCode::UNAUTHORIZED,

        E::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// A stable, machine-readable name for each error, so clients can react to
/// the kind of error without parsing the message text.
fn code(error: &LibrisError) -> &'static str {
    use LibrisError as E;
    match error {
        E::BookAlreadyBorrowed => "book_already_borrowed",
        E::BookNotBorrowed => "book_not_borrowed",
        E::BookLost => "book_lost",
        E::BookDamaged => "book_damaged",
        E::BookNotDamaged => "book_not_damaged",
        E::EmptyName => "empty_name",
        E::NameTooLong => "name_too_long",
        E::InvalidEmail => "invalid_email",
        E::DueBeforeLoan => "due_before_loan",
        E::ReturnBeforeLoan => "return_before_loan",
        E::LoanAlreadyReturned => "loan_already_returned",
        E::BookNotFound(_) => "book_not_found",
        E::DuplicateBook(_) => "duplicate_book",
        E::MemberNotFound(_) => "member_not_found",
        E::DuplicateMember(_) => "duplicate_member",
        E::DuplicateLoan(_) => "duplicate_loan",
        E::LoanNotFound(_) => "loan_not_found",
        E::BookStillBorrowed(_) => "book_still_borrowed",
        E::DateOutOfRange => "date_out_of_range",
        E::InvalidUsername => "invalid_username",
        E::PasswordTooShort => "password_too_short",
        E::PasswordTooLong => "password_too_long",
        E::UserNotFound(_) => "user_not_found",
        E::DuplicateUser(_) => "duplicate_user",
        E::InvalidCredentials => "invalid_credentials",
        E::Unauthenticated => "unauthenticated",
        E::InvalidTokenName => "invalid_token_name",
        E::DuplicateToken(..) => "duplicate_token",
        E::TokenNotFound(..) => "token_not_found",
        E::ReadOnlyToken => "token_read_only",
        E::Storage(_) => "storage_error",
        E::MissingField(_) => "missing_field",
        E::InvalidPages => "invalid_pages",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;
    use libris::domain::book::BookId;
    use libris::domain::loan::LoanId;
    use libris::domain::member::MemberId;
    use libris::domain::user::Username;
    use serde_json::Value;
    use std::collections::HashSet;

    async fn respond(error: LibrisError) -> (StatusCode, Value) {
        let response = ApiError::from(error).into_response();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn not_found_is_404_with_code_and_message() {
        let (status, body) = respond(LibrisError::BookNotFound(BookId(9))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "book_not_found");
        assert_eq!(body["message"], "book 9 not found");
    }

    #[tokio::test]
    async fn rule_conflicts_are_409() {
        let (status, body) = respond(LibrisError::BookStillBorrowed(BookId(1))).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"], "book_still_borrowed");
        let (status, _) = respond(LibrisError::DuplicateMember(MemberId(1))).await;
        assert_eq!(status, StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn invalid_input_is_422() {
        let (status, body) = respond(LibrisError::InvalidPages).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["message"], "book must have at least one page");
    }

    #[tokio::test]
    async fn storage_errors_are_500_without_details() {
        let (status, body) = respond(LibrisError::Storage("/secret/path: denied".into())).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body["error"], "storage_error");
        assert_eq!(body["message"], "internal storage error");
    }

    #[test]
    fn every_error_has_its_own_code() {
        let alice = Username::new("alice").unwrap();
        let all = [
            LibrisError::BookAlreadyBorrowed,
            LibrisError::BookNotBorrowed,
            LibrisError::BookLost,
            LibrisError::BookDamaged,
            LibrisError::BookNotDamaged,
            LibrisError::EmptyName,
            LibrisError::NameTooLong,
            LibrisError::InvalidEmail,
            LibrisError::DueBeforeLoan,
            LibrisError::ReturnBeforeLoan,
            LibrisError::LoanAlreadyReturned,
            LibrisError::BookNotFound(BookId(1)),
            LibrisError::DuplicateBook(BookId(1)),
            LibrisError::MemberNotFound(MemberId(1)),
            LibrisError::DuplicateMember(MemberId(1)),
            LibrisError::DuplicateLoan(LoanId(1)),
            LibrisError::LoanNotFound(LoanId(1)),
            LibrisError::BookStillBorrowed(BookId(1)),
            LibrisError::DateOutOfRange,
            LibrisError::InvalidUsername,
            LibrisError::PasswordTooShort,
            LibrisError::PasswordTooLong,
            LibrisError::UserNotFound(alice.clone()),
            LibrisError::DuplicateUser(alice.clone()),
            LibrisError::InvalidCredentials,
            LibrisError::Unauthenticated,
            LibrisError::InvalidTokenName,
            LibrisError::DuplicateToken(alice.clone(), "x".into()),
            LibrisError::TokenNotFound(alice, "x".into()),
            LibrisError::ReadOnlyToken,
            LibrisError::Storage(String::new()),
            LibrisError::MissingField("title"),
            LibrisError::InvalidPages,
        ];
        let codes: HashSet<&str> = all.iter().map(code).collect();
        assert_eq!(codes.len(), all.len());
    }
}
