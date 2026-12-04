use chrono::NaiveDate;
use libris::LibrisError;
use libris::domain::book::{Book, BookId};
use libris::domain::loan::LoanId;
use libris::domain::member::{Member, MemberId};
use libris::repository::{BookRepository, LoanRepository, MemberRepository};
use libris::service::library::LibraryService;

use super::Command;

/// Runs one command and returns the text to show the user.
///
/// It returns the text instead of printing it, so tests can check it
/// and `main` decides where it goes. `today` is passed in because the
/// CLI is the layer that reads the clock; the service never does.
pub fn execute<B, M, L>(
    service: &mut LibraryService<B, M, L>,
    command: Command,
    today: NaiveDate,
) -> Result<String, LibrisError>
where
    B: BookRepository,
    M: MemberRepository,
    L: LoanRepository,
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
            service.add_book(book)?;
            Ok(message)
        }
        Command::ListBooks => {
            let books = service.list_books();
            if books.is_empty() {
                return Ok("no books".to_string());
            }
            let lines: Vec<String> = books
                .iter()
                .map(|b| format!("{b} [{}]", b.status()))
                .collect();
            Ok(lines.join("\n"))
        }
        Command::AddMember { id, name, email } => {
            let member = Member::new(MemberId(id), name, email)?;
            let message = format!("added {member}");
            service.add_member(member)?;
            Ok(message)
        }
        Command::ListMembers => {
            let members = service.list_members();
            if members.is_empty() {
                return Ok("no members".to_string());
            }
            let lines: Vec<String> = members.iter().map(|m| m.to_string()).collect();
            Ok(lines.join("\n"))
        }
        Command::Lend { book, member, date } => {
            let loan_id =
                service.lend_book(BookId(book), MemberId(member), date.unwrap_or(today))?;
            let due = service.get_loan(loan_id)?.due_date();
            Ok(format!(
                "loan {loan_id}: book {book} lent to member {member}, due {due}"
            ))
        }
        Command::Return { loan, date } => {
            service.return_book(LoanId(loan), date.unwrap_or(today))?;
            Ok(format!("loan {loan} returned"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libris::repository::in_memory::{
        InMemoryBookRepository, InMemoryLoanRepository, InMemoryMemberRepository,
    };

    type TestService =
        LibraryService<InMemoryBookRepository, InMemoryMemberRepository, InMemoryLoanRepository>;

    fn service() -> TestService {
        LibraryService::new(
            InMemoryBookRepository::new(),
            InMemoryMemberRepository::new(),
            InMemoryLoanRepository::new(),
        )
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
        execute(s, command, today())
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
}
