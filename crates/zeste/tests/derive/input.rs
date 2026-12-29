//! `#[derive(Input)]`: what it accepts, and the SQL it writes.

use serde_json::{Value, json};
use zeste::Input;
use zeste::api::ApiError;

use super::Book;

fn even(pages: &i16) -> Result<(), String> {
    if pages % 2 == 1 {
        return Err("A book has an even number of pages.".to_owned());
    }
    Ok(())
}

/// A rule across fields: each error names its field.
fn consistent(book: &BookIn) -> Result<(), Vec<(&'static str, String)>> {
    match (&book.kind, &book.rating) {
        (Some(kind), Some(Some(_))) if kind == "draft" => {
            Err(vec![("rating", "A draft is not rated.".to_owned())])
        }
        _ => Ok(()),
    }
}

#[derive(Debug, Input)]
#[input(model = Book, validate = consistent)]
struct BookIn {
    #[input(max_length = 10)]
    title: Option<String>,
    // Another JSON name, and a column that is a keyword.
    #[input(name = "type", column = type_, default = "novel")]
    #[input(choices("novel", "essay", "draft"))]
    kind: Option<String>,
    #[input(min = 2, max = 2000, validate = even)]
    pages: Option<i16>,
    // Nullable: `null` empties the column.
    #[input(max = 5.0)]
    rating: Option<Option<f32>>,
    #[input(optional)]
    keywords: Option<Vec<String>>,
    #[input(name = "author")]
    author_id: Option<i64>,
    #[input(name = "editor", column = edited_by)]
    editor: Option<Option<i64>>,
    // Read and checked, but not a column: for a hook of the resource.
    #[input(skip, optional)]
    shelves: Option<Vec<i64>>,
}

fn errors(body: Value, partial: bool) -> Value {
    match BookIn::parse(&body, partial) {
        Err(ApiError::Validation(errors)) => json!(errors),
        other => panic!("expected validation errors, got {other:?}"),
    }
}

/// A nullable field with a default, and a normalized text.
#[test]
fn nullable_defaults_and_normalized_text() {
    #[derive(Debug, Input)]
    #[input(model = Book)]
    struct Normalized {
        #[input(normalize = str::to_uppercase)]
        title: Option<String>,
        #[input(default = 2.5f32)]
        rating: Option<Option<f32>>,
    }
    let book = Normalized::parse(&json!({ "title": "  germinal " }), false).unwrap();
    // Trimmed, then upper-cased; the default given, since not sent.
    assert_eq!(book.title.as_deref(), Some("GERMINAL"));
    let sql = book.insert().to_sql().unwrap();
    assert!(format!("{:?}", sql.params).contains("2.5"), "{sql}");
    // Sent as null: null, not the default.
    let book = Normalized::parse(&json!({ "title": "x", "rating": null }), false).unwrap();
    assert!(!format!("{:?}", book.insert().to_sql().unwrap().params).contains("2.5"));
}

#[test]
fn creation_uses_defaults_and_nulls() {
    let body = json!({ "title": " Germinal ", "pages": 592, "author": 4, "editor": null,
                           "shelves": [1, 2] });
    let book = BookIn::parse(&body, false).unwrap();
    // Text is read without the spaces around it.
    assert_eq!(book.title.as_deref(), Some("Germinal"));
    assert_eq!(book.shelves, Some(vec![1, 2]));
    let insert = book.insert();
    // `type` takes its default; `rating` and `keywords`, not sent, are
    // left to the database; `editor` is set to NULL.
    insta::assert_snapshot!(insert.to_sql().unwrap().to_string());
}

#[test]
fn update_sets_only_what_was_sent() {
    let body = json!({ "rating": null, "type": "essay" });
    let update = BookIn::parse(&body, true).unwrap().update();
    let sql = update
        .filter(Book::id().eq(7))
        .to_sql()
        .unwrap()
        .to_string();
    insta::assert_snapshot!(sql);
    // Nothing sent: nothing to run, and no default sneaks in.
    assert!(BookIn::parse(&json!({}), true).unwrap().update().is_empty());
}

#[test]
fn validation() {
    // Required unless nullable, optional or with a default.
    assert_eq!(
        errors(json!({}), false),
        json!({
            "author": ["This field is required."],
            "pages": ["This field is required."],
            "title": ["This field is required."],
        })
    );
    assert_eq!(
        errors(
            json!({ "title": "A very long title", "pages": 1, "rating": 7.5, "author": 1,
                        "type": "" }),
            false
        ),
        json!({
            "title": ["Ensure this field has no more than 10 characters."],
            "pages": [
                "Ensure this value is greater than or equal to 2.",
                "A book has an even number of pages.",
            ],
            "rating": ["Ensure this value is less than or equal to 5.0."],
            "type": ["This field may not be blank."],
        })
    );
    // The rule across fields, on a partial body too.
    assert_eq!(
        errors(json!({ "type": "draft", "rating": 3.0 }), true),
        json!({ "rating": ["A draft is not rated."] })
    );
    assert_eq!(
        errors(json!({ "type": "poem" }), true),
        json!({ "type": ["\"poem\" is not a valid choice."] })
    );
    // A number that does not fit the field's type.
    assert_eq!(
        errors(json!({ "pages": 70000 }), true),
        json!({ "pages": ["Invalid value."] })
    );
    assert!(BookIn::parse(&json!("text"), false).is_err());
}
