//! Librarian accounts: creating them, and checking a password at sign-in.
//!
//! Passwords are never stored. What is stored is an Argon2id hash: a
//! one-way fingerprint that can check a password but cannot be turned back
//! into it.
//!
//! Signing in creates a session: a random token for the browser's cookie,
//! of which storage keeps only a SHA-256 hash.

use std::sync::LazyLock;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use sha2::{Digest, Sha256};

use crate::domain::error::LibrisError;
use crate::domain::session::Session;
use crate::domain::token::ApiToken;
use crate::domain::user::{User, Username};
use crate::repository::{SessionRepository, TokenRepository, UserRepository};

/// Shortest password accepted, in characters. Length is what makes a
/// password hard to guess, so it is the only rule: no "one digit, one
/// symbol" rules, which mostly produce `Password1!`.
pub const MIN_PASSWORD_LEN: usize = 12;

/// Longest password accepted. Hashing is deliberately slow, so without a
/// limit a megabyte-long "password" would be a cheap way to load the server.
pub const MAX_PASSWORD_LEN: usize = 256;

/// How long a sign-in lasts: a working day. After that the browser must
/// sign in again, so a forgotten session on a shared computer does not stay
/// open for ever.
pub const SESSION_LIFETIME_SECS: i64 = 12 * 60 * 60;

/// Random bytes in a session token: 256 bits, far beyond guessing.
const TOKEN_BYTES: usize = 32;

/// Every API token starts with this. It tells people and secret scanners
/// (such as GitHub's) what a leaked string is, and lets `token_user` turn
/// away anything else before touching storage.
pub const API_TOKEN_PREFIX: &str = "lbr_";

/// Account use cases, over any store that holds users, sessions and tokens.
pub struct AccountService<U: UserRepository + SessionRepository + TokenRepository> {
    users: U,
}

impl<U: UserRepository + SessionRepository + TokenRepository> AccountService<U> {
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

    /// Deletes an account, signs it out everywhere and revokes its API
    /// tokens. Sessions and tokens go first: if deleting the user then fails, the worst case is a user who
    /// must sign in again, never a session that outlives its account.
    pub fn remove_user(&mut self, name: &str) -> Result<User, LibrisError> {
        let name = Username::new(name)?;
        self.users.get_user(&name)?;
        self.users.remove_sessions_of(&name)?;
        self.users.remove_tokens_of(&name)?;
        self.users.remove_user(&name)
    }

    /// Checks a name and password, as at sign-in. Any failure, whether an
    /// unknown name or a wrong password, is the same `InvalidCredentials`.
    pub fn authenticate(&self, name: &str, password: &str) -> Result<User, LibrisError> {
        let found = match Username::new(name) {
            Ok(name) => match self.users.get_user(&name) {
                Ok(user) => Some(user),
                Err(LibrisError::UserNotFound(_)) => None,
                // A storage failure is reported as one, never as a wrong
                // password (an error must not become a wrong answer).
                Err(e) => return Err(e),
            },
            Err(_) => None,
        };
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

impl<U: UserRepository + SessionRepository + TokenRepository> AccountService<U> {
    /// Signs in: checks the password, then starts a session. Returns the
    /// session token for the browser's cookie. This is the only moment the
    /// token exists outside the browser; storage keeps only its hash.
    pub fn login(
        &mut self,
        name: &str,
        password: &str,
        now: i64,
    ) -> Result<(String, User), LibrisError> {
        let user = self.authenticate(name, password)?;
        // A convenient moment to forget sessions nobody can use any more.
        self.users.remove_expired_sessions(now)?;
        let token = new_token()?;
        let expires_at = now.saturating_add(SESSION_LIFETIME_SECS);
        self.users.add_session(Session::new(
            token_hash(&token),
            user.name().clone(),
            expires_at,
        ))?;
        Ok((token, user))
    }

    /// Who a session token belongs to, if it is valid at `now`. An unknown
    /// or expired token is `Unauthenticated`; an expired one is deleted.
    pub fn session_user(&mut self, token: &str, now: i64) -> Result<Username, LibrisError> {
        let hash = token_hash(token);
        match self.users.get_session(&hash)? {
            Some(session) if !session.is_expired(now) => Ok(session.user().clone()),
            Some(_) => {
                self.users.remove_session(&hash)?;
                Err(LibrisError::Unauthenticated)
            }
            None => Err(LibrisError::Unauthenticated),
        }
    }

    /// Signs out: the session is deleted on the server, so the token stops
    /// working even if a copy of the cookie survives somewhere.
    pub fn logout(&mut self, token: &str) -> Result<(), LibrisError> {
        self.users.remove_session(&token_hash(token))
    }
}

impl<U: UserRepository + SessionRepository + TokenRepository> AccountService<U> {
    /// Creates an API token for `user`, called `name` (unique per user).
    /// Returns the token, `lbr_` and 64 hex characters. This is the only
    /// time it is ever shown: storage keeps only its hash.
    pub fn create_token(
        &mut self,
        user: &str,
        name: &str,
        read_only: bool,
        now: i64,
    ) -> Result<String, LibrisError> {
        let user = Username::new(user)?;
        self.users.get_user(&user)?;
        let token = format!("{API_TOKEN_PREFIX}{}", new_token()?);
        self.users.add_token(ApiToken::new(
            token_hash(&token),
            user,
            name,
            read_only,
            now,
        )?)?;
        Ok(token)
    }

    /// All tokens (never the tokens themselves: those were never stored).
    pub fn list_tokens(&self) -> Result<Vec<ApiToken>, LibrisError> {
        self.users.list_tokens()
    }

    /// Revokes a token. It stops working at once, everywhere.
    pub fn revoke_token(&mut self, user: &str, name: &str) -> Result<ApiToken, LibrisError> {
        self.users.remove_token(&Username::new(user)?, name.trim())
    }

    /// The token a request presented, if it is valid. Anything else, a
    /// revoked token, a made-up one or one without the prefix, is
    /// `Unauthenticated`.
    pub fn token_access(&self, token: &str) -> Result<ApiToken, LibrisError> {
        if !token.starts_with(API_TOKEN_PREFIX) {
            return Err(LibrisError::Unauthenticated);
        }
        self.users
            .get_token(&token_hash(token))?
            .ok_or(LibrisError::Unauthenticated)
    }
}

/// 32 bytes from the operating system's secure random source, as hex.
fn new_token() -> Result<String, LibrisError> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes)
        .map_err(|e| LibrisError::Storage(format!("no secure randomness available: {e}")))?;
    Ok(to_hex(&bytes))
}

/// SHA-256 of the token, as hex. A fast hash is enough here, unlike for
/// passwords: a token is 256 random bits, so there is nothing to guess, and
/// a slow hash would make every request slow.
fn token_hash(token: &str) -> String {
    to_hex(&Sha256::digest(token.as_bytes()))
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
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

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn signing_in_gives_a_token_that_identifies_the_user() {
        let mut s = service();
        let (token, user) = s.login("alice", GOOD, NOW).unwrap();
        assert_eq!(user.name().as_str(), "alice");
        assert_eq!(token.len(), TOKEN_BYTES * 2);
        assert_eq!(s.session_user(&token, NOW + 1).unwrap().as_str(), "alice");
    }

    #[test]
    fn only_the_hash_of_the_token_is_stored() {
        let mut s = service();
        let (token, _) = s.login("alice", GOOD, NOW).unwrap();
        assert!(s.users.get_session(&token).unwrap().is_none());
        let stored = s.users.get_session(&token_hash(&token)).unwrap().unwrap();
        assert_ne!(stored.token_hash(), token);
    }

    #[test]
    fn every_sign_in_gets_a_new_token() {
        let mut s = service();
        let (first, _) = s.login("alice", GOOD, NOW).unwrap();
        let (second, _) = s.login("alice", GOOD, NOW).unwrap();
        assert_ne!(first, second);
        // Both stay valid: two browsers can be signed in at once.
        assert!(s.session_user(&first, NOW).is_ok());
        assert!(s.session_user(&second, NOW).is_ok());
    }

    #[test]
    fn a_wrong_password_starts_no_session() {
        let mut s = service();
        assert_eq!(
            s.login("alice", "wrong password!!", NOW).map(|_| ()),
            Err(LibrisError::InvalidCredentials)
        );
        assert!(s.users.sessions_is_empty());
    }

    #[test]
    fn a_session_expires_and_is_then_forgotten() {
        let mut s = service();
        let (token, _) = s.login("alice", GOOD, NOW).unwrap();
        let end = NOW + SESSION_LIFETIME_SECS;
        assert!(s.session_user(&token, end - 1).is_ok());
        assert_eq!(
            s.session_user(&token, end),
            Err(LibrisError::Unauthenticated)
        );
        assert!(s.users.sessions_is_empty());
    }

    #[test]
    fn signing_out_ends_the_session_and_can_be_repeated() {
        let mut s = service();
        let (token, _) = s.login("alice", GOOD, NOW).unwrap();
        s.logout(&token).unwrap();
        assert_eq!(
            s.session_user(&token, NOW),
            Err(LibrisError::Unauthenticated)
        );
        assert_eq!(s.logout(&token), Ok(()));
    }

    #[test]
    fn unknown_tokens_are_unauthenticated() {
        let mut s = service();
        assert_eq!(s.session_user("", NOW), Err(LibrisError::Unauthenticated));
        assert_eq!(
            s.session_user(&"0".repeat(64), NOW),
            Err(LibrisError::Unauthenticated)
        );
    }

    #[test]
    fn removing_a_user_signs_them_out_everywhere() {
        let mut s = service();
        let (token, _) = s.login("alice", GOOD, NOW).unwrap();
        s.remove_user("alice").unwrap();
        assert_eq!(
            s.session_user(&token, NOW),
            Err(LibrisError::Unauthenticated)
        );
        assert_eq!(
            s.remove_user("alice"),
            Err(LibrisError::UserNotFound(Username::new("alice").unwrap()))
        );
    }

    #[test]
    fn a_token_is_shown_once_and_only_its_hash_is_stored() {
        let mut s = service();
        let token = s
            .create_token("alice", "backup script", false, NOW)
            .unwrap();
        assert!(token.starts_with(API_TOKEN_PREFIX));
        assert_eq!(token.len(), API_TOKEN_PREFIX.len() + TOKEN_BYTES * 2);

        let listed = s.list_tokens().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name(), "backup script");
        assert_eq!(listed[0].created_at(), NOW);
        assert_eq!(listed[0].token_hash(), token_hash(&token));
        assert!(
            !listed[0]
                .token_hash()
                .contains(&token[API_TOKEN_PREFIX.len()..])
        );
    }

    #[test]
    fn a_valid_token_names_its_user_and_permissions() {
        let mut s = service();
        let token = s.create_token("alice", "reports", true, NOW).unwrap();
        let access = s.token_access(&token).unwrap();
        assert_eq!(access.user().as_str(), "alice");
        assert!(access.read_only());
    }

    #[test]
    fn anything_but_a_live_token_is_unauthenticated() {
        let mut s = service();
        let token = s.create_token("alice", "reports", false, NOW).unwrap();
        let unknown = format!("{API_TOKEN_PREFIX}{}", "0".repeat(64));
        let without_prefix = token[API_TOKEN_PREFIX.len()..].to_string();
        for bad in ["", "lbr_", unknown.as_str(), without_prefix.as_str()] {
            assert_eq!(
                s.token_access(bad),
                Err(LibrisError::Unauthenticated),
                "{bad:?}"
            );
        }
        s.revoke_token("alice", "reports").unwrap();
        assert_eq!(s.token_access(&token), Err(LibrisError::Unauthenticated));
    }

    #[test]
    fn token_names_are_unique_per_user_and_must_belong_to_a_user() {
        let mut s = service();
        s.add_user("bob", GOOD).unwrap();
        s.create_token("alice", "ci", false, NOW).unwrap();
        assert_eq!(
            s.create_token("alice", "ci", true, NOW),
            Err(LibrisError::DuplicateToken(
                Username::new("alice").unwrap(),
                "ci".into()
            ))
        );
        // Another user may use the same name.
        assert!(s.create_token("bob", "ci", false, NOW).is_ok());
        assert_eq!(
            s.create_token("mallory", "ci", false, NOW),
            Err(LibrisError::UserNotFound(Username::new("mallory").unwrap()))
        );
        assert_eq!(
            s.revoke_token("alice", "nope"),
            Err(LibrisError::TokenNotFound(
                Username::new("alice").unwrap(),
                "nope".into()
            ))
        );
    }

    #[test]
    fn removing_a_user_revokes_their_tokens() {
        let mut s = service();
        let token = s.create_token("alice", "ci", false, NOW).unwrap();
        s.remove_user("alice").unwrap();
        assert_eq!(s.token_access(&token), Err(LibrisError::Unauthenticated));
        assert!(s.list_tokens().unwrap().is_empty());
    }

    #[test]
    fn a_corrupt_stored_hash_matches_nothing() {
        assert!(!verify(GOOD, "not a hash"));
        assert!(!verify(GOOD, ""));
    }
}
