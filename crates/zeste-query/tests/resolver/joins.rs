//! Joins: a prefix shared is joined once, a nullable key inner or left by
//! where it is read, long aliases kept apart.

use super::*;

#[test]
fn shared_prefix_is_joined_once() {
    // Two paths through `author`, a third that extends it: two joins.
    let a = book().hop(&BOOK_AUTHOR);
    let q = Query::<Book>::new()
        .filter(a.col::<String>("name").eq("Hugo"))
        .select((
            book().col::<i64>("id"),
            a.col::<String>("name"),
            a.hop(&AUTHOR_COUNTRY).col::<String>("code"),
        ));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn nullable_fk_is_inner_under_and() {
    // The filter rejects NULL and is conjunctive: INNER is safe.
    let q = Query::<Book>::new().filter(
        book().hop(&BOOK_EDITOR).col::<String>("name").eq("Hetzel") & book().col::<i64>("id").gt(0),
    );
    insta::assert_snapshot!(sql(q));
}

#[test]
fn nullable_fk_stays_left_under_or() {
    // A book without an editor must be able to come out through the other OR branch.
    let q = Query::<Book>::new().filter(
        book().hop(&BOOK_EDITOR).col::<String>("name").eq("Hetzel")
            | book().col::<String>("title").eq("Anonyme"),
    );
    insta::assert_snapshot!(sql(q));
}

#[test]
fn nullable_fk_stays_left_under_not_and_is_null() {
    let editor = book().hop(&BOOK_EDITOR);
    let q = Query::<Book>::new()
        .exclude(editor.col::<String>("name").eq("Hetzel"))
        .filter(editor.col::<i64>("country_id").is_null());
    insta::assert_snapshot!(sql(q));
}

#[test]
fn inner_does_not_cross_a_left_parent() {
    // editor is LEFT (under OR): country, required nowhere, stays LEFT, and
    // author (non-null FK) stays INNER.
    let q = Query::<Book>::new().filter(
        book()
            .hop(&BOOK_EDITOR)
            .hop(&AUTHOR_COUNTRY)
            .col::<String>("code")
            .eq("FR")
            | book()
                .hop(&BOOK_AUTHOR)
                .hop(&AUTHOR_COUNTRY)
                .col::<String>("code")
                .eq("FR"),
    );
    insta::assert_snapshot!(sql(q));
}

#[test]
fn distinct_from_does_not_promote() {
    let q = Query::<Book>::new().filter(
        book()
            .hop(&BOOK_EDITOR)
            .col::<String>("name")
            .distinct_from("Hetzel"),
    );
    insta::assert_snapshot!(sql(q));
}

/// PostgreSQL cuts a name at 63 bytes: two joins whose aliases start
/// alike for that long would be one. A long alias ends with a hash.
#[test]
fn long_aliases_stay_apart() {
    static FIRST: Hop = fk(
        "the_author_who_wrote_the_first_edition_of_this_book_long_ago_one",
        "author_id",
        "author",
        false,
    );
    static SECOND: Hop = fk(
        "the_author_who_wrote_the_first_edition_of_this_book_long_ago_two",
        "editor_id",
        "author",
        false,
    );
    let q = Query::<Book>::new()
        .filter(book().hop(&FIRST).col::<String>("name").eq("Zola"))
        .filter(book().hop(&SECOND).col::<String>("name").eq("Hugo"));
    let text = sql(q);
    let aliases: std::collections::BTreeSet<&str> = text
        .split('"')
        .filter(|part| part.starts_with("the_author_who_wrote"))
        .collect();
    assert_eq!(aliases.len(), 2, "{text}");
    assert!(aliases.iter().all(|alias| alias.len() <= 63), "{aliases:?}");
}
