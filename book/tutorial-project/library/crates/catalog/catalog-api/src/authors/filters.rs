//! Author filters.

use catalog_models::Author;
use zeste::FilterSet;

/// What the list of authors filters on.
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Author)]
pub struct AuthorFilters {
    // zeste: syntax reminder, delete when done ------------------------
    // #[filter(path = Author::name())]                  pub name: Option<String>,
    // #[filter(path = Author::status(), alias = "status")] pub statuses: Option<Vec<Status>>,
    // -----------------------------------------------------------------
}
