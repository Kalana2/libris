use std::fmt;

use super::error::LibrisError;

/// Default number of books a member may borrow at once.
const DEFAULT_BORROW_LIMIT: u8 = 3;

/// Longest name accepted, counted in characters (not bytes).
const MAX_NAME_LEN: usize = 100;

/// A unique ID for a member. Separate from `BookId` so the two
/// can never be mixed up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemberId(pub u32);

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    id: MemberId,
    name: String,
    email: String,
    borrow_limit: u8,
}

impl Member {
    /// Creates a member, rejecting an empty name or an email without `@`.
    pub fn new(
        id: MemberId,
        name: impl Into<String>,
        email: impl Into<String>,
    ) -> Result<Self, LibrisError> {
        let name = name.into();
        let email = email.into();

        if name.trim().is_empty() {
            return Err(LibrisError::EmptyName);
        }
        if name.chars().count() > MAX_NAME_LEN {
            return Err(LibrisError::NameTooLong);
        }
        if !email.contains('@') {
            return Err(LibrisError::InvalidEmail);
        }

        Ok(Self {
            id,
            name,
            email,
            borrow_limit: DEFAULT_BORROW_LIMIT,
        })
    }

    pub fn id(&self) -> MemberId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn email(&self) -> &str {
        &self.email
    }

    pub fn borrow_limit(&self) -> u8 {
        self.borrow_limit
    }
}

impl fmt::Display for Member {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {} <{}>", self.id.0, self.name, self.email)
    }
}

impl fmt::Display for MemberId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alice() -> Member {
        Member::new(MemberId(1), "Alice", "alice@example.com").unwrap()
    }

    #[test]
    fn new_member_stores_fields() {
        let m = alice();
        assert_eq!(m.id(), MemberId(1));
        assert_eq!(m.name(), "Alice");
        assert_eq!(m.email(), "alice@example.com");
        assert_eq!(m.borrow_limit(), 3);
    }

    #[test]
    fn rejects_empty_name() {
        assert_eq!(
            Member::new(MemberId(1), "   ", "a@b.c"),
            Err(LibrisError::EmptyName)
        );
    }

    #[test]
    fn rejects_name_over_limit() {
        let long = "a".repeat(MAX_NAME_LEN + 1);
        assert_eq!(
            Member::new(MemberId(1), long, "a@b.c"),
            Err(LibrisError::NameTooLong)
        );
    }

    #[test]
    fn accepts_name_at_limit() {
        let exact = "a".repeat(MAX_NAME_LEN);
        assert!(Member::new(MemberId(1), exact, "a@b.c").is_ok());
    }

    #[test]
    fn name_limit_counts_characters_not_bytes() {
        // 'é' is 2 bytes in UTF-8, so 100 of them is 200 bytes but only 100 chars.
        let accents = "é".repeat(MAX_NAME_LEN);
        assert!(Member::new(MemberId(1), accents, "a@b.c").is_ok());
    }

    #[test]
    fn rejects_email_without_at() {
        assert_eq!(
            Member::new(MemberId(1), "Alice", "alice.example.com"),
            Err(LibrisError::InvalidEmail)
        );
    }

    #[test]
    fn display_format() {
        assert_eq!(alice().to_string(), "[1] Alice <alice@example.com>");
    }
}
