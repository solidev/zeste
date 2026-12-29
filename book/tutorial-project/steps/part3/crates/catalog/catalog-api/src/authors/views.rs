//! The authors resource.

use catalog_models::Author;
use zeste::Resource;

use super::filters::AuthorFilters;
use super::serializers::{AuthorIn, AuthorOut};

/// Everyone reads and writes the authors.
#[derive(Resource)]
#[resource(
    model = Author,
    path = "authors",
    out = AuthorOut,
    filters = AuthorFilters,
    input = AuthorIn,
    delete
)]
#[rule(anyone)]
pub struct AuthorResource;
