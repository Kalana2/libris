//! Librarian accounts: creating them, and checking a password at sign-in.
//!
//! Passwords are never stored. What is stored is an Argon2id hash: a
//! one-way fingerprint that can check a password but cannot be turned back
//! into it.

use std::sync::LazyLock;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};

use crate::domain::error::LibrisError;
use crate::domain::user::{User, Username};
use crate::repository::UserRepository;

/// Shortest password accepted, in characters. Length is what makes a
/// password hard to guess, so it is the only rule: no "one digit, one
/// symbol" rules, which mostly produce `Password1!`.
pub const MIN_PASSWORD_LEN: usize = 12;

/// Longest password accepted. Hashing is deliberately slow, so without a
/// limit a megabyte-long "password" would be a cheap way to load the server.
pub const MAX_PASSWORD_LEN: usize = 256;

/// Account use cases, over any `UserRepository`.
pub struct AccountService<U: UserRepository> {
    users: U,
}

impl<U: UserRepository> AccountService<U> {
    pub fn new(users: U) -> Self {
        Self { users }
    }

    /// Creates an account. The password is checked against the length
    /// rules, hashed, and only the hash is stored.
    pub fn add_user(&mut self, name: &str, password: &str) -> Result<Username, LibrisError> {
        let name = Username::new(name)?;
        let length = password.chars().count();
        if length < MIN_PASSWORD_LEN {
            return Err(LibrisError::PasswordTooShort);
        }
        if length > MAX_PASSWORD_LEN {
            return Err(LibrisError::PasswordTooLong);
        }
        self.users
            .add_user(User::new(name.clone(), hash(password)?))?;
        Ok(name)
    }

    /// All accounts, ordered by name.
    pub fn list_users(&self) -> Result<Vec<User>, LibrisError> {
        self.users.list_users()
    }

    pub fn remove_user(&mut self, name: &str) -> Result<User, LibrisError> {
        self.users.remove_user(&Username::new(name)?)
    }

    /// Checks a name and password, as at sign-in. Any failure, whether an
    /// unknown name or a wrong password, is the same `InvalidCredentials`.
    pub fn authenticate(&self, name: &str, password: &str) -> Result<User, LibrisError> {
        let found = Username::new(name)
            .ok()
            .and_then(|name| self.users.get_user(&name).ok());
        match found {
            Some(user) if verify(password, user.password_hash()) => Ok(user),
            Some(_) => Err(LibrisError::InvalidCredentials),
            None => {
                // Hash anyway, so "no such user" takes as long as "wrong
                // password". Otherwise the response time alone would tell
                // an attacker which usernames exist.
                if let Some(dummy) = DUMMY_HASH.as_deref() {
                    verify(password, dummy);
                }
                Err(LibrisError::InvalidCredentials)
            }
        }
    }
}

/// Hashes a password with Argon2id and a fresh random salt, giving a PHC
/// string: `$argon2id$v=19$m=19456,t=2,p=1$<salt>$<hash>`. The string
/// carries the settings and the salt, so `verify` needs nothing else.
fn hash(password: &str) -> Result<String, LibrisError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| LibrisError::Storage(format!("could not hash the password: {e}")))
}

/// True if `password` matches `stored`. A stored value that is not a valid
/// hash matches nothing.
fn verify(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|parsed| {
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    })
}

/// A hash of a throwaway password, made once on first use, for timing
/// unknown usernames like known ones (see `authenticate`).
static DUMMY_HASH: LazyLock<Option<String>> =
    LazyLock::new(|| hash("not-a-real-password-just-for-timing").ok());

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::in_memory::InMemoryStore;

    const GOOD: &str = "correct horse battery staple";

    fn service() -> AccountService<InMemoryStore> {
        let mut s = AccountService::new(InMemoryStore::new());
        s.add_user("alice", GOOD).unwrap();
        s
    }

    #[test]
    fn the_stored_hash_is_argon2id_and_not_the_password() {
        let s = service();
        let user = s.users.get_user(&Username::new("alice").unwrap()).unwrap();
        assert!(user.password_hash().starts_with("$argon2id$"));
        assert!(!user.password_hash().contains(GOOD));
    }

    #[test]
    fn the_same_password_hashes_differently_every_time() {
        // A fresh salt per hash: two users with the same password get
        // different hashes, so one cracked hash does not reveal the other.
        assert_ne!(hash(GOOD).unwrap(), hash(GOOD).unwrap());
    }

    #[test]
    fn the_right_password_signs_in() {
        let s = service();
        assert_eq!(
            s.authenticate("alice", GOOD).unwrap().name().as_str(),
            "alice"
        );
        // The name is normalised the same way as when it was created.
        assert!(s.authenticate(" Alice ", GOOD).is_ok());
    }

    #[test]
    fn a_wrong_password_and_an_unknown_user_look_the_same() {
        let s = service();
        let wrong = Err(LibrisError::InvalidCredentials);
        assert_eq!(
            s.authenticate("alice", "correct horse battery stapler"),
            wrong
        );
        assert_eq!(s.authenticate("mallory", GOOD), wrong);
        assert_eq!(s.authenticate("not a valid name!", GOOD), wrong);
    }

    #[test]
    fn password_length_is_enforced() {
        let mut s = service();
        let short = "a".repeat(MIN_PASSWORD_LEN - 1);
        let long = "a".repeat(MAX_PASSWORD_LEN + 1);
        assert_eq!(
            s.add_user("bob", &short),
            Err(LibrisError::PasswordTooShort)
        );
        assert_eq!(s.add_user("bob", &long), Err(LibrisError::PasswordTooLong));
        // Counted in characters, not bytes: 12 emoji are 48 bytes but 12 characters.
        assert!(s.add_user("bob", &"🔒".repeat(MIN_PASSWORD_LEN)).is_ok());
    }

    #[test]
    fn names_must_be_valid_and_unique() {
        let mut s = service();
        assert_eq!(s.add_user("x", GOOD), Err(LibrisError::InvalidUsername));
        assert_eq!(
            s.add_user("ALICE", GOOD),
            Err(LibrisError::DuplicateUser(Username::new("alice").unwrap()))
        );
    }

    #[test]
    fn a_removed_user_can_no_longer_sign_in() {
        let mut s = service();
        s.remove_user("alice").unwrap();
        assert!(s.list_users().unwrap().is_empty());
        assert_eq!(
            s.authenticate("alice", GOOD),
            Err(LibrisError::InvalidCredentials)
        );
    }

    #[test]
    fn a_corrupt_stored_hash_matches_nothing() {
        assert!(!verify(GOOD, "not a hash"));
        assert!(!verify(GOOD, ""));
    }
}
