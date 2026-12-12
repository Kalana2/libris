//! The audit log: who changed what, and when (Lesson 40).

use std::fmt;

use super::user::Username;

/// Who made a change. Every write in the library names one, so the audit
/// log can always answer "who did this?".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    /// A librarian signed in with a password (the web UI).
    Librarian(Username),
    /// A program using one of a librarian's API tokens.
    Token { user: Username, token: String },
    /// Someone running `libris` commands on the machine itself.
    CommandLine,
    /// An AI agent running `libris mcp` on the machine itself (stdio).
    LocalAgent,
}

impl fmt::Display for Actor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Actor::Librarian(user) => write!(f, "{user}"),
            Actor::Token { user, token } => write!(f, "{user} (token {token:?})"),
            Actor::CommandLine => f.write_str("command line"),
            Actor::LocalAgent => f.write_str("local MCP agent"),
        }
    }
}

/// Where a write comes from: who made it and when (Unix time, seconds).
/// The service takes one with every write instead of reading the clock or
/// guessing the user, so tests can say exactly who and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    actor: Actor,
    at: i64,
}

impl Origin {
    pub fn new(actor: Actor, at: i64) -> Self {
        Self { actor, at }
    }

    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    pub fn at(&self) -> i64 {
        self.at
    }
}

/// What kind of change an event records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    BookAdded,
    BookRemoved,
    BookLost,
    BookDamaged,
    BookRepaired,
    MemberAdded,
    BookLent,
    BookReturned,
}

impl Action {
    /// The stored name, such as `book.lent`.
    pub fn as_str(self) -> &'static str {
        match self {
            Action::BookAdded => "book.added",
            Action::BookRemoved => "book.removed",
            Action::BookLost => "book.lost",
            Action::BookDamaged => "book.damaged",
            Action::BookRepaired => "book.repaired",
            Action::MemberAdded => "member.added",
            Action::BookLent => "book.lent",
            Action::BookReturned => "book.returned",
        }
    }

    /// The opposite of `as_str`. `None` for a name Libris does not know.
    pub fn parse(name: &str) -> Option<Self> {
        let all = [
            Action::BookAdded,
            Action::BookRemoved,
            Action::BookLost,
            Action::BookDamaged,
            Action::BookRepaired,
            Action::MemberAdded,
            Action::BookLent,
            Action::BookReturned,
        ];
        all.into_iter().find(|action| action.as_str() == name)
    }
}

/// One line of the audit log. Events are only ever added, never changed or
/// removed: the log is history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    at: i64,
    actor: String,
    action: Action,
    subject: String,
}

impl Event {
    /// `subject` says what was changed, in words: `book 7 "Dune"`.
    pub fn new(origin: &Origin, action: Action, subject: impl Into<String>) -> Self {
        Self {
            at: origin.at(),
            actor: origin.actor().to_string(),
            action,
            subject: subject.into(),
        }
    }

    /// Rebuilds a stored event.
    pub fn stored(
        at: i64,
        actor: impl Into<String>,
        action: Action,
        subject: impl Into<String>,
    ) -> Self {
        Self {
            at,
            actor: actor.into(),
            action,
            subject: subject.into(),
        }
    }

    pub fn at(&self) -> i64 {
        self.at
    }

    /// Who made the change, as `Actor` displays it. Kept as text: the log
    /// must still read correctly after the account is removed.
    pub fn actor(&self) -> &str {
        &self.actor
    }

    pub fn action(&self) -> Action {
        self.action
    }

    pub fn subject(&self) -> &str {
        &self.subject
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actors_read_naturally() {
        let alice = Username::new("alice").unwrap();
        assert_eq!(Actor::Librarian(alice.clone()).to_string(), "alice");
        let token = Actor::Token {
            user: alice,
            token: "ci".into(),
        };
        assert_eq!(token.to_string(), "alice (token \"ci\")");
        assert_eq!(Actor::CommandLine.to_string(), "command line");
    }

    #[test]
    fn every_action_name_round_trips() {
        for action in [
            Action::BookAdded,
            Action::BookRemoved,
            Action::BookLost,
            Action::BookDamaged,
            Action::BookRepaired,
            Action::MemberAdded,
            Action::BookLent,
            Action::BookReturned,
        ] {
            assert_eq!(Action::parse(action.as_str()), Some(action));
        }
        assert_eq!(Action::parse("book.eaten"), None);
    }

    #[test]
    fn an_event_takes_who_and_when_from_its_origin() {
        let origin = Origin::new(Actor::CommandLine, 1_800_000_000);
        let event = Event::new(&origin, Action::BookLost, "book 1 \"Dune\"");
        assert_eq!(event.at(), 1_800_000_000);
        assert_eq!(event.actor(), "command line");
        assert_eq!(event.action(), Action::BookLost);
    }
}
