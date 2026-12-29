//! Writes: updates, inserts, deletes (a filter through a relation asked by
//! the keys), and `FOR UPDATE`.

use super::*;

#[test]
fn for_update_locks_the_base_table() {
    let q = Query::<Book>::new()
        .filter(book().hop(&BOOK_EDITOR).col::<String>("name").eq("Hetzel"))
        .for_update();
    insta::assert_snapshot!(sql(q));
}

/// What a locked row does to the read: skipped, an error at once; a
/// lock that keeps out writers only.
#[test]
fn a_lock_skips_or_fails_on_a_row_held() {
    let q = || Query::<Book>::new().filter(book().col::<i64>("id").gt(1));
    let ends = |q: Query<Book>| {
        sql(q)
            .lines()
            .filter(|l| l.starts_with("FOR"))
            .collect::<Vec<_>>()
            .join("")
    };
    assert_eq!(ends(q().skip_locked()), r#"FOR UPDATE OF "t0" SKIP LOCKED"#);
    assert_eq!(
        ends(q().for_update().nowait()),
        r#"FOR UPDATE OF "t0" NOWAIT"#
    );
    assert_eq!(ends(q().for_share()), r#"FOR SHARE OF "t0""#);
    assert_eq!(
        ends(q().for_share().skip_locked()),
        r#"FOR SHARE OF "t0" SKIP LOCKED"#
    );
}

/// One row per key: ordered by the keys when the query is not; an order
/// that does not start with them refused in zeste's words.
#[test]
fn distinct_on_its_keys() {
    let author = || book().col::<i64>("author_id");
    let q = Query::<Book>::new()
        .distinct_on(author())
        .order_by([author().asc(), book().col::<String>("title").desc()]);
    insta::assert_snapshot!(sql(q));
    let unordered = sql(Query::<Book>::new().distinct_on(author()));
    assert!(
        unordered.contains(r#"SELECT DISTINCT ON ("t0"."author_id") "t0"."id""#),
        "{unordered}"
    );
    assert!(
        unordered.contains(r#"ORDER BY "t0"."author_id""#),
        "{unordered}"
    );
    let wrong = Query::<Book>::new()
        .distinct_on(author())
        .order_by([book().col::<String>("title").asc(), author().asc()]);
    assert!(
        err(wrong)
            .to_string()
            .contains("the order starts with the same key(s)")
    );
}

#[test]
fn update_sets_own_columns() {
    let u = zeste_query::Update::<Book>::new()
        .set(book().col::<String>("title"), "Sans titre")
        .set(
            book().col::<i64>("editor_id"),
            book().col::<i64>("author_id"),
        )
        .filter(book().col::<i64>("id").in_([1, 2]))
        .filter(
            book()
                .hop(&BOOK_REVIEWS)
                .any(review().col::<i64>("rating").lt(2)),
        );
    insta::assert_snapshot!(u.to_sql().unwrap().to_string());
}

#[test]
fn update_refuses_what_it_cannot_do_safely() {
    use zeste_query::Update;
    let title = || book().col::<String>("title");
    // No filter, no assignment.
    assert!(Update::<Book>::new().set(title(), "x").to_sql().is_err());
    assert!(
        Update::<Book>::new()
            .filter(Cond::Const(true))
            .to_sql()
            .is_err()
    );
    // A column of another table.
    let foreign = book().hop(&BOOK_AUTHOR).col::<String>("name");
    let e = Update::<Book>::new()
        .set(foreign, "x")
        .filter(Cond::Const(true))
        .to_sql()
        .unwrap_err();
    assert!(e.to_string().contains("own columns"), "{e}");
}

/// An `UPDATE` has no join clause here: a filter that follows a relation
/// is asked by the rows' keys, in a sub-query that joins.
#[test]
fn update_filtered_through_a_relation_goes_by_the_keys() {
    use zeste_query::Update;
    let u = Update::<Book>::new()
        .set(book().col::<String>("title"), "x")
        .filter(book().col::<i64>("id").gt(10))
        .filter(book().hop(&BOOK_AUTHOR).col::<String>("name").eq("Hugo"));
    insta::assert_snapshot!(u.to_sql().unwrap().to_string());
}

#[test]
fn insert_returns_the_stored_row() {
    use zeste_query::Insert;
    let i = Insert::<Book>::new()
        .value(book().col::<String>("title"), "Notre-Dame")
        .value(book().col::<i64>("author_id"), 3)
        .value(book().col::<i64>("editor_id"), None::<i64>);
    insta::assert_snapshot!(i.to_sql().unwrap().to_string());
    // Nothing given: every column takes its default.
    let sql = Insert::<Book>::new().to_sql().unwrap();
    assert!(
        sql.text
            .starts_with("INSERT INTO \"book\" DEFAULT VALUES\nRETURNING")
    );
    // A column of another table, a value that is not a literal.
    let foreign = book().hop(&BOOK_AUTHOR).col::<String>("name");
    assert!(Insert::<Book>::new().value(foreign, "x").to_sql().is_err());
    let copied =
        Insert::<Book>::new().value(book().col::<i64>("id"), book().col::<i64>("author_id"));
    assert!(copied.to_sql().is_err());
}

#[test]
fn delete_needs_a_filter() {
    use zeste_query::Delete;
    let d = Delete::<Book>::new()
        .filter(book().col::<i64>("id").eq(4))
        .filter(!book().hop(&BOOK_REVIEWS).any(Cond::Const(true)));
    insta::assert_snapshot!(d.to_sql().unwrap().to_string());
    assert!(Delete::<Book>::new().to_sql().is_err());
}

/// As an update: a filter that follows a relation is asked by the keys.
#[test]
fn delete_filtered_through_a_relation_goes_by_the_keys() {
    use zeste_query::Delete;
    let d = Delete::<Book>::new().filter(book().hop(&BOOK_AUTHOR).col::<String>("name").eq("Hugo"));
    insta::assert_snapshot!(d.to_sql().unwrap().to_string());
}
