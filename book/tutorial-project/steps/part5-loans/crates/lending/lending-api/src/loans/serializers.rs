//! Loan serializers.

use lending_models::Loan;

/// A loan as the API shows it.
#[zeste::serializer(model = Loan, fields = all, mandatory(id))]
pub struct LoanOut;

/// What a member writes to borrow a book: only the book. The borrower is
/// who is signed in, and the date is today.
#[zeste::input(model = Loan, fields(book))]
pub struct LoanIn;
