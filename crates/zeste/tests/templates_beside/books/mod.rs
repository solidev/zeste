//! A page set's templates beside its Rust: `list.html` in this folder,
//! `row.html` included beside it, `parts/note.html` below, `../shared.html`
//! above, `beside_base.html` extended from `tests/templates`.

/// The list.
#[zeste::template("list.html")]
pub struct BookList {
    pub title: &'static str,
    pub books: Vec<&'static str>,
}

/// The list's rows alone (askama's `block`, passed on).
#[zeste::template("list.html", block = "rows")]
pub struct BookRows {
    pub books: Vec<&'static str>,
}

/// A template a folder down, by its path.
#[zeste::template("parts/note.html")]
pub struct Note;
