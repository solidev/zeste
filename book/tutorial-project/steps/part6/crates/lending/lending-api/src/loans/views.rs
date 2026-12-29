//! The loans resource.

use catalog_models::{Book, BookStatus};
use lending_models::Loan;
use zeste::api::resource::Writes;
use zeste::api::{ApiError, Ctx, QueryParams, resource};
use zeste::prelude::*;
use zeste::{Resource, actions};

use super::filters::LoanFilters;
use super::serializers::{LoanIn, LoanInField, LoanOut};

/// What a user sees of the loans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanMode {
    /// The librarians: every loan.
    All,
    /// A member: their own loans.
    Own,
}

/// Members borrow books and give them back; librarians see every loan.
#[derive(Resource)]
#[resource(
    model = Loan,
    path = "loans",
    out = LoanOut,
    filters = LoanFilters,
    input = LoanIn,
    mode = LoanMode,
    hooks, hooks_write(borrower),
    actions
)]
#[rule(staff, mode = LoanMode::All)]
#[rule(authenticated, actions(list, retrieve, create, give_back), mode = LoanMode::Own)]
#[mode(LoanMode::All, query = Query::new())]
#[mode(LoanMode::Own, query = Loan::of(user), hide(borrower))]
#[ordering(by(id, borrowed_on), default("-borrowed_on"))]
pub struct LoanResource;

impl Writes for LoanResource {
    /// A book can only be borrowed when it is on the shelves. A new loan
    /// is the signed-in user's.
    async fn creating(
        ctx: &Ctx,
        input: &LoanIn,
        insert: Insert<Loan>,
    ) -> Result<Insert<Loan>, ApiError> {
        let user = ctx.user.as_ref().ok_or(ApiError::Unauthorized)?;
        let book = input.book_id.unwrap_or_default();
        let withdrawn = Query::<Book>::new()
            .filter(Book::id().eq(book))
            .filter(Book::status().eq(BookStatus::Withdrawn));
        if ctx.db.count(&withdrawn).await? > 0 {
            return Err(ApiError::field(
                LoanInField::Book,
                "This book is withdrawn.",
            ));
        }
        let out = Query::<Loan>::new()
            .filter(Loan::book_id().eq(book))
            .filter(Loan::returned_on().is_null());
        if ctx.db.count(&out).await? > 0 {
            return Err(ApiError::field(
                LoanInField::Book,
                "This book is already lent.",
            ));
        }
        Ok(insert.value(Loan::borrower_id(), user.id))
    }
}

#[actions]
impl LoanResource {
    /// Gives the book back: the loan is closed today.
    #[action(POST)]
    pub async fn give_back(ctx: &Ctx, mode: LoanMode, loan: Loan) -> Result<LoanOut, ApiError> {
        if loan.returned_on.is_some() {
            return Err(ApiError::BadRequest(
                "This book was already given back.".into(),
            ));
        }
        // The day it is at UTC.
        let now = zeste::db::jiff::Timestamp::now();
        let today = zeste::db::jiff::tz::TimeZone::UTC.to_datetime(now).date();
        ctx.db
            .execute(
                &Update::<Loan>::new()
                    .set(Loan::returned_on(), Some(today))
                    .filter(Loan::id().eq(loan.id)),
            )
            .await?;
        let loan = Loan {
            returned_on: Some(today),
            ..loan
        };
        resource::serialize_one::<LoanResource>(ctx, mode, loan, &QueryParams::default()).await
    }
}
