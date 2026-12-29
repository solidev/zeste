//! Ordering and search, checked on the SQL they produce (no database).

use zeste_api::{Match, OrderField, Ordering, QueryParams, SearchField, search};
use zeste_query::{Hop, HopKind, Model, Prefix, Query};

struct Book;
impl zeste_query::Unscoped for Book {}
impl Model for Book {
    const TABLE: &'static str = "book";
    const PK: &'static str = "id";
    const COLUMNS: &'static [&'static str] = &["id", "title", "isbn"];
}

static BOOK_REVIEWS: Hop = Hop {
    name: "reviews",
    from_col: "id",
    to_table: "review",
    to_col: "book_id",
    kind: HopKind::Reverse,
};

fn book() -> Prefix {
    Prefix::root::<Book>()
}

fn ordering() -> Ordering {
    Ordering {
        fields: vec![
            OrderField {
                name: "id",
                item: std::sync::Arc::new(|_| Some(book().col::<i64>("id").asc())),
                hidden: false,
            },
            OrderField {
                name: "title",
                item: std::sync::Arc::new(|_| Some(book().col::<String>("title").asc())),
                hidden: false,
            },
            // A name whose natural direction is descending.
            OrderField {
                name: "recent",
                item: std::sync::Arc::new(|_| Some(book().col::<i64>("id").desc())),
                hidden: false,
            },
        ],
        default: vec!["-title", "id"],
    }
}

/// A request with this query string; no connection is opened.
fn ordering_ctx(query: &str) -> zeste_api::Ctx {
    let db = zeste_db::Db::connect("postgres://nobody@127.0.0.1:1/none").expect("a pool");
    zeste_api::Ctx::new(db, None).with_params(&QueryParams::parse(query))
}

fn ordered(query: &str) -> String {
    let sql = Query::<Book>::new()
        .order_by(ordering().resolve(&ordering_ctx(query)))
        .to_sql()
        .unwrap();
    sql.text
        .lines()
        .find(|l| l.starts_with("ORDER BY"))
        .unwrap_or("")
        .to_owned()
}

#[test]
fn ordering_follows_the_request_then_the_default() {
    assert_eq!(ordered("ordering=title"), r#"ORDER BY "t0"."title""#);
    assert_eq!(
        ordered("ordering=-title,id"),
        r#"ORDER BY "t0"."title" DESC, "t0"."id""#
    );
    assert_eq!(ordered("ordering=%20id%20,"), r#"ORDER BY "t0"."id""#);
    // `-` flips the declared direction.
    assert_eq!(ordered("ordering=recent"), r#"ORDER BY "t0"."id" DESC"#);
    assert_eq!(ordered("ordering=-recent"), r#"ORDER BY "t0"."id""#);
    // Unknown names are dropped; the valid ones remain.
    assert_eq!(ordered("ordering=secret,title"), r#"ORDER BY "t0"."title""#);
    // Nothing valid: the default.
    let default = r#"ORDER BY "t0"."title" DESC, "t0"."id""#;
    assert_eq!(ordered(""), default);
    assert_eq!(ordered("ordering="), default);
    assert_eq!(ordered("ordering=secret,-password"), default);
}

fn search_fields() -> Vec<SearchField> {
    vec![
        SearchField {
            expr: std::sync::Arc::new(|| book().col::<String>("title").expr()),
            mode: Match::UnaccentContains,
            tree: None,
        },
        SearchField {
            expr: std::sync::Arc::new(|| book().col::<String>("isbn").expr()),
            mode: Match::StartsWith,
            tree: None,
        },
        SearchField {
            expr: std::sync::Arc::new(|| book().hop(&BOOK_REVIEWS).col::<String>("author").expr()),
            mode: Match::Exact,
            tree: None,
        },
    ]
}

fn searched(query: &str) -> Option<String> {
    let cond = search::condition(&search_fields(), &QueryParams::parse(query))?;
    Some(
        Query::<Book>::new()
            .filter(cond)
            .to_sql()
            .unwrap()
            .to_string(),
    )
}

#[test]
fn search_requires_every_term_in_some_field() {
    // Two terms: AND of (OR over the fields). The field behind a multi-valued
    // relation is searched through EXISTS, so no row is duplicated.
    insta::assert_snapshot!(searched("search=misérables,hugo").unwrap());
}

#[test]
fn search_escapes_like_wildcards() {
    insta::assert_snapshot!(searched("search=100%25_sûr").unwrap());
}

#[test]
fn no_term_no_condition() {
    assert_eq!(searched(""), None);
    assert_eq!(searched("search="), None);
    assert_eq!(searched("search=%20,%20"), None);
    assert!(search::condition(&[], &QueryParams::parse("search=x")).is_none());
}
