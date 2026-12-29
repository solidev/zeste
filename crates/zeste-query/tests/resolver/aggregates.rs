//! Aggregates over a relation (joined once when grouped), unions, groups and
//! `HAVING`, the latest related row, counts.

use super::*;

#[test]
fn count_of_a_relation() {
    // As a selected value, in a filter and to order by.
    let reviews = || book().hop(&BOOK_REVIEWS).count();
    let q = Query::<Book>::new()
        .filter(reviews().ge(2) & book().hop(&BOOK_TAGS).count().eq(0))
        .select((book().col::<i64>("id"), reviews().as_("reviews")))
        .order_by([reviews().desc()]);
    insta::assert_snapshot!(sql(q));
}

#[test]
fn aggregates_over_a_relation() {
    // Each is its own sub-query: two of them do not multiply each other's
    // rows, as two joined `COUNT`s would.
    let reviews = || Related::new(book().hop(&BOOK_REVIEWS), review(), None);
    let published = || reviews().filter(|r| r.col::<String>("status").eq("published"));
    let rating = |r: &Prefix| r.col::<i64>("rating");
    let q = Query::<Book>::new()
        .filter(published().count().ge(1))
        .select((
            book().col::<i64>("id"),
            published().count().as_("published"),
            published().avg(rating).as_("average"),
            reviews().sum(rating).as_("total"),
            reviews().min(rating).as_("worst"),
            reviews()
                .filter(|r| r.col::<i64>("rating").ge(4))
                .filter(|r| r.col::<String>("status").ne("spam"))
                .max(rating)
                .as_("best"),
        ))
        .order_by([published().avg(rating).desc()]);
    insta::assert_snapshot!(sql(q));
}

#[test]
fn grouped_aggregates_are_joined_once() {
    // The same relation and filter: one derived table, read three times,
    // with both aggregates. Another filter: another table.
    let published = || {
        Related::new(book().hop(&BOOK_REVIEWS), review(), None)
            .filter(|r| r.col::<String>("status").eq("published"))
            .grouped()
    };
    let all = || Related::new(book().hop(&BOOK_REVIEWS), review(), None).grouped();
    let rating = |r: &Prefix| r.col::<i64>("rating");
    let q = Query::<Book>::new()
        .filter(published().avg(rating).is_not_null() & all().count().ge(2))
        .select((
            book().col::<i64>("id"),
            published().avg(rating).as_("average"),
            published().count().as_("published"),
        ))
        .order_by([published().avg(rating).desc()]);
    insta::assert_snapshot!(sql(q));
}

#[test]
fn grouped_aggregates_through_a_link_table_and_a_foreign_key() {
    // Through a link table: the groups are the link's origins.
    let tags = || Related::new(book().hop(&BOOK_TAGS), tag(), None).grouped();
    let q = Query::<Book>::new()
        .select((book().col::<i64>("id"), tags().count().as_("tags")))
        .order_by([tags().count().desc()]);
    insta::assert_snapshot!("grouped_m2m", sql(q));
    // After a foreign key: joined to the table the key leads to.
    let of_book = review().hop(&REVIEW_BOOK);
    let reviews = Related::new(of_book.hop(&BOOK_REVIEWS), review(), None).grouped();
    let q = Query::<Review>::new().select((
        review().col::<i64>("id"),
        reviews.count().as_("reviews_of_the_same_book"),
    ));
    insta::assert_snapshot!("grouped_after_fk", sql(q));
    // Not after another multi-valued relation.
    let books = author().hop(&AUTHOR_BOOKS);
    let far = Related::new(books.hop(&BOOK_REVIEWS), review(), None).grouped();
    assert!(
        Query::<Author>::new()
            .select(far.count().as_("n"))
            .to_sql()
            .is_err()
    );
}

#[test]
fn union_of_queries_on_the_same_model() {
    const SCORE: Extra<i64> = Extra::new("score");
    let scored = |q: Query<Book>, score: i64| q.extra(SCORE, func::int(score));
    let by_author = scored(
        Query::<Book>::new().filter(book().col::<i64>("author_id").eq(4)),
        0,
    );
    let by_review = scored(
        Query::<Book>::new()
            .filter(book().hop(&BOOK_REVIEWS).col::<i64>("rating").ge(4))
            .order_by([book().col::<i64>("id").asc()])
            .limit(10),
        20,
    );
    // The union is a query on books: a filter through a relation, an
    // ordering by the extra value, a page.
    let score = || SCORE.value();
    let q = by_author
        .union(by_review)
        .filter(book().hop(&BOOK_AUTHOR).col::<String>("name").eq("Zola"))
        .order_by([score().desc(), book().col::<i64>("id").asc()])
        .limit(5);
    insta::assert_snapshot!("union", sql(q.clone()));
    insta::assert_snapshot!("union_count", q.count().to_sql().unwrap().to_string());
    // The extra value of a plain query is its own expression.
    let plain = scored(Query::<Book>::new(), 7).order_by([score().desc()]);
    insta::assert_snapshot!("extra_value", sql(plain));

    // Branches must agree on their extra values, and read the model.
    let uneven = Query::<Book>::new().union(scored(Query::<Book>::new(), 1));
    assert!(matches!(err(uneven), Error::Unsupported(_)));
    // Columns given without their types: with them, the two branches
    // would not be queries of the same type, and this would not compile.
    let narrowed = Query::<Book>::new()
        .select(vec![book().col::<i64>("id").into()])
        .union_all(Query::<Book>::new());
    assert!(matches!(err(narrowed), Error::Unsupported(_)));
    let unknown = Query::<Book>::new().order_by([score().desc()]);
    assert!(matches!(err(unknown), Error::Unsupported(_)));

    // The union made by the extra itself: each branch with its value,
    // so that they agree by construction. Three branches nest.
    let ranked = SCORE
        .union_all([
            (Query::<Book>::new().limit(1), func::int(3)),
            (Query::<Book>::new().limit(2), func::int(2)),
            (Query::<Book>::new().limit(3), func::int(1)),
        ])
        .order_by([score().desc()]);
    insta::assert_snapshot!("union_by_extra", sql(ranked));
}

#[test]
fn count_of_a_grouped_query_counts_its_groups() {
    let q = Query::<Review>::new()
        .filter(review().col::<i64>("rating").ge(1))
        .group_by(review().col::<i64>("book_id"))
        .having(func::count().ge(2))
        .select((review().col::<i64>("book_id"), func::count()))
        .order_by([func::count().desc()])
        .limit(10);
    insta::assert_snapshot!(q.count().to_sql().unwrap().to_string());
}

#[test]
fn group_by_and_having() {
    // Reviews per book and status, for the groups with several reviews.
    let q = Query::<Review>::new()
        .filter(review().col::<i64>("rating").ge(1))
        .group_by((
            review().col::<i64>("book_id"),
            review().col::<String>("status"),
        ))
        .having(func::count().ge(2))
        .select((
            review().col::<i64>("book_id"),
            review().col::<String>("status"),
            func::count().as_("n"),
            func::avg(review().col::<i64>("rating")).as_("average"),
            func::sum(review().col::<i64>("rating")).as_("total"),
            func::std_dev(review().col::<i64>("rating")).as_("spread"),
        ))
        .order_by([func::avg(review().col::<i64>("rating")).desc()]);
    insta::assert_snapshot!(sql(q));
}

#[test]
fn latest_related_row() {
    // A column of the book's latest review (Django: `Subquery(…[:1])`), as a
    // selected value, in a filter and to order by.
    let latest = || {
        Query::<Review>::new()
            .filter(
                review()
                    .col::<i64>("book_id")
                    .eq(book().col::<i64>("id").outer()),
            )
            .order_by([review().col::<i64>("id").desc()])
            .limit(1)
            .scalar(review().col::<i64>("rating").expr())
    };
    let q = Query::<Book>::new()
        .filter(latest().ge(4) | latest().is_null())
        .select((book().col::<i64>("id"), latest().as_("latest_rating")))
        .order_by([latest().desc()]);
    insta::assert_snapshot!(sql(q));
}

#[test]
fn count_after_a_foreign_key_and_its_limits() {
    // The books of the book's author: the foreign key is joined outside.
    let q = Query::<Book>::new().select(
        book()
            .hop(&BOOK_AUTHOR)
            .hop(&AUTHOR_BOOKS)
            .count()
            .as_("siblings"),
    );
    insta::assert_snapshot!(sql(q));
    // Nothing can follow the relation that is counted.
    let beyond = author().hop(&AUTHOR_BOOKS).hop(&BOOK_TAGS).count();
    assert!(
        Query::<Author>::new()
            .select(beyond.as_("n"))
            .to_sql()
            .is_err()
    );
    // Counting from another model's row.
    let foreign = author().hop(&AUTHOR_BOOKS).count();
    assert!(
        Query::<Book>::new()
            .select(foreign.as_("n"))
            .to_sql()
            .is_err()
    );
}

/// A window function: its partition and order written in its `OVER`; an
/// aggregate's cast around its window.
#[test]
fn window_functions() {
    use zeste_query::func::{self, Window};
    let by_author = Window::new()
        .partition_by(book().col::<i64>("author_id"))
        .order_by([book().col::<String>("title").asc()]);
    let q = Query::<Book>::new().select((
        func::row_number().over(&by_author),
        func::lag(book().col::<String>("title"), 1).over(&by_author),
        func::sum(book().col::<i64>("id")).over(&Window::new()),
    ));
    insta::assert_snapshot!(sql(q));
}
