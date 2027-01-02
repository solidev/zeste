//! A resource's routes in the document: what [`Writes`] says of itself
//! gathered into a [`Described`] (its schemas named in the components),
//! then written by [`Document::add`](super::Document) (`operations.rs`).
//! A nested form ([`Document::nested`]) is the same resource under its
//! parents' path, its creation's body without the parent's key.

#[cfg(feature = "nested-routes")]
use serde_json::{Value, json};

use super::{Described, DescribedAction, Document};
use crate::input::Input;
use crate::openapi::text::one_of;
use crate::openapi::{short_name, title_or};
use crate::resource::{FilterSet, Method, Serializer, Writes};

impl Document {
    /// Adds the routes of a resource: the ones its adapters serve.
    ///
    /// This only gathers what the resource says of itself; the document is
    /// written by a function that knows no resource, compiled once.
    pub fn resource<R: Writes>(mut self) -> Document {
        let described = self.described::<R>();
        self.add(described);
        self.served.push(crate::openapi::Served {
            table: <R::Model as zeste_query::Model>::TABLE,
            path: self.slash.apply(&format!("/{}", R::PATH)),
            main: R::MAIN,
        });
        self.throttled_resource::<R>(R::PATH);
        self
    }

    /// Adds the routes of a nested form of a resource
    /// (`/trains/{train}/wagons`): its operations as the resource's, under
    /// its tag, their ids carrying the form's name, the parents' segments
    /// as path parameters; a creation's body need not send the parent's
    /// key.
    #[cfg(feature = "nested-routes")]
    pub fn nested<R: Writes>(mut self, nesting: &crate::nesting::Nesting<R>) -> Document {
        let mut described = self.described::<R>();
        described.url = nesting.path().to_owned();
        described.ids = format!("{}_{}", R::PATH, nesting.name);
        described.parents = nesting
            .parents
            .iter()
            .map(crate::nesting::Level::parameter)
            .collect();
        // The parent's key is the URL's: a body need not send it.
        if let Some((field, _)) = <R::In as crate::Input>::COLUMNS
            .iter()
            .find(|(_, column)| *column == nesting.column)
            && let Some(mut schema) = self.components.resolve(&described.body)
            && let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut)
            && required.iter().any(|name| name == field)
        {
            required.retain(|name| name != field);
            if let Some(property) = schema
                .get_mut("properties")
                .and_then(|properties| properties.get_mut(*field))
            {
                property["description"] = json!(format!(
                    "Taken from the URL ({}): what the body says of it is ignored.",
                    nesting.parents.last().map_or("", |level| level.segment)
                ));
            }
            let name = described
                .body
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|r| r.rsplit('/').next())
                .map_or_else(|| R::PATH.replace('/', "_"), str::to_owned);
            described.body = self
                .components
                .named(&format!("{name}_in_{}", nesting.name), |_| schema);
        }
        let ids = described.ids.clone();
        self.add(described);
        self.throttled_resource::<R>(&ids);
        self
    }

    /// What `R` says of itself, its schemas named in the document.
    fn described<R: Writes>(&mut self) -> Described {
        let ordering = R::ordering();
        let key = match (R::LOOKUP, <R::Model as zeste_query::Model>::PREFIX) {
            (Some(field), _) => serde_json::json!({
                "type": "string", "description": format!("The object's `{field}`.")
            }),
            (None, Some(prefix)) => crate::keys::schema(prefix),
            (None, None) => <zeste_query::KeyOf<R::Model> as zeste_query::Key>::schema(),
        };
        Described {
            table: <R::Model as zeste_query::Model>::TABLE,
            touches: R::TOUCHES,
            answers: crate::openapi::declared::schemas(&mut self.components, R::ANSWERS),
            path: R::PATH,
            url: R::PATH.to_owned(),
            ids: R::PATH.to_owned(),
            parents: Vec::new(),
            hidden: R::rules()
                .iter()
                .map(|rule| (rule.who, rule.actions, R::hidden_fields(rule.mode)))
                .collect(),
            title: title_or(R::TITLE, R::PATH),
            one: match R::ONE {
                "" => one_of(&short_name(std::any::type_name::<R::Model>())),
                one => one.to_owned(),
            },
            rules: R::rules()
                .iter()
                .map(|rule| (rule.who, rule.actions))
                .collect(),
            out: R::Out::schema(&mut self.components),
            body: R::In::schema(&mut self.components),
            form: {
                let body = R::In::schema(&mut self.components);
                crate::openapi::forms::input_form(&self.components, &body)
            },
            operations: R::OPERATIONS,
            page: (R::PAGE.size, R::PAGE.max_size),
            most_rows: R::PAGE.most_rows(self.paging),
            pagination: R::PAGE.pagination(self.paging),
            count: R::PAGE.counting(self.paging),
            ordering: ordering
                .fields
                .iter()
                .filter(|f| !f.hidden)
                .map(|f| f.name)
                .collect(),
            default_ordering: ordering.default,
            searchable: !R::search().is_empty(),
            filters: R::Filters::parameters(),
            parameters: {
                let mut set = crate::parameters::ParameterSet::default();
                R::parameters(&mut set);
                set
            },
            exports: R::exports().iter().map(|e| e.name).collect(),
            description: R::DESCRIPTION,
            aliases: R::Out::ALIASES,
            key,
            deletion: <R::Deletion as crate::resource::DeleteAnswer>::schema(&mut self.components),
            actions: R::actions()
                .iter()
                .map(|a| self.described_action(a))
                .collect(),
        }
    }

    /// What an action says of itself, its schemas named in the document.
    pub(super) fn described_action<H: crate::view::Host>(
        &mut self,
        a: &crate::Action<H>,
    ) -> DescribedAction {
        DescribedAction {
            touches: a.touches,
            name: a.name,
            detail: a.detail,
            method: a.method,
            path: a.path,
            parameters: (a.parameters)(),
            path_parameters: (a.path_parameters)(),
            description: a.description,
            body: a
                .body
                .map(|body| ((body.schema)(&mut self.components), body.required)),
            cached: a.cached && a.method == Method::Get,
            status: a.status,
            answer: (a.answer)(&mut self.components),
            uploads: a.transfer.uploads,
            limited: a.transfer.body_limit.is_some() || a.transfer.uploads.is_some(),
            answers: crate::openapi::declared::schemas(&mut self.components, a.answers),
        }
    }
}
