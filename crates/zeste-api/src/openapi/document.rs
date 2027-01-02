//! [`Document`]: the OpenAPI document being written, resource by
//! resource, view by view, and the paths a plugin adds by hand; its
//! tags and their groups.
//!
//! What a resource or a view says of itself is gathered by generic
//! functions ([`Document::resource`], [`Document::view`]) into plain
//! values ([`Described`], [`DescribedAction`]), and the operations are
//! written from those by functions that know no resource, compiled once.
//!
//! The document's types are here; its parts by concern: `resource.rs` and
//! `operations.rs` (a resource, described, then written), `view.rs` (a
//! view), `throttled.rs` (the `429`s), `written.rs` (the document written).

mod events;
mod operations;
mod refused;
mod resource;
mod throttled;
mod view;
mod written;

use serde_json::{Map, Value, json};

use super::{Components, Parameter};
use crate::operations::Operations;
use crate::permissions::{Actions, Who};
use crate::resource::Method;

/// A tag, as the document declares it.
#[derive(Debug, Clone)]
struct Tag {
    name: String,
    title: String,
    description: String,
}

/// A group of tags (`x-tagGroups`): a domain's, a plugin's. `name` is
/// what [`Documents::domain`] knows it by, `title` what a reader sees.
#[derive(Debug, Clone)]
pub(crate) struct Group {
    pub(crate) name: String,
    pub(crate) title: String,
    pub(crate) tags: Vec<String>,
}

/// What a resource says of itself, without its types.
struct Described {
    /// Its model's table.
    table: &'static str,
    /// What its writes change besides (`touches(..)`).
    touches: Option<&'static [&'static str]>,
    /// What its writes refuse with besides (`answers(..)`).
    answers: Vec<(u16, Option<Value>)>,
    /// Its own path: its tag.
    path: &'static str,
    /// The path its routes are under: its own, or a nested form's
    /// (`trains/{train}/wagons`).
    url: String,
    /// What its operations' ids start with: its path, or its path and a
    /// nested form's name (`wagons_train`).
    ids: String,
    /// The path parameters of a nested form's parents, before every
    /// operation's own.
    parents: Vec<Value>,
    /// Each rule with the fields its mode hides.
    hidden: Vec<(Who, Actions, &'static [&'static str])>,
    /// Its title (the tag's `x-displayName`, the summaries' noun).
    title: String,
    /// One of its objects, with its article: `a station`.
    one: String,
    rules: Vec<(Who, Actions)>,
    out: Value,
    body: Value,
    /// Its input as a form, when it has files ([`forms::input_form`](super::forms::input_form)).
    form: Option<Value>,
    /// The operations it answers: the others are left out.
    operations: Operations,
    page: (u64, u64),
    /// The most rows its list answers without pagination (`max_rows`).
    most_rows: u64,
    /// Its pagination and count, resolved against the application's.
    pagination: crate::pagination::Pagination,
    count: crate::pagination::Count,
    ordering: Vec<&'static str>,
    default_ordering: Vec<&'static str>,
    searchable: bool,
    filters: Vec<Parameter>,
    /// Its typed parameters, its behaviours' and its serializers', by
    /// the operations that read them.
    parameters: crate::parameters::ParameterSet,
    actions: Vec<DescribedAction>,
    exports: Vec<&'static str>,
    description: &'static str,
    /// The names that stand for other fields, as the `fields` parameter's
    /// description lists them.
    aliases: &'static [crate::fields::Alias],
    /// The schema of its key, the `{id}` of its paths.
    key: Value,
    /// What its deletion answers: `None` for a 204.
    deletion: Option<Value>,
}

struct DescribedAction {
    /// What it writes besides its resource (`touches(..)`).
    touches: Option<&'static [&'static str]>,
    name: &'static str,
    detail: bool,
    method: Method,
    /// Its part of the URL ([`Action::path`](crate::Action::path)).
    path: &'static str,
    parameters: Vec<Parameter>,
    /// The segments of its path it reads.
    path_parameters: Vec<Parameter>,
    /// The schema of its body, and whether one must be sent.
    body: Option<(Value, bool)>,
    description: &'static str,
    cached: bool,
    /// The status of its answer: 200, or what `status = …` says.
    status: u16,
    /// The schema of its answer.
    answer: Value,
    /// The parts it reads, when it reads `Uploads`: its body a form.
    uploads: Option<crate::resource::Parts>,
    /// It has a body limit of its own, or reads `Uploads`: zeste answers
    /// its `413`, which the document says.
    limited: bool,
    /// The refusals it says it may answer (`answers(..)`): each status,
    /// and its type's schema (`None`: zeste's `Error`).
    answers: Vec<(u16, Option<Value>)>,
}

/// An OpenAPI 3.1 document, resource by resource.
pub struct Document {
    title: String,
    version: String,
    /// What the API is: `info.description`.
    description: String,
    paths: Map<String, Value>,
    /// The resources added, with the tables they serve: whose key is whose.
    served: Vec<super::Served>,
    components: Components,
    /// The export formats: name and media type.
    formats: Vec<(&'static str, &'static str)>,
    /// The tags, in the order they were declared.
    tags: Vec<Tag>,
    /// The groups of tags (`x-tagGroups`): a domain's, a plugin's.
    groups: Vec<Group>,
    /// The group the tags declared now go to ([`Document::group`]).
    current: Option<usize>,
    /// The GET operations whose answers a cache may keep (lists,
    /// retrieves, `cached` actions), by path: what
    /// [`Document::on_kept_reads`] adds to.
    kept_reads: Vec<String>,
    /// The application's pagination, for the resources that do not say
    /// theirs.
    paging: crate::pagination::Paging,
    /// The form of the paths of the resources and views added now
    /// ([`Document::with_trailing_slash`]).
    slash: crate::TrailingSlash,
    /// The application throttles the operations that do not say their
    /// throttling ([`Document::with_throttle`]).
    throttles: bool,
}

impl Document {
    /// An empty document, `title` and `version` its info's.
    pub fn new(title: &str, version: &str) -> Document {
        Document {
            title: title.to_owned(),
            version: version.to_owned(),
            description: String::new(),
            paths: Map::new(),
            served: Vec::new(),
            components: Components::default(),
            formats: Vec::new(),
            tags: Vec::new(),
            groups: Vec::new(),
            current: None,
            kept_reads: Vec::new(),
            paging: crate::pagination::Paging::default(),
            slash: crate::TrailingSlash::Never,
            throttles: false,
        }
    }

    /// Whether the application throttles the operations that do not say
    /// their own: a `429` in the answers of every throttled operation.
    pub fn with_throttle(mut self, throttles: bool) -> Document {
        self.throttles = throttles;
        self
    }

    /// The paths of the resources and views added from now on take this
    /// form (`/stations/` under `Always`): what the application sets for
    /// itself and for each domain ([`Api::document`](crate::Api::document)).
    pub fn with_trailing_slash(mut self, slash: crate::TrailingSlash) -> Document {
        self.slash = slash;
        self
    }

    /// The form of the paths added now: for a plugin's routes that follow
    /// the application's setting (`document.trailing_slash().apply("/auth/token")`),
    /// which [`Document::path`] writes as given.
    pub fn trailing_slash(&self) -> crate::TrailingSlash {
        self.slash
    }

    /// The application's pagination: what a resource that does not say
    /// its own is described with.
    pub fn with_paging(mut self, paging: crate::pagination::Paging) -> Document {
        self.paging = paging;
        self
    }

    /// The tags declared from now on are in the group `name`, shown as
    /// `title` (`x-tagGroups`): what [`Api::document`](crate::Api::document)
    /// does for its domain, and a plugin for its own routes. A group of
    /// that name already started is taken up again.
    pub fn group(mut self, name: &str, title: &str) -> Document {
        let index = match self.groups.iter().position(|g| g.name == name) {
            Some(index) => index,
            None => {
                self.groups.push(Group {
                    name: name.to_owned(),
                    title: title.to_owned(),
                    tags: Vec::new(),
                });
                self.groups.len() - 1
            }
        };
        self.current = Some(index);
        self
    }

    /// Declares the tag `name` (what an operation's `tags` names), shown
    /// as `title` (`x-displayName`) and described by `description`
    /// (CommonMark), in the current [group](Document::group). A tag
    /// already declared is kept as it was.
    pub fn tag(mut self, name: &str, title: &str, description: &str) -> Document {
        self.declare(name, title, description);
        self
    }

    fn declare(&mut self, name: &str, title: &str, description: &str) {
        if self.tags.iter().any(|tag| tag.name == name) {
            return;
        }
        self.tags.push(Tag {
            name: name.to_owned(),
            title: title.to_owned(),
            description: description.to_owned(),
        });
        if let Some(group) = self.current.and_then(|i| self.groups.get_mut(i)) {
            group.tags.push(name.to_owned());
        }
    }

    /// What the API is, for its readers (`info.description`, CommonMark).
    pub fn with_description(mut self, description: &str) -> Document {
        self.description = description.to_owned();
        self
    }

    /// The formats a list or an object can be exported in (the
    /// application's): each read operation says it.
    pub fn with_formats(mut self, formats: Vec<(&'static str, &'static str)>) -> Document {
        self.formats = formats;
        self
    }

    /// Adds `parameter` to every GET operation of the document: what
    /// every read takes (the request's language, `lang`).
    pub fn on_reads(mut self, parameter: Parameter) -> Document {
        let parameter = parameter.json();
        for item in self.paths.values_mut() {
            let Some(get) = item.get_mut("get") else {
                continue;
            };
            match get.get_mut("parameters").and_then(Value::as_array_mut) {
                Some(list) => list.push(parameter.clone()),
                None => get["parameters"] = json!([parameter.clone()]),
            }
        }
        self
    }

    /// Adds `parameter` to every GET operation whose answer a cache may
    /// keep: the lists, the retrieves, the actions that say `cached`. For
    /// the cache plugin's own parameters (`no_cache`).
    pub fn on_kept_reads(mut self, parameter: Parameter) -> Document {
        let parameter = parameter.json();
        for path in &self.kept_reads {
            let Some(get) = self.paths.get_mut(path).and_then(|p| p.get_mut("get")) else {
                continue;
            };
            match get.get_mut("parameters").and_then(Value::as_array_mut) {
                Some(list) => list.push(parameter.clone()),
                None => get["parameters"] = json!([parameter.clone()]),
            }
        }
        self
    }

    /// The schemas the document names: for a plugin's routes that answer
    /// an application's serializer or read its input
    /// (`S::schema(document.components())`).
    pub fn components(&mut self) -> &mut Components {
        &mut self.components
    }

    /// Adds an operation by hand: for a route that is not a resource (a
    /// webhook, a health check) and should be in the document. `method` is
    /// `get`, `post`…; `operation` is the OpenAPI operation object.
    ///
    /// Its tags not declared yet ([`Document::tag`]) are declared, in the
    /// current group, named by themselves. Write `x-allowed` (who may call
    /// it: `["anyone"]`, `["staff"]`…): the document served to each user
    /// ([`Documents::for_user`](super::Documents::for_user)) leaves out an operation without it.
    pub fn path(mut self, path: &str, method: &str, operation: Value) -> Document {
        let tags: Vec<String> = operation["tags"]
            .as_array()
            .map(|tags| {
                tags.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        for tag in tags {
            self.declare(&tag, &tag, "");
        }
        let entry = self
            .paths
            .entry(path.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(operations) = entry {
            operations.insert(method.to_ascii_lowercase(), operation);
        }
        self
    }
}
