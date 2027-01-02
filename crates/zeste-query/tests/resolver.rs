//! Resolver mechanics, on a small model graph written by hand with the raw
//! API (`Prefix`, `Hop`): what the derives will emit.
//!
//! Book ─author (non-null FK)→ Author ─country (nullable FK)→ Country
//! Book ─editor (nullable FK)→ Author
//! Book ←reviews (reverse)─ Review
//! Book ─tags (m2m)→ Tag
//! Author ←books (reverse)─ Book
//! Category ─parent (nullable FK)→ Category
//!
//! The models, the helpers and the base cases are here; in `resolver/`:
//! joins, multi-valued relations (`EXISTS`), paths of a query around, refusals, writes, aggregates,
//! expressions.

use zeste_query::{Cond, Cte, Error, Extra, Hop, HopKind, Model, Prefix, Query, Related, func};

struct Book;
struct Author;
struct Review;
struct Tag;
struct Category;

impl zeste_query::Unscoped for Book {}
impl Model for Book {
    const TABLE: &'static str = "book";
    const PK: &'static str = "id";
    const COLUMNS: &'static [&'static str] = &["id", "title", "author_id", "editor_id"];
}
impl zeste_query::Unscoped for Author {}
impl Model for Author {
    const TABLE: &'static str = "author";
    const PK: &'static str = "id";
    const COLUMNS: &'static [&'static str] = &["id", "name", "country_id"];
}
impl zeste_query::Unscoped for Review {}
impl Model for Review {
    const TABLE: &'static str = "review";
    const PK: &'static str = "id";
    const COLUMNS: &'static [&'static str] = &["id", "book_id", "rating", "status"];
}
impl zeste_query::Unscoped for Tag {}
impl Model for Tag {
    const TABLE: &'static str = "tag";
    const PK: &'static str = "id";
    const COLUMNS: &'static [&'static str] = &["id", "name"];
}
impl zeste_query::Unscoped for Category {}
impl Model for Category {
    const TABLE: &'static str = "category";
    const PK: &'static str = "id";
    const COLUMNS: &'static [&'static str] = &["id", "name", "parent_id"];
}

const fn fk(name: &'static str, from: &'static str, to: &'static str, nullable: bool) -> Hop {
    Hop {
        name,
        from_col: from,
        to_table: to,
        to_col: "id",
        kind: HopKind::Fk { nullable },
    }
}

static BOOK_AUTHOR: Hop = fk("author", "author_id", "author", false);
static BOOK_EDITOR: Hop = fk("editor", "editor_id", "author", true);
static AUTHOR_COUNTRY: Hop = fk("country", "country_id", "country", true);
static REVIEW_BOOK: Hop = fk("book", "book_id", "book", false);
static BOOK_REVIEWS: Hop = Hop {
    name: "reviews",
    from_col: "id",
    to_table: "review",
    to_col: "book_id",
    kind: HopKind::Reverse,
};
static AUTHOR_BOOKS: Hop = Hop {
    name: "books",
    from_col: "id",
    to_table: "book",
    to_col: "author_id",
    kind: HopKind::Reverse,
};
static BOOK_TAGS: Hop = Hop {
    name: "tags",
    from_col: "id",
    to_table: "tag",
    to_col: "id",
    kind: HopKind::M2m {
        through: "book_tags",
        through_from: "book_id",
        through_to: "tag_id",
    },
};

fn book() -> Prefix {
    Prefix::root::<Book>()
}
fn author() -> Prefix {
    Prefix::root::<Author>()
}
fn review() -> Prefix {
    Prefix::root::<Review>()
}
fn tag() -> Prefix {
    Prefix::root::<Tag>()
}

fn sql<M: Model, Out>(q: Query<M, Out>) -> String {
    q.to_sql().expect("the query must render").to_string()
}

fn err<M: Model, Out>(q: Query<M, Out>) -> Error {
    q.to_sql().expect_err("the query must be rejected")
}

#[test]
fn base_columns_filter_order_page() {
    let q = Query::<Book>::new()
        .filter(book().col::<String>("title").like("Les %") & book().col::<i64>("id").gt(10))
        .order_by([
            book().col::<String>("title").desc(),
            book().col::<i64>("id").asc(),
        ])
        .limit(20)
        .offset(40);
    insta::assert_snapshot!(sql(q));
}

#[test]
fn recursive_cte_descendants() {
    let cat = Prefix::root::<Category>();
    let tree = Cte::recursive(
        "cat_tree",
        &["id"],
        Query::<Category>::new()
            .filter(cat.col::<i64>("id").eq(5))
            .select(cat.col::<i64>("id")),
        |t| {
            Query::<Category>::new()
                .join_cte(t, cat.col::<i64>("parent_id").eq(t.col::<i64>("id")))
                .select(cat.col::<i64>("id"))
        },
    );
    let q = Query::<Category>::new()
        .with(&tree)
        .filter(cat.col::<i64>("id").in_sub(tree.select("id")));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn count_drops_order_and_page() {
    let q = Query::<Book>::new()
        .filter(book().hop(&BOOK_EDITOR).col::<String>("name").eq("Hetzel"))
        .order_by([book().col::<i64>("id").desc()])
        .limit(10);
    insta::assert_snapshot!(q.count().to_sql().unwrap().to_string());
}

#[test]
fn keyed_select_through_m2m() {
    // The batch loader shape: tags of books 1 and 2, key = book.
    let (q, key) = Query::<Tag>::new().through::<i64>(&BOOK_TAGS).unwrap();
    let select = q.filter(key.clone().in_([1, 2])).keyed(key);
    insta::assert_snapshot!(select.to_sql().unwrap().to_string());
}

#[path = "resolver/joins.rs"]
mod joins;

#[path = "resolver/exists.rs"]
mod exists;

#[path = "resolver/refused.rs"]
mod refused;

#[path = "resolver/writes.rs"]
mod writes;

#[path = "resolver/aggregates.rs"]
mod aggregates;

#[path = "resolver/expressions.rs"]
mod expressions;

#[path = "resolver/around.rs"]
mod around;
