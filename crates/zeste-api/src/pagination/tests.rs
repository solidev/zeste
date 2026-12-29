use crate::params::QueryParams;

use super::check::sql_type_held;
use super::config::offset_for;
use super::*;

fn nav(query: &str, count: u64) -> PageNav {
    let params = QueryParams::parse(query);
    let size = PageConfig {
        size: 10,
        max_size: 50,
        ..PageConfig::DEFAULT
    }
    .size_for(&params);
    PageNav::resolve(&params, size, count)
}

#[test]
fn page_size() {
    let size = |q: &str| nav(q, 0).size;
    assert_eq!(size(""), 10);
    assert_eq!(size("page_size=25"), 25);
    assert_eq!(size("page_size=5000"), 50, "capped at the maximum");
    assert_eq!(size("page_size=0"), 10);
    assert_eq!(size("page_size=-3"), 10);
    assert_eq!(size("page_size=abc"), 10);
}

#[test]
fn limit() {
    let config = PageConfig {
        size: 10,
        max_size: 50,
        ..PageConfig::DEFAULT
    };
    let limit = |q: &str| config.limit_for(&QueryParams::parse(q));
    assert_eq!(limit("").unwrap(), 10);
    assert_eq!(limit("limit=25").unwrap(), 25);
    assert_eq!(limit("limit=500").unwrap(), 50, "capped at the maximum");
    for wrong in ["limit=0", "limit=-1", "limit=abc"] {
        assert!(limit(wrong).is_err(), "{wrong}");
    }
    assert_eq!(offset_for(&QueryParams::parse("offset=30")).unwrap(), 30);
    assert!(offset_for(&QueryParams::parse("offset=-30")).is_err());
}

#[test]
fn navigation() {
    let first = nav("", 25);
    assert_eq!(
        (first.page, first.pages, first.count),
        (1, Some(3), Some(25))
    );
    assert_eq!((first.prev, first.next, first.offset()), (None, Some(2), 0));

    let middle = nav("page=2", 25);
    assert_eq!(
        (middle.prev, middle.next, middle.offset()),
        (Some(1), Some(3), 10)
    );

    let last = nav("page=last", 25);
    assert_eq!(
        (last.page, last.prev, last.next, last.offset()),
        (3, Some(2), None, 20)
    );

    assert_eq!(nav("page=3", 30).next, None, "an exactly full last page");
}

#[test]
fn a_page_that_does_not_exist_falls_back_to_the_first() {
    for query in ["page=4", "page=0", "page=-1", "page=abc", "page="] {
        assert_eq!(nav(query, 25).page, 1, "?{query}");
    }
}

#[test]
fn an_empty_result_set_has_one_empty_page() {
    let empty = nav("page=2", 0);
    assert_eq!(
        (empty.page, empty.pages, empty.count),
        (1, Some(1), Some(0))
    );
    assert_eq!((empty.prev, empty.next), (None, None));
}

#[test]
fn response_format() {
    let page = Page::new(Nav::Pages(nav("page=2&page_size=2", 5)), vec!["c", "d"]);
    assert_eq!(
        serde_json::to_value(&page).unwrap(),
        serde_json::json!({
            "parameters": { "page": "page", "pagesize": "page_size" },
            "nav": { "size": 2, "page": 2, "next": 3, "prev": 1, "count": 5, "pages": 3 },
            "results": ["c", "d"],
        })
    );
    let offset = Page::new(
        Nav::Offset(OffsetNav {
            limit: 2,
            offset: 2,
            next: Some(4),
            prev: Some(0),
            count: Some(5),
            estimate: true,
        }),
        vec!["c", "d"],
    );
    assert_eq!(
        serde_json::to_value(&offset).unwrap(),
        serde_json::json!({
            "parameters": { "limit": "limit", "offset": "offset" },
            "nav": { "limit": 2, "offset": 2, "next": 4, "prev": 0, "count": 5, "estimate": true },
            "results": ["c", "d"],
        })
    );
    let cursor = Page::new(
        Nav::Cursor(CursorNav {
            size: 2,
            next: Some("abc".to_owned()),
            prev: None,
        }),
        vec!["a"],
    );
    assert_eq!(
        serde_json::to_value(&cursor).unwrap(),
        serde_json::json!({
            "parameters": { "cursor": "cursor", "pagesize": "page_size" },
            "nav": { "size": 2, "next": "abc", "prev": null },
            "results": ["a"],
        })
    );
}

#[test]
fn the_sql_types_a_cursor_holds() {
    for held in [
        "bigint",
        "character varying(20)",
        "numeric(14,3)",
        "timestamp with time zone",
        "uuid",
        "mood",
        "time without time zone",
        "interval",
    ] {
        assert!(sql_type_held(held), "{held}");
    }
    for not in [
        "text[]",
        "jsonb",
        "geography(Point,4326)",
        "vector(3)",
        "bytea",
        "time with time zone",
    ] {
        assert!(!sql_type_held(not), "{not}");
    }
}
