//! Loan: the table `lending_loan`.

use catalog_models::{Book, BookId};
use zeste::db::jiff::civil::Date;
use zeste::prelude::*;
use zeste_auth::models::{User, UserId};

/// A book lent to a member of the library.
#[derive(Debug, Clone, Model)]
#[model(table = "lending_loan")]
pub struct Loan {
    pub id: LoanId,
    #[fk(Book, on_delete = cascade, reverse = loans)]
    pub book_id: BookId,
    #[fk(User, on_delete = cascade, reverse = loans)]
    pub borrower_id: UserId,
    #[column(db_default = "CURRENT_DATE")]
    pub borrowed_on: Date,
    /// Empty while the book is still out.
    pub returned_on: Option<Date>,
}

impl Loan {
    /// The loans of one user.
    pub fn of(user: &zeste::api::Identity) -> Query<Loan> {
        Query::new().filter(Loan::borrower_id().eq(user.id))
    }
}
