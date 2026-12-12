//! A signed-in browser: who it belongs to and until when (Lesson 36).

use super::user::Username;

/// One sign-in. The browser holds a random token in a cookie; storage keeps
/// only the SHA-256 hash of that token, so a copy of the database cannot be
/// used to sign in as anyone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    token_hash: String,
    user: Username,
    /// Unix time (seconds) after which the session no longer counts.
    expires_at: i64,
}

impl Session {
    pub fn new(token_hash: impl Into<String>, user: Username, expires_at: i64) -> Self {
        Self {
            token_hash: token_hash.into(),
            user,
            expires_at,
        }
    }

    pub fn token_hash(&self) -> &str {
        &self.token_hash
    }

    pub fn user(&self) -> &Username {
        &self.user
    }

    pub fn expires_at(&self) -> i64 {
        self.expires_at
    }

    /// Expired from the second `expires_at` is reached.
    pub fn is_expired(&self, now: i64) -> bool {
        now >= self.expires_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_expires_at_its_expiry_second() {
        let session = Session::new("hash", Username::new("alice").unwrap(), 100);
        assert!(!session.is_expired(99));
        assert!(session.is_expired(100));
    }
}
