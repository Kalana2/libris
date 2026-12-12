//! API tokens: how scripts and AI agents sign in (Lesson 38).

use super::error::LibrisError;
use super::user::Username;

/// Longest token name, in characters.
const MAX_TOKEN_NAME_LEN: usize = 64;

/// A long-lived credential for a program, such as a backup script or an AI
/// agent: they cannot type a password into a sign-in form.
///
/// Like a session, only the SHA-256 hash of the token is stored. Unlike a
/// session, a token does not expire: it works until it is revoked. A token
/// can be read-only, so a program that only reads gets no more power than
/// it needs (least privilege).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiToken {
    token_hash: String,
    user: Username,
    name: String,
    read_only: bool,
    /// Unix time (seconds) when it was created.
    created_at: i64,
}

impl ApiToken {
    /// Fails with `InvalidTokenName` unless the name has 1 to 64 visible
    /// characters (it is how people tell their tokens apart).
    pub fn new(
        token_hash: impl Into<String>,
        user: Username,
        name: &str,
        read_only: bool,
        created_at: i64,
    ) -> Result<Self, LibrisError> {
        let name = name.trim();
        let length = name.chars().count();
        if length == 0 || length > MAX_TOKEN_NAME_LEN || name.chars().any(char::is_control) {
            return Err(LibrisError::InvalidTokenName);
        }
        Ok(Self {
            token_hash: token_hash.into(),
            user,
            name: name.to_string(),
            read_only,
            created_at,
        })
    }

    pub fn token_hash(&self) -> &str {
        &self.token_hash
    }

    pub fn user(&self) -> &Username {
        &self.user
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    pub fn created_at(&self) -> i64 {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(name: &str) -> Result<ApiToken, LibrisError> {
        ApiToken::new("hash", Username::new("alice").unwrap(), name, false, 0)
    }

    #[test]
    fn names_are_trimmed_and_checked() {
        assert_eq!(token("  backup script ").unwrap().name(), "backup script");
        let longest = "a".repeat(MAX_TOKEN_NAME_LEN);
        assert!(token(&longest).is_ok());
        for bad in [
            "",
            "   ",
            "line\nbreak",
            &"a".repeat(MAX_TOKEN_NAME_LEN + 1),
        ] {
            assert_eq!(token(bad), Err(LibrisError::InvalidTokenName), "{bad:?}");
        }
    }
}
