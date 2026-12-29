//! The loans resource.

use lending_models::Loan;
use zeste::Resource;

use super::filters::LoanFilters;
use super::serializers::{LoanIn, LoanOut};

/// Signed-in users read and write the loans.
#[derive(Resource)]
#[resource(
    model = Loan,
    path = "loans",
    out = LoanOut,
    filters = LoanFilters,
    input = LoanIn,
    delete
)]
#[rule(authenticated)]
// zeste: syntax reminder, delete when done ----------------------------
// #[rule(anyone, actions(list, retrieve))]   reading is open, writing is not
// #[rule(group("managers_*"))]               a group, by its slug
// #[search(Loan::name(), unaccent)]
// #[ordering(by(id, name), default("name"))]
// ---------------------------------------------------------------------
pub struct LoanResource;
