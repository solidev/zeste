//! Multi-valued relations: a filter through one becomes an `EXISTS`, nested,
//! correlated, its parameters numbered across sub-queries; `outer`.

use super::*;

#[test]
fn multi_valued_filter_becomes_exists() {
    let q = Query::<Book>::new().filter(book().hop(&BOOK_REVIEWS).col::<i64>("rating").ge(4));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn exclude_keeps_the_rows_where_the_condition_is_unknown() {
    let status = || review().col::<String>("status");
    // `exclude`: everything but the matches. `filter(!…)`: plain SQL.
    let q = Query::<Review>::new()
        .exclude(status().eq("spam"))
        .exclude(status().eq("draft") & review().col::<i64>("rating").lt(2))
        .filter(!status().eq("hidden"))
        .exclude(status().is_null());
    insta::assert_snapshot!(sql(q));
}

#[test]
fn multi_valued_exclude_becomes_not_exists() {
    let q = Query::<Book>::new().exclude(book().hop(&BOOK_TAGS).col::<i64>("id").in_([1, 2]));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn two_filters_on_a_relation_are_two_rows() {
    // Two separate filters: two EXISTS, so two possibly distinct reviews.
    let reviews = book().hop(&BOOK_REVIEWS);
    let q = Query::<Book>::new()
        .filter(reviews.col::<i64>("rating").ge(4))
        .filter(reviews.col::<String>("status").eq("published"));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn any_groups_conditions_on_the_same_row() {
    // A single EXISTS: the same review is rated 4+ and published.
    let q = Query::<Book>::new().filter(book().hop(&BOOK_REVIEWS).any(
        review().col::<i64>("rating").ge(4) & review().col::<String>("status").eq("published"),
    ));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn multi_valued_after_fk_joins_the_prefix_outside() {
    // author (FK) is joined in the query, books (reverse) opens the EXISTS,
    // editor (FK) is joined in the subquery.
    let q = Query::<Book>::new().filter(
        book()
            .hop(&BOOK_AUTHOR)
            .hop(&AUTHOR_BOOKS)
            .hop(&BOOK_EDITOR)
            .col::<String>("name")
            .eq("Hetzel"),
    );
    insta::assert_snapshot!(sql(q));
}

#[test]
fn nested_multi_valued_nests_exists() {
    // Authors with a book that carries tag 7.
    let q = Query::<Author>::new().filter(
        author()
            .hop(&AUTHOR_BOOKS)
            .hop(&BOOK_TAGS)
            .col::<i64>("id")
            .eq(7),
    );
    insta::assert_snapshot!(sql(q));
}

#[test]
fn lifted_leaf_turns_other_columns_into_outer_refs() {
    // Books with a review whose rating exceeds the book id: the book column
    // is read in the enclosing query.
    let q = Query::<Book>::new().filter(
        book()
            .hop(&BOOK_REVIEWS)
            .col::<i64>("rating")
            .gt(book().col::<i64>("id")),
    );
    insta::assert_snapshot!(sql(q));
}

#[test]
fn correlated_exists_can_join_in_the_outer_query() {
    // The subquery reads `author.country_id` from the enclosing query: the
    // `author` join is added to the enclosing query.
    let same_country = Query::<Author>::new()
        .filter(author().col::<String>("name").eq("Verne"))
        .filter(
            author()
                .col::<i64>("country_id")
                .eq(book().hop(&BOOK_AUTHOR).col::<i64>("country_id").outer()),
        )
        .exists();
    let q = Query::<Book>::new().filter(same_country);
    insta::assert_snapshot!(sql(q));
}

#[test]
fn params_are_numbered_across_subqueries() {
    let tagged = book()
        .hop(&BOOK_TAGS)
        .any(tag().col::<String>("name").eq("classique"));
    let q = Query::<Book>::new()
        .filter(book().col::<i64>("id").in_([1, 2, 3]))
        .filter(tagged)
        .filter(book().col::<String>("title").ne("x"));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn outer_reaches_the_enclosing_query_on_that_table() {
    // Two levels down, `.outer()` on a book column means the query on
    // books, not the query on reviews in between.
    let tagged = Query::<Tag>::new()
        .filter(
            tag()
                .col::<String>("name")
                .eq(book().col::<String>("title").outer()),
        )
        .filter(
            tag()
                .col::<i64>("id")
                .eq(review().col::<i64>("rating").outer()),
        );
    let reviewed = Query::<Review>::new()
        .filter(
            review()
                .col::<i64>("book_id")
                .eq(book().col::<i64>("id").outer()),
        )
        .filter(tagged.exists());
    let q = Query::<Book>::new().filter(reviewed.exists());
    insta::assert_snapshot!(sql(q));
}
