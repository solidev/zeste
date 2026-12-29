//! The authors resource.

use catalog_models::Author;
use zeste::Resource;

use super::filters::AuthorFilters;
use super::serializers::{AuthorIn, AuthorOut};

/// Everyone reads the authors; the staff writes them.
#[derive(Resource)]
#[resource(
    model = Author,
    path = "authors",
    out = AuthorOut,
    filters = AuthorFilters,
    input = AuthorIn,
    delete
)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve))]
pub struct AuthorResource;
