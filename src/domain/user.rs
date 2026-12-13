//! Librarians who may sign in to the web UI and the API (Phase 5).

use std::fmt;

use super::error::LibrisError;

/// Shortest and longest username, in characters.
const MIN_USERNAME_LEN: usize = 3;
const MAX_USERNAME_LEN: usize = 32;

/// A librarian's sign-in name: 3 to 32 of `a-z`, `0-9`, `.`, `_` and `-`,
/// starting with a letter. Stored in lowercase, so `Alice` and `alice` are
/// the same person and cannot be registered twice.
///
/// The username is the user's identity (their key in storage), so a
/// `Username` can only be built through `new`, which checks the rules.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Username(String);

impl Username {
    pub fn new(name: &str) -> Result<Self, LibrisError> {
        let name = name.trim().to_lowercase();
        let length = name.chars().count();
        let starts_with_letter = name.starts_with(|c: char| c.is_ascii_lowercase());
        let allowed = name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
        if !(MIN_USERNAME_LEN..=MAX_USERNAME_LEN).contains(&length)
            || !starts_with_letter
            || !allowed
        {
            return Err(LibrisError::InvalidUsername);
        }
        Ok(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Username {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A librarian account: a name and the hash of their password. The
/// password itself is never stored, only the hash (see `AccountService`).
#[derive(Clone, PartialEq, Eq)]
pub struct User {
    name: Username,
    password_hash: String,
}

impl User {
    pub fn new(name: Username, password_hash: impl Into<String>) -> Self {
        Self {
            name,
            password_hash: password_hash.into(),
        }
    }

    pub fn name(&self) -> &Username {
        &self.name
    }

    /// The password hash in PHC form (`$argon2id$v=19$...`).
    pub fn password_hash(&self) -> &str {
        &self.password_hash
    }
}

/// Written by hand instead of derived, so the hash never ends up in a log
/// line or an error message by accident (`{:?}` is easy to print).
impl fmt::Debug for User {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("User")
            .field("name", &self.name)
            .field("password_hash", &"<redacted>")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames_are_trimmed_and_lowercased() {
        assert_eq!(Username::new("  Alice ").unwrap().as_str(), "alice");
        assert_eq!(Username::new("kala.j-2_x").unwrap().as_str(), "kala.j-2_x");
    }

    #[test]
    fn bad_usernames_are_rejected() {
        let too_long = "a".repeat(MAX_USERNAME_LEN + 1);
        for bad in [
            "",
            "al",
            "2fast",
            "_alice",
            "al ice",
            "alice@home",
            "ålice",
            &too_long,
        ] {
            assert_eq!(
                Username::new(bad),
                Err(LibrisError::InvalidUsername),
                "{bad:?}"
            );
        }
        let longest = "a".repeat(MAX_USERNAME_LEN);
        assert!(Username::new(&longest).is_ok());
    }

    #[test]
    fn debug_output_hides_the_password_hash() {
        let user = User::new(Username::new("alice").unwrap(), "$argon2id$secret-ish");
        let printed = format!("{user:?}");
        assert!(printed.contains("alice"));
        assert!(!printed.contains("secret-ish"));
    }
}
