//! A resource's list: its parameters (the pagination of its mode, its
//! ordering, its search, the field selection, its filters, its typed
//! parameters) and its answer, a page whose schema is a component of its
//! own (`Page_of_StationOut`, `CursorNav_page_of_JourneyOut`), or, without
//! pagination, an array of its outputs.

use serde_json::{Value, json};

use super::{Document, ResourceDoc, answer, explain, responses};
use crate::openapi::Parameter;
use crate::openapi::refusals::refusals;
use crate::pagination::{Count, NavSchema, Pagination};

impl Document {
    /// The list, `None` when the resource does not answer it or nobody
    /// may call it.
    pub(super) fn list(&mut self, doc: &ResourceDoc) -> Option<Value> {
        let mut list = doc.operation("list", format!("List {}", doc.title))?;
        let parameters = doc.list_parameters();
        doc.with(&mut list, parameters.iter().map(Parameter::json).collect());
        let (answered, explained) = self.list_answer(doc);
        // A 404: a `format` the application does not have.
        responses(
            &mut list,
            answered,
            refusals(&mut self.components, &["400", "401", "403", "404"]),
        );
        explain(&mut list, &explained);
        self.exported(&mut list, &doc.resource.exports);
        Some(list)
    }

    /// The list's 200 and its explanation: a page, or, without
    /// pagination, an array of every row, `max_rows` at most.
    fn list_answer(&mut self, doc: &ResourceDoc) -> ((String, Value), String) {
        let resource = doc.resource;
        if resource.pagination == Pagination::None {
            let rows = json!({ "type": "array", "items": resource.out });
            let explained = format!(
                "Every one of the {}, filtered, searched and ordered by the parameters: \
                 {} at most, more is a 400 (filter the list).",
                doc.title, resource.most_rows
            );
            return (answer("200", "Every row.", rows), explained);
        }
        let page = self.page(doc);
        let explained = format!(
            "A page of the {}, filtered, searched and ordered by the parameters.",
            doc.title
        );
        (answer("200", "A page.", page), explained)
    }

    /// The schema of a page of the list, a component per output and mode
    /// (`Page_of_StationOut`), its `nav` one too.
    fn page(&mut self, doc: &ResourceDoc) -> Value {
        let resource = doc.resource;
        let nav_schema = NavSchema::new(resource.pagination, resource.count);
        let nav = nav_schema.component(&mut self.components);
        // A component per output: `Page_of_StationOut`.
        let out = &resource.out;
        let of = out
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|r| r.rsplit('/').next())
            .map_or_else(|| resource.path.to_string(), str::to_owned);
        // `Page_of_StationOut`, `CursorNav_page_of_JourneyOut`: an
        // output may be listed in two modes.
        let page_name = match nav_schema.name().as_str() {
            "Nav" => format!("Page_of_{of}"),
            nav => format!("{nav}_page_of_{of}"),
        };
        self.components.named(&page_name, |_| {
            json!({
                "type": "object",
                "description": "A page of a list.",
                "properties": {
                    "parameters": crate::pagination::parameters_schema(),
                    "nav": nav,
                    "results": { "type": "array", "items": out },
                },
                "required": ["parameters", "nav", "results"],
            })
        })
    }
}

impl ResourceDoc<'_> {
    /// The list's parameters, in their order: the pagination, the
    /// ordering, the search, the field selection, the filters, the typed
    /// parameters.
    fn list_parameters(&self) -> Vec<Parameter> {
        let resource = self.resource;
        let mut parameters = self.pagination_parameters();
        if !resource.ordering.is_empty() {
            parameters.push(
                Parameter::new("ordering", json!({ "type": "string" })).described(&format!(
                    "Comma-separated, `-` for descending. One of: {}. Default: {}.",
                    resource.ordering.join(", "),
                    resource.default_ordering.join(", ")
                )),
            );
        }
        if resource.searchable {
            parameters.push(
                Parameter::new("search", json!({ "type": "string" }))
                    .described("Every word must be found."),
            );
        }
        parameters.extend(self.fields.iter().cloned());
        parameters.extend(resource.filters.iter().cloned());
        parameters.extend(resource.parameters.describe("list"));
        parameters
    }

    /// The parameters of the resource's pagination: a page and its size,
    /// a limit and an offset, or a cursor and a size.
    fn pagination_parameters(&self) -> Vec<Parameter> {
        let resource = self.resource;
        let size = Parameter::new(
            "page_size",
            json!({ "type": "integer", "default": resource.page.0, "maximum": resource.page.1 }),
        )
        .described(&format!(
            "How many objects a page holds: {} by default, {} at most.",
            resource.page.0, resource.page.1
        ));
        match resource.pagination {
            Pagination::Pages => vec![
                Parameter::new("page", json!({ "type": "string" })).described(
                    match resource.count {
                        Count::None => "The page number, from 1.",
                        _ => "The page number, from 1, or `last`.",
                    },
                ),
                size,
            ],
            Pagination::LimitOffset => vec![
                Parameter::new(
                    "limit",
                    json!({ "type": "integer", "minimum": 1, "default": resource.page.0, "maximum": resource.page.1 }),
                )
                .described(&format!(
                    "How many objects a page holds: {} by default, {} at most.",
                    resource.page.0, resource.page.1
                )),
                Parameter::new("offset", json!({ "type": "integer", "minimum": 0, "default": 0 }))
                    .described("How many objects to skip before the page."),
            ],
            Pagination::None => Vec::new(),
            Pagination::Cursor => vec![
                Parameter::new("cursor", json!({ "type": "string" })).described(
                    "Where the page starts: a page's `next` or `prev`, as it was given. \
                     Without it, the first page. A cursor holds its ordering: another \
                     `ordering` with it is refused.",
                ),
                size,
            ],
        }
    }
}
