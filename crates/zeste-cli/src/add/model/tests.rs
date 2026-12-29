use super::source::{model_file, zeste_types};

/// Fields of the types given, each named `f`.
fn fields(types: &[&str]) -> Vec<(String, String)> {
    types
        .iter()
        .map(|t| ("f".to_owned(), (*t).to_owned()))
        .collect()
}

#[test]
fn jiff_types_by_their_name() {
    assert_eq!(
        zeste_types(&fields(&["Option<Date>", "Timestamp", "i32"])),
        [
            ("Date", "zeste::db::jiff::civil::Date"),
            ("Timestamp", "zeste::db::jiff::Timestamp")
        ]
    );
    // Written with its path, or another name: nothing to import.
    assert!(zeste_types(&fields(&["jiff::civil::Date", "MyDate", "String"])).is_empty());
}

#[test]
fn a_type_of_the_crate_is_not_jiffs() {
    let siblings = ["Date".to_owned()];
    let source = model_file("Book", "catalog_book", &fields(&["Date"]), &siblings, true);
    assert!(source.contains("use crate::Date;"), "{source}");
    assert!(!source.contains("jiff"), "{source}");
}

#[test]
fn zeste_types_by_their_name() {
    assert_eq!(
        zeste_types(&fields(&["Option<Interval>"])),
        [("Interval", "zeste::db::types::Interval")]
    );
    assert!(zeste_types(&fields(&["zeste::db::types::Interval", "i32"])).is_empty());
}

#[test]
fn a_file_with_its_imports() {
    let siblings = ["Author", "AuthorId", "Status", "Book", "BookId"].map(str::to_owned);
    let source = model_file(
        "Book",
        "catalog_book",
        &fields(&["Interval", "Time", "AuthorId", "Option<BookId>", "Status"]),
        &siblings,
        true,
    );
    assert!(
        source.starts_with(
            "//! Book: the table `catalog_book`.\n\n\
             use crate::{AuthorId, Status};\n\
             use zeste::db::jiff::civil::Time;\n\
             use zeste::db::types::Interval;\n\
             use zeste::prelude::*;\n\n\
             /// A book.\n"
        ),
        "{source}"
    );
    // Its own key is the derive's, beside it: not imported.
    assert!(!source.contains("crate::{AuthorId, BookId"), "{source}");
}
