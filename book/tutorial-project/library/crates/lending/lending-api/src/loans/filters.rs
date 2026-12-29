//! Loan filters.

use lending_models::Loan;
use zeste::FilterSet;

/// What the list of loans filters on.
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Loan)]
pub struct LoanFilters {
    // zeste: syntax reminder, delete when done ------------------------
    // #[filter(path = Loan::name())]                  pub name: Option<String>,
    // #[filter(path = Loan::status(), alias = "status")] pub statuses: Option<Vec<Status>>,
    // -----------------------------------------------------------------
}
