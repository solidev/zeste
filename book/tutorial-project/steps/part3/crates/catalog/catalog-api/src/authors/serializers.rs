//! Author serializers.

use catalog_models::Author;

/// An author as the API shows it.
#[zeste::serializer(model = Author, fields = all, mandatory(id))]
pub struct AuthorOut {
    /// How many books the library has by this author.
    #[annotated(expr = Author::books().count(), on_request)]
    pub books_count: Option<i64>,
}

/// What can be written on an author.
#[zeste::input(model = Author, fields = all)]
pub struct AuthorIn;
