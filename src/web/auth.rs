//! Signing in to the HTTP API (Lesson 36).
//!
//! `POST /api/login` checks a username and password and answers with a
//! session cookie. The browser then sends that cookie with every request,
//! and `require_session` lets a request through to the library routes only
//! if the cookie names a valid session.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use libris::LibrisError;
use libris::domain::user::Username;
use libris::repository::{SessionRepository, UserRepository};
use libris::service::accounts::{AccountService, SESSION_LIFETIME_SECS};
use serde::{Deserialize, Serialize};

use super::error::ApiError;
use super::extract::AppJson;

/// The accounts, shared by every request like the library is.
pub type AuthState<A> = Arc<Mutex<AccountService<A>>>;

/// The name of the session cookie.
pub const COOKIE: &str = "libris_session";

fn lock<A>(state: &AuthState<A>) -> MutexGuard<'_, AccountService<A>>
where
    A: UserRepository + SessionRepository,
{
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The clock is read here, at the edge, and passed in, as with `today`.
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// The session token from the request's `Cookie` header, if there is one.
/// The header looks like `Cookie: theme=dark; libris_session=3f9a...`.
fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, token)| token.to_string())
}

/// The `Set-Cookie` header for a session. Each attribute closes one hole:
///
/// - `HttpOnly`: page scripts cannot read the cookie, so an injected script
///   (XSS) cannot steal the session.
/// - `Secure`: only sent over HTTPS (browsers count `localhost` as secure,
///   so it also works while developing).
/// - `SameSite=Strict`: not sent with requests started by other websites,
///   so another site cannot make your browser act for you (CSRF).
/// - `Path=/`: sent to the whole app.
/// - `Max-Age`: the browser forgets it when the session expires anyway.
fn session_cookie(token: &str, max_age: i64) -> Result<HeaderValue, ApiError> {
    let cookie =
        format!("{COOKIE}={token}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age={max_age}");
    HeaderValue::try_from(cookie)
        .map_err(|e| ApiError::from(LibrisError::Storage(format!("bad cookie: {e}"))))
}

/// Who is signed in, or `Unauthenticated`.
fn signed_in_user<A>(auth: &AuthState<A>, headers: &HeaderMap) -> Result<Username, ApiError>
where
    A: UserRepository + SessionRepository,
{
    let token = session_token(headers).ok_or(LibrisError::Unauthenticated)?;
    Ok(lock(auth).session_user(&token, now())?)
}

/// Body of `POST /api/login`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    username: String,
    password: String,
}

/// The signed-in user, as `GET /api/me` and `POST /api/login` describe it.
#[derive(Debug, Serialize)]
pub struct Me {
    username: String,
}

/// `POST /api/login`: 200 with the user and a session cookie, or 401
/// `invalid_credentials` without saying which part was wrong.
pub async fn login<A>(
    State(auth): State<AuthState<A>>,
    AppJson(body): AppJson<Login>,
) -> Result<Response, ApiError>
where
    A: UserRepository + SessionRepository + Send + 'static,
{
    let (token, user) = lock(&auth).login(&body.username, &body.password, now())?;
    let cookie = session_cookie(&token, SESSION_LIFETIME_SECS)?;
    let me = Me {
        username: user.name().to_string(),
    };
    Ok(([(header::SET_COOKIE, cookie)], Json(me)).into_response())
}

/// `POST /api/logout`: 204. Ends the session on the server and tells the
/// browser to drop the cookie. Fine to call when not signed in.
pub async fn logout<A>(
    State(auth): State<AuthState<A>>,
    headers: HeaderMap,
) -> Result<Response, ApiError>
where
    A: UserRepository + SessionRepository + Send + 'static,
{
    if let Some(token) = session_token(&headers) {
        lock(&auth).logout(&token)?;
    }
    let expired = session_cookie("", 0)?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, expired)]).into_response())
}

/// `GET /api/me`: who is signed in, or 401 `unauthenticated`. The web UI
/// asks this on start to decide between the app and the sign-in page.
pub async fn me<A>(
    State(auth): State<AuthState<A>>,
    headers: HeaderMap,
) -> Result<Json<Me>, ApiError>
where
    A: UserRepository + SessionRepository + Send + 'static,
{
    let user = signed_in_user(&auth, &headers)?;
    Ok(Json(Me {
        username: user.to_string(),
    }))
}

/// Middleware in front of every library route: no valid session, no access.
/// The request never reaches the handler, so no handler can forget to check.
pub async fn require_session<A>(
    State(auth): State<AuthState<A>>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError>
where
    A: UserRepository + SessionRepository + Send + 'static,
{
    signed_in_user(&auth, request.headers())?;
    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(cookie: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, HeaderValue::from_str(cookie).unwrap());
        headers
    }

    #[test]
    fn the_session_token_is_found_among_other_cookies() {
        let found = session_token(&headers("theme=dark; libris_session=abc123; lang=en"));
        assert_eq!(found.as_deref(), Some("abc123"));
        assert_eq!(session_token(&headers("theme=dark")), None);
        // A cookie whose name only starts the same is not ours.
        assert_eq!(session_token(&headers("libris_session_old=x")), None);
        assert_eq!(session_token(&HeaderMap::new()), None);
    }

    #[test]
    fn the_cookie_carries_every_protective_attribute() {
        let cookie = session_cookie("abc123", 60).unwrap();
        let cookie = cookie.to_str().unwrap();
        for part in [
            "libris_session=abc123",
            "HttpOnly",
            "Secure",
            "SameSite=Strict",
            "Path=/",
            "Max-Age=60",
        ] {
            assert!(cookie.contains(part), "{part} missing from {cookie}");
        }
    }
}
