//! Operators and expressions: text, arrays, JSON, geography, arithmetic,
//! SQL templates, `IN ()`, a comparison with `None`.

use super::*;

#[test]
fn empty_in_matches_nothing() {
    let q = Query::<Book>::new().filter(book().col::<i64>("id").in_(Vec::<i64>::new()));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn text_and_array_operators() {
    let q = Query::<Book>::new()
        .filter(
            book()
                .col::<String>("title")
                .unaccent()
                .ilike(zeste_query::Typed::text("%misérables%").unaccent()),
        )
        .filter(
            book()
                .col::<Vec<String>>("genres")
                .contains(["roman", "classique"]),
        );
    insta::assert_snapshot!(sql(q));
}

#[test]
fn overlap_and_json_key_operators() {
    let q = Query::<Book>::new()
        .filter(
            book()
                .col::<Vec<String>>("genres")
                .overlaps(["roman", "conte"]),
        )
        .filter(book().col::<Vec<i32>>("seasons").contains([1, 2]))
        .filter(
            zeste_query::JsonRoot::new(book().col::<zeste_query::Json>("extra")).has_key("isbn"),
        )
        .filter(
            zeste_query::JsonRoot::new(book().col::<zeste_query::Json>("extra"))
                .has_any_key(["doi", "ark"]),
        );
    insta::assert_snapshot!(sql(q));
}

#[test]
fn distance_to_a_point() {
    struct Place;
    impl zeste_query::geo::Geographic for Place {}
    impl zeste_query::geo::GeoPoint for Place {}
    let position = || book().hop(&BOOK_EDITOR).col::<Place>("position");
    let q = Query::<Book>::new()
        .filter(position().within_meters(2.35, 48.85, 10_000.0))
        .order_by([position().distance_to(2.35, 48.85).asc()]);
    insta::assert_snapshot!(sql(q));
}

#[test]
fn a_column_read_through_sql() {
    struct Zone;
    impl zeste_query::Unscoped for Zone {}
    impl Model for Zone {
        const TABLE: &'static str = "zone";
        const PK: &'static str = "id";
        const COLUMNS: &'static [&'static str] = &["id", "geom"];
        const COLUMN_READS: &'static [(&'static str, &'static str)] =
            &[("geom", "ST_AsGeoJSON({})::jsonb")];
    }
    let geom = Prefix::root::<Zone>().col::<i64>("geom");
    // Read through the template; filtered on as stored.
    let q = Query::<Zone>::new().filter(geom.clone().is_not_null());
    insta::assert_snapshot!(sql(q.clone()));
    // The loaders' form reads it the same way.
    let keyed = q.keyed(Prefix::root::<Zone>().col::<i64>("id"));
    assert!(
        keyed
            .to_sql()
            .unwrap()
            .text
            .contains(r#"(ST_AsGeoJSON("t0"."geom")::jsonb) AS "geom""#)
    );
    // A cast, written as a template.
    let whole = geom.expr().wrap::<i64>("CAST(FLOOR({}) AS bigint)");
    let cast = Query::<Zone>::new()
        .select(whole.as_("n"))
        .to_sql()
        .unwrap();
    assert!(
        cast.text
            .contains(r#"CAST(FLOOR("t0"."geom") AS bigint) AS "n""#)
    );
}

/// Arithmetic: a column written from itself, computed by the database
/// (Django's `F("count") + 1`), and compared.
#[test]
fn arithmetic_on_numbers() {
    let id = || book().col::<i64>("id");
    let u = zeste_query::Update::<Book>::new()
        .set(
            book().col::<i64>("author_id"),
            book().col::<i64>("author_id") + 1,
        )
        .filter(id().eq(1));
    let text = u.to_sql().unwrap().to_string();
    assert!(
        text.contains(r#"SET "author_id" = ("#) && text.contains(" + $1)"),
        "{text}"
    );
    // Expressions combine, and compare like columns.
    let q = Query::<Book>::new().filter(((id() * 2) - id()).gt(10));
    let text = sql(q);
    assert!(
        text.contains(r#"(("t0"."id" * $1) - "t0"."id") > CAST($2 AS bigint)"#),
        "{text}"
    );
}

/// An array searched as text, and a shape's centroid as a point.
#[test]
fn array_as_text_and_centroid() {
    let keywords = book().col::<Vec<String>>("keywords");
    let q = Query::<Book>::new().filter(keywords.as_text().icontains("sea"));
    let text = sql(q);
    assert!(
        text.contains(r#"upper(CAST("t0"."keywords" AS text)) LIKE upper($1)"#),
        "{text}"
    );
}

#[test]
fn a_wrapped_template_is_one_term() {
    // An operator: in parentheses, so that `= $1` applies to it whole.
    let q = Query::<Book>::new().filter(
        book()
            .col::<String>("title")
            .expr()
            .wrap::<bool>("{} ~ '^N'")
            .eq(true),
    );
    assert!(sql(q).contains(r#"("t0"."title" ~ '^N') = $1"#));
    // A call, or a cast: one term already.
    let q = Query::<Book>::new().filter(
        book()
            .col::<String>("title")
            .expr()
            .wrap::<String>("lower({})")
            .eq("x"),
    );
    assert!(sql(q).contains(r#"lower("t0"."title") = $1"#));
    let q = Query::<Book>::new().filter(
        book()
            .col::<String>("title")
            .expr()
            .wrap::<String>("CAST({} AS text)")
            .eq("x"),
    );
    assert!(sql(q).contains(r#"CAST("t0"."title" AS text) = $1"#));
    // Two calls side by side are not one.
    let q = Query::<Book>::new().filter(
        book()
            .col::<String>("title")
            .expr()
            .wrap::<String>("lower({}) || upper({})")
            .eq("x"),
    );
    assert!(sql(q).contains(r#"(lower("t0"."title") || upper("t0"."title")) = $1"#));
}

#[test]
fn a_comparison_with_none_is_a_null_test() {
    let editor = || book().col::<i64>("editor_id");
    // `eq(None)`, `ne(None)`: as `filter(x=None)`, `exclude(x=None)`.
    let q = Query::<Book>::new().filter(editor().eq(None::<i64>));
    assert!(sql(q).contains(r#""t0"."editor_id" IS NULL"#));
    let q = Query::<Book>::new().filter(editor().ne(None::<i64>));
    assert!(sql(q).contains(r#""t0"."editor_id" IS NOT NULL"#));
    // A variable that is None, the same.
    let sent: Option<i64> = None;
    let q = Query::<Book>::new().filter(editor().eq(sent));
    assert!(sql(q).contains("IS NULL"));
    let q = Query::<Book>::new().filter(editor().eq(Some(3)));
    assert!(sql(q).contains(r#""t0"."editor_id" = CAST($1 AS bigint)"#));
    // Through a nullable key: a LEFT JOIN, as `is_null()` makes.
    let q = Query::<Book>::new().filter(
        book()
            .hop(&BOOK_EDITOR)
            .col::<i64>("country_id")
            .eq(None::<i64>),
    );
    let text = sql(q);
    assert!(
        text.contains("LEFT JOIN") && text.contains("IS NULL"),
        "{text}"
    );
    // Another comparison to None is never true: refused.
    let q = Query::<Book>::new().filter(editor().lt(None::<i64>));
    assert!(q.to_sql().unwrap_err().to_string().contains("never true"));
}
