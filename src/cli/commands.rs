use chrono::NaiveDate;
use libris::LibrisError;
use libris::domain::book::{Book, BookId};
use libris::domain::event::Origin;
use libris::domain::loan::LoanId;
use libris::domain::member::{Member, MemberId};
use libris::repository::Store;
use libris::service::library::LibraryService;

use super::Command;

/// Runs one command and returns the text to show the user.
///
/// It returns the text instead of printing it, so tests can check it
/// and `main` decides where it goes. `today` is passed in because the
/// CLI is the layer that reads the clock; the service never does. `origin`
/// says who makes any change (the audit log records it).
pub fn execute<S>(
    service: &mut LibraryService<S>,
    command: Command,
    origin: &Origin,
    today: NaiveDate,
) -> Result<String, LibrisError>
where
    S: Store,
{
    match command {
        Command::AddBook {
            id,
            title,
            author,
            year,
            pages,
        } => {
            let book = Book::builder()
                .id(BookId(id))
                .title(title)
                .author(author)
                .year(year)
                .pages(pages)
                .build()?;
            let message = format!("added {book}");
            service.add_book(origin, book)?;
            Ok(message)
        }
        Command::ListBooks => Ok(book_lines(&service.list_books()?, "no books")),
        Command::FindBook { text } => {
            Ok(book_lines(&service.find_books(&text)?, "no matching books"))
        }
        Command::RemoveBook { id } => {
            let book = service.remove_book(origin, BookId(id))?;
            Ok(format!("removed {book}"))
        }
        Command::MarkLost { id } => {
            service.mark_book_lost(origin, BookId(id))?;
            book_with_status(service, id)
        }
        Command::MarkDamaged { id } => {
            service.mark_book_damaged(origin, BookId(id))?;
            book_with_status(service, id)
        }
        Command::Repair { id } => {
            service.repair_book(origin, BookId(id))?;
            book_with_status(service, id)
        }
        Command::AddMember { id, name, email } => {
            let member = Member::new(MemberId(id), name, email)?;
            let message = format!("added {member}");
            service.add_member(origin, member)?;
            Ok(message)
        }
        Command::ListMembers => {
            let members = service.list_members()?;
            if members.is_empty() {
                return Ok("no members".to_string());
            }
            let lines: Vec<String> = members.iter().map(|m| m.to_string()).collect();
            Ok(lines.join("\n"))
        }
        Command::Lend { book, member, date } => {
            let loan_id = service.lend_book(
                origin,
                BookId(book),
                MemberId(member),
                date.unwrap_or(today),
            )?;
            let due = service.get_loan(loan_id)?.due_date();
            Ok(format!(
                "loan {loan_id}: book {book} lent to member {member}, due {due}"
            ))
        }
        Command::Activity { limit } => {
            let events = service.recent_events(limit)?;
            if events.is_empty() {
                return Ok("no activity yet".to_string());
            }
            let lines: Vec<String> = events
                .iter()
                .map(|e| {
                    let when = chrono::DateTime::from_timestamp(e.at(), 0)
                        .map(|t| {
                            t.with_timezone(&chrono::Local)
                                .format("%Y-%m-%d %H:%M")
                                .to_string()
                        })
                        .unwrap_or_default();
                    format!(
                        "{when}  {}  {}  {}",
                        e.actor(),
                        e.action().as_str(),
                        e.subject()
                    )
                })
                .collect();
            Ok(lines.join("\n"))
        }
        Command::Overdue { date } => {
            let overdue = service.overdue_loans(date.unwrap_or(today))?;
            if overdue.is_empty() {
                return Ok("no overdue loans".to_string());
            }
            let lines: Vec<String> = overdue
                .iter()
                .map(|(loan, days)| {
                    format!(
                        "loan {}: book {}, member {}, due {}, {} day(s) overdue",
                        loan.id(),
                        loan.book_id(),
                        loan.member_id(),
                        loan.due_date(),
                        days
                    )
                })
                .collect();
            Ok(lines.join("\n"))
        }
        Command::Return { loan, date } => {
            service.return_book(origin, LoanId(loan), date.unwrap_or(today))?;
            Ok(format!("loan {loan} returned"))
        }
    }
}

/// One line per book with its status, or `empty` when there are none.
fn book_lines(books: &[Book], empty: &str) -> String {
    if books.is_empty() {
        return empty.to_string();
    }
    let lines: Vec<String> = books
        .iter()
        .map(|b| format!("{b} [{}]", b.status()))
        .collect();
    lines.join("\n")
}

/// One book as `[1] Dune by Frank Herbert (1965, 412 pages) [Lost]`.
fn book_with_status<S>(service: &LibraryService<S>, id: u32) -> Result<String, LibrisError>
where
    S: Store,
{
    let book = service.get_book(BookId(id))?;
    Ok(format!("{book} [{}]", book.status()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use libris::domain::event::Actor;
    use libris::repository::in_memory::InMemoryStore;

    type TestService = LibraryService<InMemoryStore>;

    fn service() -> TestService {
        LibraryService::new(InMemoryStore::new())
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// The "current" date used by every test, so none depends on the real clock.
    fn today() -> NaiveDate {
        date(2026, 1, 1)
    }

    fn add_dune(id: u32, pages: u16) -> Command {
        Command::AddBook {
            id,
            title: "Dune".into(),
            author: "Frank Herbert".into(),
            year: 1965,
            pages,
        }
    }

    fn add_alice(id: u32) -> Command {
        Command::AddMember {
            id,
            name: "Alice".into(),
            email: "alice@example.com".into(),
        }
    }

    fn run(s: &mut TestService, command: Command) -> Result<String, LibrisError> {
        execute(
            s,
            command,
            &Origin::new(Actor::CommandLine, 1_800_000_000),
            today(),
        )
    }

    /// A service with book 1 and member 1 already added.
    fn stocked() -> TestService {
        let mut s = service();
        run(&mut s, add_dune(1, 412)).unwrap();
        run(&mut s, add_alice(1)).unwrap();
        s
    }

    #[test]
    fn list_when_empty() {
        let mut s = service();
        assert_eq!(run(&mut s, Command::ListBooks), Ok("no books".to_string()));
        assert_eq!(
            run(&mut s, Command::ListMembers),
            Ok("no members".to_string())
        );
    }

    #[test]
    fn add_then_list_books() {
        let mut s = service();
        assert_eq!(
            run(&mut s, add_dune(1, 412)),
            Ok("added [1] Dune by Frank Herbert (1965, 412 pages)".to_string())
        );
        assert_eq!(
            run(&mut s, Command::ListBooks),
            Ok("[1] Dune by Frank Herbert (1965, 412 pages) [Available]".to_string())
        );
    }

    #[test]
    fn add_then_list_members() {
        let mut s = service();
        assert_eq!(
            run(&mut s, add_alice(1)),
            Ok("added [1] Alice <alice@example.com>".to_string())
        );
        assert_eq!(
            run(&mut s, Command::ListMembers),
            Ok("[1] Alice <alice@example.com>".to_string())
        );
    }

    #[test]
    fn duplicate_ids_are_errors() {
        let mut s = stocked();
        assert_eq!(
            run(&mut s, add_dune(1, 412)),
            Err(LibrisError::DuplicateBook(BookId(1)))
        );
        assert_eq!(
            run(&mut s, add_alice(1)),
            Err(LibrisError::DuplicateMember(MemberId(1)))
        );
    }

    #[test]
    fn invalid_input_is_an_error() {
        let mut s = service();
        assert_eq!(run(&mut s, add_dune(1, 0)), Err(LibrisError::InvalidPages));
        let bad_member = Command::AddMember {
            id: 1,
            name: "".into(),
            email: "a@b.c".into(),
        };
        assert_eq!(run(&mut s, bad_member), Err(LibrisError::EmptyName));
    }

    #[test]
    fn lend_uses_today_when_no_date_is_given() {
        let mut s = stocked();
        let lend = Command::Lend {
            book: 1,
            member: 1,
            date: None,
        };
        assert_eq!(
            run(&mut s, lend),
            Ok("loan 1: book 1 lent to member 1, due 2026-01-15".to_string())
        );
        assert_eq!(
            run(&mut s, Command::ListBooks),
            Ok("[1] Dune by Frank Herbert (1965, 412 pages) [Borrowed]".to_string())
        );
    }

    #[test]
    fn lend_uses_explicit_date() {
        let mut s = stocked();
        let lend = Command::Lend {
            book: 1,
            member: 1,
            date: Some(date(2026, 3, 1)),
        };
        assert_eq!(
            run(&mut s, lend),
            Ok("loan 1: book 1 lent to member 1, due 2026-03-15".to_string())
        );
    }

    #[test]
    fn lend_errors_are_passed_through() {
        let mut s = stocked();
        let unknown_member = Command::Lend {
            book: 1,
            member: 9,
            date: None,
        };
        assert_eq!(
            run(&mut s, unknown_member),
            Err(LibrisError::MemberNotFound(MemberId(9)))
        );
        let unknown_book = Command::Lend {
            book: 9,
            member: 1,
            date: None,
        };
        assert_eq!(
            run(&mut s, unknown_book),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
    }

    #[test]
    fn return_frees_the_book() {
        let mut s = stocked();
        run(
            &mut s,
            Command::Lend {
                book: 1,
                member: 1,
                date: None,
            },
        )
        .unwrap();
        assert_eq!(
            run(
                &mut s,
                Command::Return {
                    loan: 1,
                    date: None
                }
            ),
            Ok("loan 1 returned".to_string())
        );
        assert_eq!(
            run(&mut s, Command::ListBooks),
            Ok("[1] Dune by Frank Herbert (1965, 412 pages) [Available]".to_string())
        );
    }

    #[test]
    fn return_errors_are_passed_through() {
        let mut s = stocked();
        assert_eq!(
            run(
                &mut s,
                Command::Return {
                    loan: 9,
                    date: None
                }
            ),
            Err(LibrisError::LoanNotFound(LoanId(9)))
        );
    }

    #[test]
    fn overdue_reports_late_loans() {
        let mut s = stocked();
        let lend = Command::Lend {
            book: 1,
            member: 1,
            date: Some(date(2026, 1, 1)),
        };
        run(&mut s, lend).unwrap();
        assert_eq!(
            run(
                &mut s,
                Command::Overdue {
                    date: Some(date(2026, 2, 1))
                }
            ),
            Ok("loan 1: book 1, member 1, due 2026-01-15, 17 day(s) overdue".to_string())
        );
    }

    #[test]
    fn overdue_is_empty_when_nothing_is_late() {
        let mut s = stocked();
        let lend = Command::Lend {
            book: 1,
            member: 1,
            date: Some(date(2026, 1, 1)),
        };
        run(&mut s, lend).unwrap();
        assert_eq!(
            run(
                &mut s,
                Command::Overdue {
                    date: Some(date(2026, 1, 15))
                }
            ),
            Ok("no overdue loans".to_string())
        );
    }

    #[test]
    fn find_book_lists_matches() {
        let mut s = stocked();
        assert_eq!(
            run(
                &mut s,
                Command::FindBook {
                    text: "HERBERT".into()
                }
            ),
            Ok("[1] Dune by Frank Herbert (1965, 412 pages) [Available]".to_string())
        );
        assert_eq!(
            run(&mut s, Command::FindBook { text: "zzz".into() }),
            Ok("no matching books".to_string())
        );
    }

    #[test]
    fn remove_book_removes_it() {
        let mut s = stocked();
        assert_eq!(
            run(&mut s, Command::RemoveBook { id: 1 }),
            Ok("removed [1] Dune by Frank Herbert (1965, 412 pages)".to_string())
        );
        assert_eq!(run(&mut s, Command::ListBooks), Ok("no books".to_string()));
    }

    #[test]
    fn remove_book_errors_are_passed_through() {
        let mut s = stocked();
        assert_eq!(
            run(&mut s, Command::RemoveBook { id: 9 }),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
        let lend = Command::Lend {
            book: 1,
            member: 1,
            date: None,
        };
        run(&mut s, lend).unwrap();
        assert_eq!(
            run(&mut s, Command::RemoveBook { id: 1 }),
            Err(LibrisError::BookStillBorrowed(BookId(1)))
        );
    }

    #[test]
    fn damage_repair_and_loss_show_the_new_status() {
        let mut s = stocked();
        assert_eq!(
            run(&mut s, Command::MarkDamaged { id: 1 }),
            Ok("[1] Dune by Frank Herbert (1965, 412 pages) [Damaged]".to_string())
        );
        assert_eq!(
            run(&mut s, Command::Repair { id: 1 }),
            Ok("[1] Dune by Frank Herbert (1965, 412 pages) [Available]".to_string())
        );
        assert_eq!(
            run(&mut s, Command::MarkLost { id: 1 }),
            Ok("[1] Dune by Frank Herbert (1965, 412 pages) [Lost]".to_string())
        );
    }

    #[test]
    fn book_state_errors_are_passed_through() {
        let mut s = stocked();
        assert_eq!(
            run(&mut s, Command::Repair { id: 1 }),
            Err(LibrisError::BookNotDamaged)
        );
        assert_eq!(
            run(&mut s, Command::MarkLost { id: 9 }),
            Err(LibrisError::BookNotFound(BookId(9)))
        );
        let lend = Command::Lend {
            book: 1,
            member: 1,
            date: None,
        };
        run(&mut s, lend).unwrap();
        assert_eq!(
            run(&mut s, Command::MarkDamaged { id: 1 }),
            Err(LibrisError::BookStillBorrowed(BookId(1)))
        );
    }
}
