//! What the resolver refuses: a path from another model, `outer` without
//! an enclosing query, a multi-valued path where one row is needed.

use super::*;

#[test]
fn path_from_another_model_is_refused() {
    let e = err(Query::<Book>::new().filter(author().col::<String>("name").eq("Hugo")));
    assert_eq!(
        e,
        Error::RootMismatch {
            column: "name".into(),
            path_root: "author",
            scope_root: "book".into()
        }
    );
    assert_eq!(
        e.to_string(),
        "the path to `name` starts from `author` but the query is on `book`, and no query \
         around it is on `author`"
    );
}

#[test]
fn any_from_another_model_is_refused() {
    let e = err(Query::<Book>::new().filter(author().hop(&AUTHOR_BOOKS).any(Cond::Const(true))));
    assert!(matches!(
        e,
        Error::RootMismatch {
            path_root: "author",
            ..
        }
    ));
}

#[test]
fn outer_without_enclosing_query_is_refused() {
    let e = err(Query::<Book>::new().filter(
        book()
            .col::<i64>("id")
            .eq(book().col::<i64>("author_id").outer()),
    ));
    assert_eq!(
        e,
        Error::NoOuterScope {
            column: "author_id".into()
        }
    );
}

#[test]
fn multi_valued_in_order_by_or_select_is_refused() {
    let rating = || book().hop(&BOOK_REVIEWS).col::<i64>("rating");
    assert_eq!(
        err(Query::<Book>::new().order_by([rating().asc()])),
        Error::MultiValued {
            relation: "reviews"
        }
    );
    assert_eq!(
        err(Query::<Book>::new().select(rating())),
        Error::MultiValued {
            relation: "reviews"
        }
    );
}

#[test]
fn is_null_through_multi_valued_is_refused() {
    let e = err(Query::<Book>::new().filter(book().hop(&BOOK_REVIEWS).col::<i64>("id").is_null()));
    assert!(matches!(e, Error::Unsupported(_)));
    assert!(e.to_string().contains("any(..)"));
}

#[test]
fn through_refuses_a_hop_to_another_model() {
    assert!(Query::<Book>::new().through::<i64>(&BOOK_TAGS).is_err());
    assert!(
        Query::<Review>::new()
            .through::<i64>(&BOOK_REVIEWS)
            .is_err()
    );
}
