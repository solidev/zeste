//! Author serializers.

use catalog_models::Author;

/// An author as the API shows it: every column.
#[zeste::serializer(model = Author, fields = all, mandatory(id))]
pub struct AuthorOut {
    // zeste: syntax reminder, delete when done ------------------------
    // a column written here replaces the generated one, `_` its type:
    // #[field(on_request)]                       pub notes: _,
    // #[nested(key = other_id, on_request)]      pub other_details: Option<OtherOut>,
    // #[annotated(expr = M::items().count())]    pub items_count: Option<i64>,
    // on the attribute: fields(id, name), exclude(notes), mandatory(..)
    // -----------------------------------------------------------------
}

/// What can be written on an author.
#[zeste::input(model = Author, fields = all)]
pub struct AuthorIn {
    // zeste: syntax reminder, delete when done ------------------------
    // the model gives types, lengths, keys (`fk`), defaults, unique sets;
    // what it does not say is written on a column's field, `_` its type:
    // #[input(min = 0, max = 50)]                pub seats: _,
    // #[input(choices("open", "closed"))]        pub status: _,
    // #[input(skip, optional)]                   pub reason: Option<String>,   for a hook
    // on the attribute: fields(name, other), exclude(created), validate = f
    // -----------------------------------------------------------------
}
