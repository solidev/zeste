//! `#[derive(Model)]`'s refusals.

use syn::parse_quote;

use super::says;
use crate::model::expand;

/// The struct and `#[model(..)]`.
#[test]
fn the_struct() {
    says(
        expand(parse_quote!(
            enum Kind {
                A,
            }
        )),
        "Model can only be derived on a struct",
    );
    says(
        expand(parse_quote!(
            #[model(table = "t")]
            struct Pair(i64, i64);
        )),
        "Model needs named fields",
    );
    says(
        expand(parse_quote!(
            struct Book {
                id: i64,
            }
        )),
        "missing `#[model(table = \"…\")]`",
    );
    says(
        expand(parse_quote!(
            #[model(table = "book", tabel = "x")]
            struct Book {
                id: i64,
            }
        )),
        "unknown key: expected `table`, `pk`, `tree`, `database`, `scoped`, `manual_key`, `elsewhere`, `key_name`, `prefix`, `key`, `behaviours`, `hooks` or `grants(..)`",
    );
    says(
        expand(parse_quote!(
            #[model(table = "book")]
            struct Book {
                title: String,
            }
        )),
        "the model has no `id` field for its primary key",
    );
    says(
        expand(parse_quote!(
            #[model(table = "book")]
            struct Book<T> {
                id: i64,
                extra: T,
            }
        )),
        "a model cannot be generic",
    );
}

/// The fields: their types, their keys, the relations' names.
#[test]
fn fields() {
    says(
        expand(parse_quote!(
            #[model(table = "book")]
            struct Book {
                id: i64,
                cover: (i32, i32),
            }
        )),
        "cannot tell the SQL type of this field: give it, #[column(sql = \"…\")]",
    );
    says(
        expand(parse_quote!(
            #[model(table = "book")]
            struct Book {
                id: i64,
                #[fk(Author)]
                written_by: i64,
            }
        )),
        "a foreign key field is named `<relation>_id`",
    );
    says(
        expand(parse_quote!(
            #[model(table = "book")]
            struct Book {
                id: i64,
                #[fk(Author, on_delete = forget)]
                author_id: i64,
            }
        )),
        "unknown action `forget`: expected cascade, set_null, restrict or no_action",
    );
    says(
        expand(parse_quote!(
            #[model(table = "book")]
            #[reverse(name = author, model = Review, fk = "book_id")]
            struct Book {
                id: i64,
                #[fk(Author)]
                author_id: i64,
            }
        )),
        "two relations are named `author`: give one of them another `name`",
    );
    says(
        expand(parse_quote!(
            #[model(table = "book")]
            #[reverse(name = title, model = Review, fk = "book_id")]
            struct Book {
                id: i64,
                title: String,
            }
        )),
        "`title` is both a column and a relation",
    );
    says(
        expand(parse_quote!(
            #[model(table = "book")]
            struct Book {
                id: i64,
                #[fk(table = "author", reverse = books)]
                author_id: i64,
            }
        )),
        "its relation is declared where both models are seen, zeste::relations! { .. }",
    );
    says(
        expand(parse_quote!(
            #[model(table = "book")]
            struct Book {
                id: i64,
                #[fk(Author, table = "author")]
                author_id: i64,
            }
        )),
        "expected `name = <relation>`, `reverse = <relation>`, `on_delete = <action>`",
    );
}

/// Indexes, uniqueness and conditions.
#[test]
fn constraints() {
    let with = |attr: syn::Attribute| -> syn::DeriveInput {
        parse_quote!(
            #[model(table = "book")]
            #attr
            struct Book {
                id: i64,
                title: String,
            }
        )
    };
    says(
        expand(with(parse_quote!(#[index(on(titel))]))),
        "the model has no column `titel`",
    );
    says(
        expand(with(parse_quote!(#[index(sql = "(lower(title))")]))),
        "an index written by hand needs its name",
    );
    says(
        expand(with(parse_quote!(#[index(on(title), sql = "(title)")]))),
        "not both",
    );
    says(
        expand(with(parse_quote!(#[index(name = "x")]))),
        "an index says what it is on",
    );
    says(
        expand(with(parse_quote!(#[index(on(title), unique)]))),
        "columns unique together are #[unique(on(..))] (with `index` for a unique index)",
    );
    says(
        expand(with(
            parse_quote!(#[unique(on(title), where = "title <> ''")]),
        )),
        "a unique with a condition is a partial unique index",
    );
    says(
        expand(with(parse_quote!(#[unique(on(title), variant = Id)]))),
        "two uniques of `Book` are the variant `BookUnique::Id`",
    );
    says(
        expand(with(parse_quote!(#[unique(name = "x")]))),
        "missing `on(columns)`",
    );
    says(
        expand(with(parse_quote!(#[check(sql = "id > 0")]))),
        "missing `name = \"…\"`",
    );
    assert!(
        expand(with(
            parse_quote!(#[unique(on(id, title), name = "book_uniq")])
        ))
        .is_ok()
    );
    assert!(
        expand(with(parse_quote!(
            #[unique(on(title), where = "title <> ''", index, variant = ByTitle)]
        )))
        .is_ok()
    );
}
