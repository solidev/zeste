//! A path of a query around, written without `.outer()`: the nearest query
//! on its table, so that a condition written once serves in a query on its
//! table and in a sub-query of it.

use zeste_query::Typed;

use super::*;

/// A book with an author and a good review: a column, a foreign key and a
/// relation to many.
fn liked() -> Cond {
    book().col::<String>("title").ne("")
        & book().hop(&BOOK_AUTHOR).col::<String>("name").eq("Verne")
        & book().hop(&BOOK_REVIEWS).col::<i64>("rating").ge(4)
}

fn reviews_of_the_book() -> Query<Review> {
    let key = book().col::<i64>("id").outer();
    Query::<Review>::new().filter(review().col::<i64>("book_id").eq(key))
}

#[test]
fn a_column_is_read_as_with_outer() {
    let title = || book().col::<String>("title");
    let with = |title: Typed<String>| {
        let alike = review().col::<String>("status").eq(title);
        sql(Query::<Book>::new().filter(reviews_of_the_book().filter(alike).exists()))
    };
    assert_eq!(with(title().expr()), with(title().outer()));
}

#[test]
fn a_condition_serves_at_the_top_and_in_a_subquery() {
    insta::assert_snapshot!(sql(Query::<Book>::new().filter(liked())));
    let inside = reviews_of_the_book().filter(liked()).exists();
    insta::assert_snapshot!(sql(Query::<Book>::new().filter(inside)));
}

#[test]
fn two_levels_down_and_in_a_case() {
    let tagged = Query::<Tag>::new().filter(
        func::case::<i64>()
            .when(liked(), 1)
            .end()
            .eq(tag().col::<i64>("id")),
    );
    let inside = reviews_of_the_book().filter(tagged.exists()).exists();
    insta::assert_snapshot!(sql(Query::<Book>::new().filter(inside)));
}

#[test]
fn a_count_of_the_query_around() {
    let reviews = book().hop(&BOOK_REVIEWS).count();
    let inside = reviews_of_the_book().filter(review().col::<i64>("rating").eq(reviews));
    insta::assert_snapshot!(sql(Query::<Book>::new().filter(inside.exists())));
}

/// A foreign key of the reviews named as one of the books.
static REVIEW_EDITOR: Hop = fk("editor", "book_id", "author", true);

#[test]
fn a_join_here_is_not_required_by_a_path_of_around() {
    // Both reach an `editor`: the filter on the book's leaves the review's
    // a `LEFT JOIN`.
    let inner = reviews_of_the_book()
        .filter(review().hop(&REVIEW_EDITOR).col::<String>("name").is_null())
        .filter(book().hop(&BOOK_EDITOR).col::<String>("name").eq("Hetzel"));
    let text = sql(Query::<Book>::new().filter(inner.exists()));
    assert!(
        text.contains("LEFT JOIN \"author\" AS \"t1__editor\""),
        "{text}"
    );
    assert!(
        text.contains("LEFT JOIN \"author\" AS \"editor\""),
        "{text}"
    );
}

#[test]
fn the_same_table_is_this_query() {
    let same = Query::<Book>::new().filter(book().col::<i64>("id").eq(3));
    insta::assert_snapshot!(sql(Query::<Book>::new().filter(same.exists())));
}
