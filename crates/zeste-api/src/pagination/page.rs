//! [`Page`]: a page in zeste's envelope, `{parameters, nav, results}`, and
//! its JSON schema; [`NavSchema`]: the `nav` of each mode and count as the
//! OpenAPI document names it (`Nav`, `OffsetNavEstimated`, `CursorNav`…),
//! each a component of its own.

use serde::Serialize;
use serde_json::json;

use super::{Count, Nav, Pagination, Parameters};

/// A page of results.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page<T> {
    /// The names of the parameters the pagination read.
    pub parameters: Parameters,
    /// Where the page sits.
    pub nav: Nav,
    /// The page's objects.
    pub results: Vec<T>,
}

impl<T> Page<T> {
    /// A page of these rows, in the nav's mode.
    pub fn new(nav: Nav, results: Vec<T>) -> Self {
        let pagination = match nav {
            Nav::Pages(_) => Pagination::Pages,
            Nav::Offset(_) => Pagination::LimitOffset,
            Nav::Cursor(_) => Pagination::Cursor,
        };
        Page {
            parameters: Parameters::of(pagination),
            nav,
            results,
        }
    }

    /// The same page, each row made another (a model into its output).
    pub fn map<U>(self, f: impl FnMut(T) -> U) -> Page<U> {
        Page {
            parameters: self.parameters,
            nav: self.nav,
            results: self.results.into_iter().map(f).collect(),
        }
    }
}

impl<T: crate::openapi::JsonSchema> crate::openapi::JsonSchema for Page<T> {
    fn schema(components: &mut crate::openapi::Components) -> serde_json::Value {
        let items = T::schema(components);
        let navs: Vec<serde_json::Value> = NavSchema::ALL
            .iter()
            .map(|nav| nav.component(components))
            .collect();
        json!({
            "type": "object",
            "description": "A page of a list, in the mode the application or the view says.",
            "properties": {
                "parameters": parameters_schema(),
                "nav": { "anyOf": navs },
                "results": { "type": "array", "items": items },
            },
            "required": ["parameters", "nav", "results"],
        })
    }

    fn schema_name() -> String {
        format!("AnyNav_page_of_{}", T::schema_name())
    }
}

/// The schema of a page's `parameters`.
pub(crate) fn parameters_schema() -> serde_json::Value {
    json!({
        "type": "object",
        "description": "The names of the query parameters the pagination reads.",
        "additionalProperties": { "type": "string" },
    })
}

/// The `nav` of each mode and count, as the OpenAPI document names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NavSchema {
    pub pagination: Pagination,
    pub count: Count,
}

impl NavSchema {
    const ALL: [NavSchema; 7] = [
        NavSchema::new(Pagination::Pages, Count::Exact),
        NavSchema::new(Pagination::Pages, Count::Estimate),
        NavSchema::new(Pagination::Pages, Count::None),
        NavSchema::new(Pagination::LimitOffset, Count::Exact),
        NavSchema::new(Pagination::LimitOffset, Count::Estimate),
        NavSchema::new(Pagination::LimitOffset, Count::None),
        NavSchema::new(Pagination::Cursor, Count::None),
    ];

    pub(crate) const fn new(pagination: Pagination, count: Count) -> NavSchema {
        // A cursor never counts: one schema. A page asked by hand of a
        // list without pagination is one of pages.
        let (pagination, count) = match pagination {
            Pagination::Cursor => (pagination, Count::None),
            Pagination::None => (Pagination::Pages, count),
            _ => (pagination, count),
        };
        NavSchema { pagination, count }
    }

    /// `Nav`, `NavEstimated`, `NavUncounted`, `OffsetNav…`, `CursorNav`.
    pub(crate) fn name(self) -> String {
        let mode = match self.pagination {
            Pagination::Pages | Pagination::None => "",
            Pagination::LimitOffset => "Offset",
            Pagination::Cursor => return "CursorNav".to_owned(),
        };
        let count = match self.count {
            Count::Exact => "",
            Count::Estimate => "Estimated",
            Count::None => "Uncounted",
        };
        format!("{mode}Nav{count}")
    }

    /// Its component, declared once: a `$ref` to it.
    pub(crate) fn component(
        self,
        components: &mut crate::openapi::Components,
    ) -> serde_json::Value {
        components.named(&self.name(), |_| self.schema())
    }

    fn schema(self) -> serde_json::Value {
        let count = match self.count {
            Count::Exact => {
                json!({ "type": "integer", "description": "How many objects in all the pages." })
            }
            Count::Estimate => json!({
                "type": "integer",
                "description": "How many objects in all the pages, as PostgreSQL estimates it.",
            }),
            Count::None => json!({ "type": "null", "description": "Not counted." }),
        };
        let estimate = json!({
            "type": "boolean", "const": true,
            "description": "`count` is PostgreSQL's estimate, not a count.",
        });
        let (mut schema, mut required) = match self.pagination {
            Pagination::Pages | Pagination::None => {
                let pages = match self.count {
                    Count::None => json!({ "type": "null", "description": "Not counted." }),
                    _ => json!({ "type": "integer", "description": "How many pages." }),
                };
                (
                    json!({
                        "type": "object",
                        "description": "Where the page is among the others.",
                        "properties": {
                            "size": { "type": "integer", "description": "How many objects a page holds." },
                            "page": { "type": "integer", "description": "This page's number, from 1." },
                            "next": { "type": ["integer", "null"], "description": "The next page's number; null on the last." },
                            "prev": { "type": ["integer", "null"], "description": "The previous page's number; null on the first." },
                            "count": count,
                            "pages": pages,
                        },
                    }),
                    vec!["size", "page", "next", "prev", "count", "pages"],
                )
            }
            Pagination::LimitOffset => (
                json!({
                    "type": "object",
                    "description": "Where the page is among the rows: offsets.",
                    "properties": {
                        "limit": { "type": "integer", "description": "How many objects a page holds." },
                        "offset": { "type": "integer", "description": "How many objects come before this page." },
                        "next": { "type": ["integer", "null"], "description": "The next page's offset; null on the last." },
                        "prev": { "type": ["integer", "null"], "description": "The previous page's offset; null on the first." },
                        "count": count,
                    },
                }),
                vec!["limit", "offset", "next", "prev", "count"],
            ),
            Pagination::Cursor => (
                json!({
                    "type": "object",
                    "description": "The cursors of the pages beside this one: no count, no page number.",
                    "properties": {
                        "size": { "type": "integer", "description": "How many objects a page holds." },
                        "next": { "type": ["string", "null"], "description": "The next page's `cursor`; null on the last." },
                        "prev": { "type": ["string", "null"], "description": "The previous page's `cursor`; null on the first." },
                    },
                }),
                vec!["size", "next", "prev"],
            ),
        };
        if self.count == Count::Estimate {
            schema["properties"]["estimate"] = estimate;
            required.push("estimate");
        }
        schema["required"] = json!(required);
        schema
    }
}
