//! What `zeste check` says of the application as a whole, and what
//! [`Application::state`](super::Application::state) logs when it
//! starts: the settings, the resources' options, their pagination, the
//! search extensions, the plugins' and the throttle's problems, two
//! routes at one path, the nested forms, and the OpenAPI document.

use super::{Api, Application};
use crate::slash::TrailingSlash;

impl Application {
    /// zeste's own settings that cannot be read as they are set
    /// (`ZESTE_BODY_LIMIT=64M`): one message each. The commands refuse to
    /// run with one, as a plugin's `from_env()` refuses its own.
    pub fn setting_problems(&self) -> Vec<String> {
        let mut problems = zeste_db::settings::problems();
        problems.extend(crate::throttle::setting_problems());
        problems.extend(crate::Proxy::from_env().err());
        problems
    }

    /// The variables named `ZESTE_…` that are set and that neither zeste nor
    /// an installed plugin reads: a misspelt name, or the setting of a
    /// plugin the application does not have. Said when it starts.
    pub fn unread_settings(&self) -> Vec<String> {
        zeste_db::settings::unread(&self.plugins.variables)
    }

    /// The resources' `options(..)` that no installed plugin reads, or of
    /// another kind than the plugin's: what `check` reports.
    pub fn option_problems(&self) -> Vec<String> {
        use crate::plugin::OptionKind;
        use crate::resource::OptionValue;
        let declared = &self.plugins.options;
        let mut out = Vec::new();
        for resource in self.mounted().filter(|m| !m.nested) {
            for (name, value) in resource.served.options() {
                let path = resource.served.path();
                match declared.iter().find(|d| d.name == *name) {
                    None => {
                        let known: Vec<&str> = declared.iter().map(|d| d.name).collect();
                        out.push(format!(
                            "/{path}: the option `{name}` is read by no plugin of the application \
                             (known: {})",
                            match known.is_empty() {
                                true => "none".to_owned(),
                                false => known.join(", "),
                            }
                        ));
                    }
                    Some(decl) => {
                        let fits = matches!(
                            (decl.kind, value),
                            (OptionKind::Bool, OptionValue::Bool(_))
                                | (OptionKind::Int, OptionValue::Int(_))
                                | (OptionKind::Str, OptionValue::Str(_))
                        ) || matches!(
                            (decl.kind, value),
                            (OptionKind::OneOf(names), OptionValue::Str(given))
                                if names.contains(given)
                        );
                        if !fits {
                            out.push(format!(
                                "/{path}: the option `{name}` is {}, not {value:?} ({})",
                                match decl.kind {
                                    OptionKind::Bool => "a boolean".to_owned(),
                                    OptionKind::Int => "an integer".to_owned(),
                                    OptionKind::Str => "a string".to_owned(),
                                    OptionKind::OneOf(names) =>
                                        format!("one of: {}", names.join(", ")),
                                },
                                decl.about
                            ));
                        }
                    }
                }
            }
        }
        out
    }

    /// What `check` says of the resources' pagination: the problems (an
    /// ordering name a cursor cannot follow, which the derive did not
    /// see), then the warnings (a cursor whose default ordering no index
    /// of its model serves).
    pub fn pagination_problems(&self) -> (Vec<String>, Vec<String>) {
        let tables = self.tables();
        let (mut problems, mut warnings) = (Vec::new(), Vec::new());
        for resource in self.mounted().filter(|m| !m.nested) {
            let (p, w) = resource.served.pagination_problems(self.paging, &tables);
            problems.extend(p);
            warnings.extend(w);
        }
        (problems, warnings)
    }

    /// The lists that are not paginated (`pagination = none`, their own
    /// or the application's): each one's path, its model's table and the
    /// most rows it answers. `dbcheck` warns of a table larger than that.
    pub fn unpaged_lists(&self) -> Vec<(&'static str, &'static str, u64)> {
        self.mounted()
            .filter(|m| !m.nested)
            .filter_map(|m| {
                let served = &m.served;
                let max = served.max_rows(self.paging)?;
                Some((served.path(), served.table(), max))
            })
            .collect()
    }

    /// What the resources need of the database that no domain declares:
    /// a search with `unaccent` needs the extension, which a domain
    /// creates with `.extension("unaccent")`; zeste's feature `trigram`
    /// needs `pg_trgm`, `vector` pgvector's `vector`. What `check` reports.
    pub fn missing_extensions(&self) -> Vec<String> {
        let declared: Vec<&str> = self
            .domains
            .iter()
            .flat_map(|domain| domain.extensions.iter().map(String::as_str))
            .collect();
        let mut out = Vec::new();
        for resource in self.apis.iter().flat_map(Api::resources) {
            for extension in resource.served.extensions() {
                if !declared.contains(&extension) {
                    out.push(format!(
                        "/{}: its search needs the extension `{extension}`, which no domain \
                         declares: add `.extension(\"{extension}\")` to the domain of its models",
                        resource.served.path()
                    ));
                }
            }
        }
        if cfg!(feature = "trigram") && !declared.contains(&"pg_trgm") {
            out.push(
                "zeste's feature `trigram` uses the extension `pg_trgm`, which no domain \
                 declares: add `.extension(\"pg_trgm\")` to a domain"
                    .to_owned(),
            );
        }
        #[cfg(feature = "vector")]
        if self
            .plugins
            .services
            .get::<crate::resource::semantic::QueryEmbedder>()
            .is_none()
        {
            for resource in self.apis.iter().flat_map(Api::resources) {
                if resource
                    .served
                    .actions()
                    .iter()
                    .any(|a| a.name == "semantic")
                {
                    out.push(format!(
                        "/{}: `semantic` makes a searched text's vector, and the application has \
                         no embedder: add `.with(zeste::embed::Embeddings::from_env()?)` (zeste's \
                         feature `embed`)",
                        resource.served.path()
                    ));
                }
            }
        }
        if cfg!(feature = "vector") && !declared.contains(&"vector") {
            out.push(
                "zeste's feature `vector` uses pgvector's extension `vector`, which no domain \
                 declares: add `.extension(\"vector\")` to a domain"
                    .to_owned(),
            );
        }
        out
    }

    /// What `check` says of the throttling: the application's rates that
    /// do not read, a scope named once only, without a rate or with two,
    /// a rate no rule lets anyone (or anyone anonymous) reach.
    pub fn throttle_problems(&self) -> Vec<String> {
        crate::throttle::problems(self, &self.throttle)
    }

    /// What the plugins warn of ([`Setup::warnings`](crate::plugin::Setup::warnings)):
    /// what `check` says without refusing.
    pub fn plugin_warnings(&self) -> Vec<String> {
        self.plugins
            .warnings
            .iter()
            .flat_map(|check| check(self))
            .collect()
    }

    /// What `check` warns of in the OpenAPI document: a table several
    /// resources serve, none of them its `main`.
    pub fn document_warnings(&self) -> Vec<String> {
        self.documents().served_problems().1
    }

    /// What the plugins find wrong in the application as it is put
    /// together ([`Setup::problems`](crate::plugin::Setup::problems)):
    /// what `check` reports with the rest.
    pub fn plugin_problems(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .plugins
            .problems
            .iter()
            .flat_map(|check| check(self))
            .collect();
        // The statements written by hand, without a database.
        out.extend(self.statements.iter().flat_map(|s| s.problems()));
        // What each request tells the database (`Application::locals`).
        if let Some(locals) = self.plugins.services.get::<crate::locals::RequestLocals>() {
            out.extend(locals.problems());
        }
        out
    }

    /// The paths zeste would mount twice, or write two ways: what `check`
    /// reports. A path and a method served by two resources, views,
    /// endpoints or plugins' routes (axum refuses to start, actix-web
    /// answers with the first); one path whose segments are named
    /// differently by two of them (`/lines/{id}` and `/lines/{line}`),
    /// which axum refuses too; one path served in both forms
    /// (`/trains` and `/trains/`, by a domain under each trailing slash),
    /// where a client would find one or the other.
    pub fn route_problems(&self) -> Vec<String> {
        // `/lines/{}`: the shape a router matches, whatever the names and
        // the trailing slash.
        fn shape(url: &str) -> String {
            TrailingSlash::canonical(url)
                .split('/')
                .map(|part| match part.starts_with('{') && part.ends_with('}') {
                    true => "{}",
                    false => part,
                })
                .collect::<Vec<_>>()
                .join("/")
        }
        let table = self.route_table();
        let mut out = Vec::new();
        #[cfg(feature = "nested-routes")]
        out.extend(self.nesting_problems());
        let mut forms: Vec<(&str, &str)> = Vec::new();
        for (i, (method, url, by)) in table.iter().enumerate() {
            for (other_method, other_url, other_by) in &table[..i] {
                if shape(url) != shape(other_url) {
                    continue;
                }
                let (canonical, other_canonical) = (
                    TrailingSlash::canonical(url),
                    TrailingSlash::canonical(other_url),
                );
                if canonical == other_canonical && url != other_url {
                    // Once for each pair of paths, whatever the methods.
                    let pair = (url.as_str(), other_url.as_str());
                    if forms.contains(&pair) {
                        continue;
                    }
                    forms.push(pair);
                    out.push(format!(
                        "{other_url} ({other_by}) and {url} ({by}) are one path in two forms, \
                         with and without its trailing slash: a client finds one or the other; \
                         give their domains one trailing slash (Api::trailing_slash)"
                    ));
                } else if canonical != other_canonical {
                    let problem = format!(
                        "{other_url} ({other_by}) and {url} ({by}) are one path whose segments \
                         are named two ways: axum refuses it; give each segment one name"
                    );
                    if !out.contains(&problem) {
                        out.push(problem);
                    }
                } else if method == other_method {
                    // Two nested forms: said once, above.
                    if by.contains("` nested as `") && other_by.contains("` nested as `") {
                        continue;
                    }
                    out.push(format!(
                        "{method} {url} is served twice: by {other_by} and by {by}"
                    ));
                }
            }
        }
        out
    }

    /// What `check` says of the nested forms: a parent that is not
    /// mounted, one nobody may retrieve, two forms at one path, a
    /// resource that keeps its nested forms only while they are off.
    #[cfg(feature = "nested-routes")]
    fn nesting_problems(&self) -> Vec<String> {
        // `/stations/{}/notes`: the shape a router matches.
        fn shape(url: &str) -> String {
            url.split('/')
                .map(|part| match part.starts_with('{') && part.ends_with('}') {
                    true => "{}",
                    false => part,
                })
                .collect::<Vec<_>>()
                .join("/")
        }
        let mut out = Vec::new();
        let types: Vec<std::any::TypeId> = self.mounted().map(|m| m.served.type_id()).collect();
        let mut seen: Vec<(String, &'static str, &'static str)> = Vec::new();
        for mounted in self.mounted() {
            let Some(info) = mounted.served.nesting() else {
                continue;
            };
            for level in &info.parents {
                if !types.contains(&level.resource) {
                    out.push(format!(
                        "/{}: its parent `{}` is not mounted in the application: mount it \
                         (`Api::resource::<{}>()`), whose rules and query say which of its \
                         objects a user may see",
                        info.path, level.name, level.name
                    ));
                } else if !level.retrievable {
                    out.push(format!(
                        "/{}: no rule of its parent `{}` lets anyone retrieve it: every route \
                         of this form answers 404",
                        info.path, level.name
                    ));
                }
            }
            let at = shape(info.path);
            match seen.iter().find(|(other, ..)| *other == at) {
                Some((_, resource, form)) => out.push(format!(
                    "/{}: two nested forms at one path, `{resource}` nested as `{form}` and \
                     `{}` nested as `{}`: a client reaches one only; give one of them another \
                     path",
                    info.path, info.resource, info.name
                )),
                None => seen.push((at, info.resource, info.name)),
            }
        }
        for api in &self.apis {
            if self.nests(api) {
                continue;
            }
            for resource in api.resources.iter().filter(|m| m.unserved) {
                out.push(format!(
                    "/{}: it keeps its nested forms only (`flat = false`), and nested routes \
                     are off (Application::nested_routes, Api::nested_routes, \
                     ZESTE_NESTED_ROUTES): none of its routes is served",
                    resource.served.path()
                ));
            }
        }
        out
    }

    /// The operations of the OpenAPI document that do not say who may call
    /// them (`x-allowed`), or say it in words zeste does not read: the
    /// document served to each user ([`Documents::for_user`](crate::openapi::Documents::for_user))
    /// leaves them out. What `check` reports: only an operation added by
    /// hand ([`Document::path`](crate::openapi::Document::path)) can be one.
    pub fn document_problems(&self) -> Vec<String> {
        let documents = self.documents();
        let document = documents.full();
        let (mut out, _) = documents.served_problems();
        for (path, item) in document["paths"].as_object().into_iter().flatten() {
            for (method, operation) in item.as_object().into_iter().flatten() {
                let method = method.to_ascii_uppercase();
                match operation["x-allowed"].as_array() {
                    None => out.push(format!(
                        "{method} {path}: its operation in the OpenAPI document does not say who \
                         may call it: write `\"x-allowed\": [\"anyone\"]` (or `staff`, \
                         `authenticated`, `superuser`, `group(slug)`); the document served to \
                         each user leaves it out"
                    )),
                    Some(names) => {
                        for name in names {
                            let known = name
                                .as_str()
                                .is_some_and(crate::openapi::documents::is_known);
                            if !known {
                                out.push(format!(
                                    "{method} {path}: `x-allowed` names {name}, which is none of \
                                     anyone, authenticated, staff, superuser, group(slug): \
                                     nobody is let in by it in the document served to each user"
                                ));
                            }
                        }
                    }
                }
            }
        }
        out
    }
}
