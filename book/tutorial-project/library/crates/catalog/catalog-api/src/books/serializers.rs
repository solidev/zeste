//! Book serializers.

use catalog_models::Book;

use crate::authors::AuthorOut;

/// A book as the API shows it: every column, and its author on request.
#[zeste::serializer(model = Book, fields = all, mandatory(id))]
pub struct BookOut {
    /// The whole author, when the client asks for it.
    #[nested(key = author_id, on_request)]
    pub author_details: Option<AuthorOut>,
}

/// What can be written on a book.
#[zeste::input(model = Book, fields = all)]
pub struct BookIn;
