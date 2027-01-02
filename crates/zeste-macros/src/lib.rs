//! zeste-macros: the derives.
//!
//! The generated code names the framework through the `zeste` facade
//! (`::zeste::query`, `::zeste::db`): a crate that derives depends on `zeste`.
//!
//! This file holds the entry points, each with its user documentation (the
//! attributes it takes): rustdoc shows it on the macro, and `zeste`
//! re-exports the macros. Each entry calls its module's `expand`, which
//! parses the item, checks it, then writes the generated items (`model.rs`
//! and `model/` show the layout: `def.rs`, `check.rs`, `emit/*.rs`). The
//! refusals' messages are tested in `tests.rs`.

#![warn(missing_docs)]

mod actions;
mod body_limit;
mod choices;
mod columns;
mod dates;
mod enum_type;
mod export;
mod filterset;
mod i18n;
mod input;
mod json_paths;
mod languages;
mod levels;
mod limits;
mod metadata;
mod mixin;
mod model;
mod own_pages;
mod page_fn;
mod pageset;
mod parameters;
mod relation;
mod resource;
mod row;
mod schema;
mod serializer;
mod sorting;
mod sql_function;
mod sse_events;
mod template;
mod test;
mod throttle;
#[cfg(feature = "translate")]
mod translate;
mod util;
mod view;
mod walk;

use proc_macro::TokenStream;

/// Makes a struct a model: one table, read and queried through typed paths.
///
/// ```ignore
/// # // from: examples/queries/src/models/station.rs#model
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "railway_station")]
/// #[reverse(name = departures, model = Journey, fk = "origin_id")]
/// pub struct Station {
///     pub id: StationId,
///     #[column(max_length = 8, unique)]
///     pub code: String,
///     #[column(max_length = 200)]
///     pub name: String,
///     #[column(max_length = 100)]
///     pub city: String,
///     pub platforms: i32,
///     #[fk(Region)]
///     pub region_id: RegionId,
///     #[column(db_default = "'OK'")]
///     pub status: RecordStatus,
///     #[column(default = Json::default(), db_default = "'{}'::jsonb")]
///     pub facilities: Json<Facilities>,
/// }
/// ```
///
/// `StationId` is the alias the derive makes for the model's key, a key of
/// the table `railway_station` (`Id<TableKey<HASH, i64>>`): a field of it
/// holds a station's key and no other table's. A model whose key field is a raw type
/// (`pub id: i64`, `Uuid`, `String`) has raw keys, and no alias.
///
/// Struct attributes:
///
/// - `#[model(table = "…")]` (required). Also `pk = "…"` (default `id`),
///   `tree = "parent_id"`, which adds `descendants(root)`: a recursive CTE
///   of a row and everything below it, and `scoped`: the model has no
///   default query. `Query::<M>::new()` then does not compile; a query
///   starts from a scope the model defines (`Bill::integrated()`), built on
///   `Query::all()`. For a model whose table holds rows most code must not
///   see, as a filtering default manager does in Django, but said at each
///   use. `key = Uuid`: the raw type of a typed key (`pub id: NoteId`), an
///   `i64` by default. `prefix = "note"`: its keys are sent as `"note_…"`.
///   `grants(target = Line, levels = LineLevel)`: the model is a table of
///   grants, who holds which level on which `Line` (as `django-guardian`'s,
///   for one model). Its columns are found: a `#[fk(Line)]` (`key = …` when
///   there are two), a column of the levels (a `#[derive(Levels)]` enum), a
///   `user_id` and/or a `group_id` (`user = …`, `group = …` for other
///   names). It gives `Line::granted(user, level)`, a `Cond` for a mode's
///   query, and `Line::levels(ctx, &ids)`, read by
///   `#[computed(levels = Line)]`;
///   `inherits(parent = P, by = column, [A, B] => C, ..)` adds the levels a
///   grant on the parent `P` gives. The grants' model lives in the crate of
///   its target. See the book, "Permissions per object".
/// - `#[reverse(name = …, model = …, fk = "…")]`: a relation whose foreign
///   key is held by `model` (1-N), once per relation: a key `#[fk(Self)]`
///   of a model this crate names. The relation back along a key declared
///   by its table is the `back` of the relation that follows it.
/// - `#[m2m(name = …, model = …, through = "…", from = "…", to = "…")]`: a
///   relation through a link table; `from` is the link column pointing here,
///   `to` the one pointing to `model`.
///
/// Field attributes:
///
/// - `#[fk(Target)]` on a `…_id` field: a foreign key to `Target`. The
///   relation takes the field's name without `_id`; `name = …` overrides
///   it. It is nullable when the field is an `Option`. `on_delete =
///   cascade | set_null | restrict` is for the schema.
///   `reverse = …` also gives `Target` the relation back to this model:
///   for a target in another crate, which cannot declare it itself. It
///   comes as two traits, `<Target><Relation>` and `<Target>Path<Relation>`,
///   to bring into scope where the relation is used.
/// - `#[fk(table = "…")]`: a foreign key to a model this crate cannot name,
///   because that model's crate depends on this one. Here it is a column
///   and a constraint; its type is `zeste::table_key!("…")`, the model's key
///   alias by another name (or a raw `i64`). The relation along it is
///   declared where both models are seen, in both directions:
///   [`relations!`] or [`Relation`](derive@Relation), listed in `app()`.
///   With `unfollowed`, no relation follows it (yet); with `external`, the
///   table has no model in the application and no relation is expected.
///   These names are checked by `zeste::schema::lint`, over the
///   application's whole schema.
/// - `#[column(..)]`: `max_length = N` (a `String` is `text` without
///   it), `db_default = "<SQL expression>"`, `unique`, and `sql = "<type>"`
///   when the Rust type does not tell the SQL type. `default = <Rust
///   expression>` is no SQL: the value a generated input
///   (`#[zeste::input]`) writes on a creation.
///   `read = "<SQL template>"` reads the column through SQL, `{}` being the
///   column: `read = "ST_AsGeoJSON({})::jsonb"` for a geometry held as a
///   `serde_json::Value`. Filters and ordering still see the stored column.
///
/// For a struct `Bill` this emits:
///
/// - `impl Model` (table, key, columns in field order) and `impl FromRow`;
/// - `pub type BillId`, when the key field names it;
/// - `impl Schema`: the type, nullability, key, default and foreign key of
///   each column, and the link tables of the m2m relations;
/// - one `static BILL_<RELATION>: Hop` per relation;
/// - `BillPath`, a path ending at a `Bill`, with one method per column and
///   per relation, and `any(..)`;
/// - the same methods on `Bill` itself, starting a path: `Bill::code()`,
///   `Bill::storage().name()`.
///
/// A relation to `some::path::Target` returns `some::path::TargetPath`: the
/// path type must be reachable next to the model.
#[proc_macro_derive(
    Model,
    attributes(
        model, fk, reverse, m2m, column, index, unique, check, embed, embeddings, i18n
    )
)]
pub fn derive_model(input: TokenStream) -> TokenStream {
    let mut input = syn::parse_macro_input!(input as syn::DeriveInput);
    util::open_field_types(&mut input);
    model::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A relation along a key declared by its table (`#[fk(table = "…")]`),
/// declared by a crate that sees both models, on a unit struct:
///
/// ```ignore
/// # // from: examples/api/src/relations.rs#derive
/// /// The station's manager.
/// #[derive(zeste::Relation)]
/// #[relation(from = Station, key = manager_id, to = User, name = manager, back = managed_stations)]
/// pub struct StationManagerRelation;
/// ```
///
/// It gives `Station::manager()` and `station_path.manager()` (the
/// traits `StationManager` and `StationPathManager`), and, with `back`,
/// `User::managed_stations()` and `user_path.managed_stations()`
/// (`UserManagedStations`, `UserPathManagedStations`): traits of this
/// crate, brought into scope where the relation is used. The path along
/// the key is nullable when the key is an `Option`.
///
/// `StationManagerRelation::declared()` is the relation as the check of
/// the application's schema sees it: the crate lists it in its
/// `relations()`, which `app()` gives (`.relations(…)`). Several
/// relations are shorter with [`relations!`], which also writes
/// `relations()`.
///
/// Checked when the code compiles: `key` is a field of `from` declared
/// `#[fk(table = "…")]`, that table is `to`'s, and the names are not
/// taken on the models (by a column, a relation or a method of their
/// paths).
#[proc_macro_derive(Relation, attributes(relation))]
pub fn derive_relation(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    relation::derive(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Relations along keys declared by their table, declared by a crate that
/// sees both models: several at once, each as `#[derive(Relation)]`
/// writes it.
///
/// ```ignore
/// # // from: examples/api/src/relations.rs#macro
/// zeste::relations! {
///     /// The journey's driver.
///     Journey.driver_id -> User as driver,
///         /// The journeys a user drives.
///         back driven_journeys;
///     /// Who checks the tickets.
///     Journey.controller_id -> User as controller;
/// }
/// ```
///
/// Each line is `<Model>.<key> -> <Target> as <relation>`, then
/// optionally `, back <relation>`; doc comments go before a line, and
/// before `back` for the relation back. Each relation is a unit struct
/// named `<Model><Relation>Relation` (`StationManagerRelation`), and the
/// macro writes `pub fn relations()`, the list `app()` gives with
/// `.relations(…)`.
#[proc_macro]
pub fn relations(input: TokenStream) -> TokenStream {
    relation::relations(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Typed query parameters: what a resource, a behaviour or a serializer
/// reads from the query string besides its filters
/// (`zeste::api::parameters`).
///
/// ```ignore
/// # // from: examples/api/src/stations/parameters.rs#parameters
/// #[derive(Debug, Parameters)]
/// #[parameters(read_by(StationResource, StationOut), on(list, retrieve))]
/// pub struct StationParams {
///     /// `all` adds the stations that are closed.
///     #[parameter(default)]
///     pub show: Show,
///     /// `false` leaves out the halts, of one platform at most.
///     #[parameter(default = true)]
///     pub with_halts: bool,
///     /// `lng,lat`: adds `distance`, in metres from there.
///     pub near: Option<Vec<f64>>,
/// }
/// ```
///
/// - A field is a parameter: its name (`#[parameter(name = "…")]`,
///   `alias = "…"` repeatable), its type (`String`, `bool`, the integers
///   and floats, `Vec<T>` comma-separated, an enum deriving
///   [`ParamValue`]), its doc comment (or `description = "…"`) the
///   document's text. An `Option` is `None` when not sent; any other type
///   needs `#[parameter(default)]` or `default = …`: a parameter is never
///   required (an action's `#[query]` may be). `#[parameter(present)]` on
///   a `bool`: true when the name is in the query string, whatever its
///   value, even empty (`?flat`).
/// - `read_by(..)`: the resources and serializers that read it; each
///   must list it (`parameters(StationParams)`), or it does not compile.
///   A struct shared by many names none: the functions reading it are
///   bound by `R: Declares<Shared>`.
/// - `on(..)`: the operations that read it before they start and whose
///   document lists it (`list`, `retrieve`, `create`, `update`,
///   `destroy`, an action's name); every one by default.
///
/// Read with `ctx.parameters::<StationParams>()`.
#[proc_macro_derive(Parameters, attributes(parameters, parameter))]
pub fn derive_parameters(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    parameters::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The values of a typed parameter: an enum of unit variants, each sent
/// as its snake-case name (`ShowAll` is `show_all`), or
/// `#[value(name = "…")]`. Anything else is a 400; the document lists
/// them as an `enum`.
#[proc_macro_derive(ParamValue, attributes(value))]
pub fn derive_param_value(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    parameters::expand_value(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Makes a struct a filterset: the filters of a list, one query-string
/// parameter per field, as `django-filter`'s `FilterSet`.
///
/// ```ignore
/// # // from: examples/api/src/stations/filters.rs#filters
/// #[derive(Debug, Default, FilterSet)]
/// #[filterset(model = Station)]
/// pub struct StationFilters {
///     #[filter(path = Station::status())]
///     pub status: Option<String>,
///     #[filter(path = Station::platforms(), lookup = ge)]
///     pub min_platforms: Option<i32>,
///     #[filter(path = Station::flags(), lookup = contains)]
///     pub flags: Option<Vec<String>>,
///     /// Stations of this region.
///     #[filter(path = Station::region_id(), alias = "in")]
///     pub region: Option<RegionId>,
///     /// Stations a journey is still to leave from (or none is).
///     #[filter(method = awaiting)]
///     pub awaiting: Option<bool>,
/// }
///
/// fn awaiting(query: Query<Station>, awaiting: bool) -> Query<Station> {
///     let to_leave = Station::departures().any(|journey| journey.departed().eq(false));
///     query.filter(if awaiting { to_leave } else { !to_leave })
/// }
/// ```
///
/// A resource names it, `#[resource(filters = StationFilters, ..)]`; then
/// `GET /stations?status=open&min_platforms=4`. Every field is an
/// `Option<T>`, `None` when the request does not use it; `T` says how the
/// text is read (a `String`, a `bool`, a number or a date by its
/// `FromStr`, a model's key, a `Vec` of them from a comma-separated list).
///
/// `#[filter(..)]`, on every field: `path = M::col()` compares a column (or
/// a path) with the value, `lookup = …` says how (`eq` by default, `in`
/// for a list; `ge`, `contains`, `under(Model, ..)`… listed in the book's
/// chapter "Filters"); or `method = f` calls `f(query, value)` instead, `filters`
/// and `ctx` giving it the filterset and the request too. `name = "…"` and
/// `alias = "…"` name the parameter, `description = "…"` its OpenAPI
/// description (the doc comment by default). `#[filterset(model = M)]` on
/// the struct is required.
#[proc_macro_derive(FilterSet, attributes(filterset, filter))]
pub fn derive_filterset(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    filterset::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Makes a struct an output shape for a model, with on-demand fields.
///
/// ```ignore
/// # // from: examples/api/src/journeys/serializers.rs#serializer
/// #[derive(Debug, Clone, Serializer)]
/// #[serializer(model = Journey)]
/// pub struct JourneyOut {
///     #[field(mandatory)]
///     pub id: Option<JourneyId>,
///     pub code: Option<String>,
///     #[field(name = "train", mandatory)]
///     pub train_id: Option<TrainId>,
///     pub origin_id: Option<StationId>,
///     pub departs_at: Option<Timestamp>,
///     pub departed: Option<bool>,
///     #[nested(key = train_id, fields(id, number), on_request)]
///     pub train_details: Option<TrainOut>,
///     #[nested(key = origin_id, on_request)]
///     pub origin_details: Option<StationBrief>,
///     #[nested(many, by = Delay::journey_id(), on_request)]
///     pub delays_details: Option<Vec<DelayOut>>,
///     /// How many minutes late it is.
///     #[computed(loader = minutes_late, key = id, reads(Delay))]
///     pub late: Option<i32>,
/// }
///
/// /// The longest delay said of each journey of the page: one query.
/// async fn minutes_late(
///     ctx: &Ctx,
///     journeys: Vec<JourneyId>,
/// ) -> Result<HashMap<JourneyId, i32>, ApiError> {
///     let query = Query::<Delay>::new()
///         .filter(Delay::journey_id().in_(journeys))
///         .order_by([Delay::minutes().asc()])
///         .select((Delay::journey_id(), Delay::minutes()));
///     Ok(ctx.db.rows(&query).await?.into_iter().collect())
/// }
/// ```
///
/// Every field is an `Option`: `None` when the request did not select it, in
/// which case it is left out of the JSON. The derive implements both
/// `zeste::api::Serializer` and `serde::Serialize`; do not derive the latter.
///
/// A field is one of:
///
/// - a **column** (no attribute, or `#[field(..)]`): the model field of the
///   same name, or `column = other`. `with = function` converts the model's
///   value into the output's (a date format, a unit). A nullable column is an
///   `Option<Option<T>>` and goes out as `null`.
/// - `#[nested(key = fk_field)]`: the serializer of a foreign key's target,
///   loaded for the whole page in one query. `via(Link, field)` goes through
///   one intermediate model. Write the type `Option<Option<S>>` for a
///   nullable key that must go out as `null`. The nested type must be
///   `Clone`: rows of a page can share a target.
/// - `#[nested(many, by = Child::parent_id())]` or
///   `#[nested(many, m2m = PARENT_CHILDREN)]`: an `Option<Vec<S>>` of the
///   related rows, by primary key. `from = field` names the row's own key
///   when it is not `id`. `query = <expression>` gives the rows to read
///   from; it is required when the related model is scoped.
/// - `#[computed(loader = function, key = field)]`: a value per key, from
///   `async fn(ctx: &Ctx, keys: Vec<i64>) -> Result<HashMap<i64, V>, E>`.
///   A key without value gets `V::default()`, or with `optional` the field
///   is left out for that row. `#[computed(levels = M)]` instead of
///   `loader`, on a `LevelSet<L>` field: the request's user's levels on
///   each object, from `M`'s grants (`#[model(grants(..))]`), in one query
///   per page; `key` is `id` unless said.
/// - `#[annotated(expr = <SQL expression>)]`: a value the database computes
///   for each row of the page, in one query: `Client::restos().count()`, a
///   distance. The expression can use `ctx` (the request: its user, its
///   parameters) and can be an `Option`: when it is `None` for a request,
///   the field is left out. `from = field` names the row's own key when it
///   is not `id`. `with = function` converts the value read, as on a
///   column: the value is then read as the type the function takes.
/// - `#[m2m_ids(hop = MODEL_RELATION)]`: the ids of an m2m relation, by
///   the related key; `link_order` in the order the links were made;
///   `query = <Query<Target>>` through that query, in its order. `key =
///   field` names the row's own key when it is not `id`.
///
/// `fields(a, b)` on a nested field fixes what the nested serializer sends;
/// without it, its default fields.
///
/// Any of the attributes also takes the selection keys: `name = "…"` (the
/// JSON name, default the field name), `mandatory`, `on_request`,
/// `default_with = "param"` (with `on_request`: sent by default when the
/// request has `param`), `skip_null` (a null value is left out, as an
/// unselected field: only on a field that can be null, `Option<Option<T>>`
/// or `Option<serde_json::Value>`) and `implies(a, b)`.
///
/// On the struct, `#[serializer(..)]` takes, besides `model`, names that
/// stand for fields in `fields`, `include` and `omit`:
/// `alias(name = field, other = (a, b))`, and `prefix(name_ = field)` for
/// every longer name starting with `name_` that is not a field nor an
/// alias. Each target is a field's JSON name; an alias is not one.
/// `skip_nulls` puts `skip_null` on every field that can be null.
#[proc_macro_derive(
    Serializer,
    attributes(serializer, field, nested, computed, annotated, m2m_ids)
)]
pub fn derive_serializer(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    serializer::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A struct read as the rows of a query of one model: its fields say
/// where their columns come from.
///
/// ```ignore
/// # // from: examples/queries/src/rows.rs#row
/// #[derive(Debug, Row)]
/// #[row(of = Station)]
/// pub struct StationSheet {
///     pub id: StationId, // Station::id()
///     pub code: String,  // Station::code()
///     #[row(from = region.name)]
///     pub region: String, // Station::region().name()
///     #[row(expr = Station::departures().count())]
///     pub departures: i64,
///     #[row(skip)]
///     pub share: f64, // computed in Rust, after
/// }
///
/// /// The stations, each with its share of the departures.
/// pub async fn sheets(db: &Db) -> Result<Vec<StationSheet>, Error> {
///     let query = Query::<Station>::new()
///         .order_by([Station::id().asc()])
///         .select(StationSheet::columns());
///     let mut sheets = db.rows(&query).await?; // a Vec<StationSheet>
///     let all: i64 = sheets.iter().map(|sheet| sheet.departures).sum();
///     for sheet in &mut sheets {
///         sheet.share = sheet.departures as f64 / all.max(1) as f64;
///     }
///     Ok(sheets)
/// }
/// ```
///
/// - `#[row(of = Model)]` on the struct, required (or `cte`, below): the model whose queries
///   it reads. `columns()` is selected on a query of that model only.
/// - On a field: nothing (the model's column of its name), `from = a.b`
///   (a path from the model), `expr = …` (any expression of a known type:
///   an aggregate, an extra, a scalar sub-query, a tree's depth), or `skip`
///   (not read: its `Default`, which the code sets after). `name = "…"` is
///   its name on the wire.
///
/// Each field's type is held to what its column gives, when the code
/// compiles: a count read as an `i32`, a nullable column read as a
/// `String`, do not compile. The derive writes `FromRow`, reading the
/// columns in the fields' order, and `Serialize` and `JsonSchema`: a key
/// whose model has a prefix is sent with it.
///
/// A row is also a CTE's columns: `Cte::of("name", query)` on a query that
/// selected `columns()` is a `Cte<Row>`, whose columns are read typed,
/// `cte.c().field()` (the derive writes `{Row}Columns`).
///
/// `#[row(cte)]` instead of `of`: a row without a model, whose columns a
/// query gives, `Below::columns((Region::id(), …))`, each held to its
/// field. What a recursive CTE's rows are (`Cte::recursive_of`). It has no
/// `from`, `expr` or `name`, and writes no `Serialize` nor `JsonSchema`.
#[proc_macro_derive(Row, attributes(row))]
pub fn derive_row(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    row::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The node of a type held in a JSON column (`Json<T>`): a method per key,
/// as serde writes the keys. `#[zeste::json]` writes it with serde's
/// derives and `JsonSchema`; this derive alone is for a type that writes
/// those itself.
#[proc_macro_derive(JsonPaths)]
pub fn derive_json_paths(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    json_paths::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A type held in a JSON column: serde's `Serialize` and `Deserialize`
/// (through zeste's serde), `JsonSchema` and `JsonPaths`. Above the item's
/// other derives.
///
/// ```ignore
/// # // from: examples/queries/src/models/station.rs#json
/// /// What a station has for its passengers.
/// #[zeste::json]
/// #[derive(Debug, Clone, Default, PartialEq)]
/// #[serde(default)] // the column's default, `{}`, reads as `Default`
/// pub struct Facilities {
///     /// Places for bicycles.
///     pub bicycles: i64,
///     pub wifi: bool,
/// }
/// ```
///
/// A key missing from a row is an error when the row is read, unless its
/// field is an `Option` or has a default (serde's `default`, above on the
/// whole struct).
#[proc_macro_attribute]
pub fn json(args: TokenStream, item: TokenStream) -> TokenStream {
    json_paths::attribute(args.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The OpenAPI schema of a struct or an enum of the application, as serde
/// sends it: what an action that answers it says in the document.
///
/// ```ignore
/// # // from: examples/api/src/stations/nearest.rs#schema
/// /// The station nearest to a point.
/// #[derive(serde::Serialize, zeste::JsonSchema)]
/// pub struct Nearest {
///     pub station: StationId,
///     pub name: String,
///     /// In metres; absent when the point is in the station.
///     #[serde(skip_serializing_if = "Option::is_none")]
///     pub distance: Option<f64>,
/// }
/// ```
///
/// A struct with named fields is an object, a named component; a newtype
/// its inner type; an enum in serde's representations (unit variants as a
/// string's `enum`, `tag`, `content`, `untagged`). Generic types are
/// described for each instance (`Envelope_for_StationOut`). Doc comments are
/// the descriptions.
///
/// serde's attributes are read: `rename`, `rename_all`,
/// `rename_all_fields`, `skip`, `skip_serializing`, `skip_serializing_if`
/// (not required), `flatten`, `tag`, `content`, `untagged`, `transparent`,
/// `into`; those that only change what is read are passed over
/// (`default`, `alias`, …). `serialize_with`, `with` and `getter` need
/// `#[schema(as = Type)]`, saying what the field sends; `remote` and the
/// identifiers are refused.
///
/// `#[schema(description = "…")]` replaces a doc comment (`""`: none).
///
/// Every field's type must have a schema (`JsonSchema`): "`T` has no JSON
/// schema" at the field otherwise.
#[proc_macro_derive(JsonSchema, attributes(schema))]
pub fn derive_json_schema(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    schema::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// An enum of server-sent events: each variant an event, its name the
/// variant's in snake case (`#[sse(name = "…")]` to change it), its value
/// the event's data. An `Sse<JobEvent>` writes `event: progress` and the
/// value alone on `data:`.
///
/// ```ignore
/// # // from: examples/services/src/projects/progress.rs#events
/// /// What the browser is told, each event by its name: `progress`, then
/// /// `finished`.
/// #[derive(Debug, Clone, SseEvents)]
/// pub enum ProjectEvent {
///     Progress(Progress),
///     #[sse(name = "finished")]
///     Done,
/// }
/// ```
///
/// A variant holds one value (whose type has a JSON schema) or none (its
/// data `null`). Writes `Serialize` (`{"progress": …}` outside a stream)
/// and `JsonSchema` (a `oneOf` of the values; the document names each
/// event in `x-sse-events`): do not derive them beside it. Answered by an
/// `#[action(GET, sse)]` only.
#[proc_macro_derive(SseEvents, attributes(sse))]
pub fn derive_sse_events(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    sse_events::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Exposes a model over HTTP.
///
/// ```ignore
/// # // from: examples/api/src/reservations/views.rs#resource
/// #[derive(Resource)]
/// #[resource(model = Reservation, path = "reservations", out = ReservationOut,
///            input = ReservationIn, mode = ReservationMode, delete,
///            hooks, hooks_write(booked_by), actions, pagination = cursor)]
/// #[rule(staff, mode = ReservationMode::Full)]
/// #[rule(group("controllers"), actions(list, retrieve), mode = ReservationMode::Read)]
/// #[rule(authenticated, actions(list, retrieve, create, cancel), mode = ReservationMode::Own)]
/// #[mode(ReservationMode::Full, query = Query::new())]
/// #[mode(ReservationMode::Read, query = Query::new(), hide(booked_by))]
/// #[mode(ReservationMode::Own, query = own(ctx, user))]
/// #[ordering(by(id, created), default("-id"))]
/// pub struct ReservationResource;
/// ```
///
/// - `#[resource(..)]`: `model`, `path` and `out` are required. `filters` is
///   a `FilterSet`; `input` an `Input`, which makes the resource writable
///   (POST, PUT, PATCH); `delete` allows DELETE; `hooks` says the
///   application writes `impl Writes for …` itself (what a write does
///   around its statement, and what a deletion does); `mode` is the type of
///   the permission modes; `actions` plugs in the block marked
///   `#[actions]`; `page_size`, `max_page_size` and `ignore_unknown_fields`
///   change the defaults; `pagination` is `pages`, `limit_offset`,
///   `cursor` or `none` (a bare array, with `max_rows = N`, the most rows
///   it answers), `count` `exact`, `estimate` or `none`; `walk = "300ms"`
///   is how long a page may be looked for along the index of its order.
/// - `#[rule(who, actions(..), mode = ..)]`, in order, the first accepting
///   rule wins. `who` is `anyone`, `authenticated`, `staff`, `superuser` or
///   `group("pattern", ..)`. Without `actions(..)` the rule covers every
///   action. The built-in actions are `list`, `retrieve`, `create`, `update`
///   (PUT), `partial_update` (PATCH) and `destroy`.
/// - `#[mode(Value, query = .., hide(..))]`, one per mode: the rows a request
///   in that mode sees and the fields it may not read. A mode without its
///   `#[mode(..)]` does not compile. The query can use `ctx` (and through
///   it the request's parameters, `ctx.params`); if it uses `user`, the
///   signed-in user, an anonymous request gets no row.
///   A resource without `mode` takes `query = ..` in `#[resource(..)]`.
/// - `#[search(path, mode)]`, one per searched field; the mode is `contains`
///   (default), `starts_with`, `exact`, `unaccent` (contains, whatever the
///   accents), `full_text`, `unaccent_full_text` or `regex`.
/// - `#[ordering(by(a, b = path), default("-a"))]`: the names a client may
///   order by; a bare name is the model's column of that name. The
///   expression can use `ctx`, the request (its typed parameters:
///   `ctx.parameters::<P>()`), and be an `Option`: `None` makes the name
///   unknown for that request.
/// - `#[resource(.., parameters(P, Q))]`: the typed parameters it reads
///   ([`Parameters`]); its behaviours' and its serializers' are added.
#[proc_macro_derive(Resource, attributes(resource, rule, mode, search, ordering))]
pub fn derive_resource(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    resource::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A view: an endpoint that is not a resource (DRF's `APIView`). A path,
/// its rules, and the actions of its `#[actions] impl` block.
///
/// ```ignore
/// # // from: examples/api/src/dashboard.rs#view
/// /// The railway's figures.
/// #[derive(View)]
/// #[view(
///     path = "dashboard",
///     parameters(Period),
///     throttle(scope = "figures", user = "60/minute")
/// )]
/// #[rule(staff)]
/// #[rule(group("controllers"), actions(summary))]
/// pub struct Dashboard;
///
/// #[actions]
/// impl Dashboard {
///     /// The journeys and the delays of the period, `GET /dashboard`.
///     #[action(GET, path = "")]
///     pub async fn summary(ctx: &Ctx) -> Result<Summary, ApiError> {
///         let from = since(ctx);
///         let journeys = Query::<Journey>::new().filter(Journey::departs_at().ge(from));
///         let delays = Query::<Delay>::new().filter(Delay::reported().ge(from));
///         Ok(Summary {
///             journeys: ctx.db.count(&journeys).await?,
///             delays: ctx.db.count(&delays).await?,
///         })
///     }
///
///     /// A station's traffic, `GET /dashboard/stations/{station}`.
///     #[action(GET, path = "stations/{station}")]
///     pub async fn station(ctx: &Ctx, #[path] station: StationId) -> Result<Traffic, ApiError> {
///         let journeys = Query::<Journey>::new().filter(Journey::departs_at().ge(since(ctx)));
///         let departures = journeys.clone().filter(Journey::origin_id().eq(station));
///         let arrivals = journeys.filter(Journey::destination_id().eq(station));
///         Ok(Traffic {
///             departures: ctx.db.count(&departures).await?,
///             arrivals: ctx.db.count(&arrivals).await?,
///         })
///     }
/// }
/// ```
///
/// `#[view(..)]`: `path = "…"` (required; segments `{name}` are read by
/// every action), `parameters(..)`, `options(..)`. `#[rule(..)]` as a
/// resource's, without modes. Mounted with `Api::view::<Dashboard>()`.
#[proc_macro_derive(View, attributes(view, rule))]
pub fn derive_view(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    view::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The pages of a model, declared as a resource is (`zeste::pages`): its
/// list and its detail, with a resource's rules, search and ordering.
///
/// ```ignore
/// # // from: examples/site/src/books/mod.rs#set
/// /// Everyone reads the books; who is signed in borrows them.
/// #[derive(PageSet)]
/// #[pages(model = Book, lang = Lang, name = "books", lookup = slug, filters = BookFilters,
///         path(Fr = "livres", En = "books", Es = "libros"),
///         list(template = BookList, page_size = 20), detail(template = BookDetail), own_pages)]
/// #[rule(anyone, actions(list, detail))]
/// #[rule(authenticated, actions(borrow))]
/// #[search(Book::title(), unaccent)]
/// #[ordering(by(title, year), default("title"))]
/// pub struct BookPages;
/// ```
///
/// `#[pages(..)]`: `model` and `path` (required), `name` (its pages'
/// names' prefix, the path by default), `lookup` (the column its detail's
/// path names an object by; the key by default), `filters`, `lang` (the
/// site's languages), `query = f` (`fn(&Ctx) -> Query<Model>`, the rows it
/// shows), `list(template = T, page_size = n)`, `detail(template = T)`,
/// `cached(seconds)`. Each template implements `ListTemplate<Model>` or
/// `DetailTemplate<Model>`. `#[rule(..)]` as a resource's, its actions the
/// set's pages (`list`, `detail`), one at least; `#[search(..)]` and
/// `#[ordering(..)]` as a resource's.
#[proc_macro_derive(PageSet, attributes(pages, rule, search, ordering))]
pub fn derive_page_set(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    pageset::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A page set's own pages, on an `impl` block of it (its
/// `#[pages(.., own_pages)]` says so):
///
/// ```ignore
/// # // from: examples/site/src/books/mod.rs#own-pages
/// #[own_pages]
/// impl BookPages {
///     /// A member borrows the book: a button on its page.
///     #[page(POST, detail, path = "emprunter")] // POST /livres/{slug}/emprunter, books:borrow
///     async fn borrow(page: PageCall<Lang>, book: Book) -> Result<Html, PageError> {
///         let update = Update::<Book>::new()
///             .set(Book::available(), false)
///             .filter(Book::id().eq(book.id));
///         page.ctx.db.execute(&update).await?;
///         Ok(Html::redirect(&url(&page, "detail", &book)))
///     }
/// }
/// ```
///
/// `#[page(..)]`: `GET` or `POST`, `path = "…"` (the method's name by
/// default), `detail` (below an object's path, the object given). Who may
/// read it, the set's rules say (`#[rule(authenticated, actions(borrow))]`).
#[proc_macro_attribute]
pub fn own_pages(_args: TokenStream, item: TokenStream) -> TokenStream {
    let block = syn::parse_macro_input!(item as syn::ItemImpl);
    own_pages::expand(block)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A function page whose segments are its arguments, checked when the
/// code compiles:
///
/// ```ignore
/// # // from: examples/site/src/articles/mod.rs#page
/// /// An article's page.
/// #[page(
///     GET,
///     path(Fr = "article/{slug}", En = "article/{slug}", Es = "articulo/{slug}")
/// )]
/// pub async fn article(page: PageCall<Lang>, slug: String) -> Result<Html, PageError> {
///     let lang = page.lang();
///     // The slug in that language, else in French: COALESCE(slug_en, slug_fr).
///     let query = Query::<Article>::new().filter(Article::i18n().slug(lang).eq(slug));
///     let found = page.ctx.db.first(&query).await?;
///     let article = found.ok_or(PageError::NotFound)?;
///     let tables = article.tables.values();
///     Html::of(ArticlePage {
///         frame: frame::frame(&page).await?,
///         title: article.title(lang).to_owned(), // in that language, else in French
///         body: article.body(lang).to_owned(),
///         tables: tables.map(|table| table.html_with(lang, cell)).collect(),
///         untranslated: article.title_only(lang).is_none(), // in that language, or None
///     })
/// }
/// ```
///
/// `GET` or `POST`, then its path (the same in every language) or
/// `path(Fr = "pain/{slug}", En = "bread/{slug}")` (a variant of the
/// site's languages each), and `name = "…"` (the function's name by
/// default). Each `{segment}` of a path is an argument after `page`, read
/// as its type (a value that does not parse is the 404 page), and each
/// such argument a segment. The function becomes `fn bread() -> Page<L>`;
/// rules, keeping and throttling are the builder's (`bread().cached(..)`).
#[proc_macro_attribute]
pub fn page(args: TokenStream, item: TokenStream) -> TokenStream {
    let function = syn::parse_macro_input!(item as syn::ItemFn);
    page_fn::expand(args.into(), function)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A front end's files built into the binary (zeste's feature `embedded-assets`),
/// served by `Assets::embedded::<Front>("/assets")`:
///
/// ```ignore
/// # // from: examples/site/src/lib.rs#embed
/// #[zeste::pages::embed("front/dist/assets")] // from the crate's folder
/// struct Front;
///
/// # // from: examples/site/src/lib.rs#assets
/// .with(Assets::embedded::<Front>("/assets"))
/// ```
///
/// rust-embed's derive: the folder read when the code compiles (a folder
/// that does not exist does not compile), from the disk in a debug build.
#[proc_macro_attribute]
pub fn embed(args: TokenStream, item: TokenStream) -> TokenStream {
    let folder = syn::parse_macro_input!(args as syn::LitStr);
    let item = proc_macro2::TokenStream::from(item);
    quote::quote! {
        #[derive(::zeste::pages::rust_embed::RustEmbed)]
        #[folder = #folder]
        #[crate_path = "::zeste::pages::rust_embed"]
        #item
    }
    .into()
}

/// An endpoint: a view of one action, written as a function (DRF's
/// `@api_view`).
///
/// ```ignore
/// # // from: examples/api/src/signals.rs#endpoint
/// /// The signalling system calls this when a train leaves. Never throttled:
/// /// a train does not wait.
/// #[endpoint(POST, path = "signals/departed", rule(staff), throttle(none))]
/// pub async fn departed(ctx: &Ctx, #[body] departure: Departure) -> Result<Departed, ApiError> {
///     let found = Query::<Journey>::new().filter(Journey::code().eq(departure.journey));
///     let mut journey = ctx.db.first(&found).await?.ok_or(ApiError::NotFound)?;
///     journey.departed = true;
///     journey.update(&ctx.db, &[JourneyColumn::Departed]).await?;
///     Ok(Departed {
///         journey: journey.id,
///     })
/// }
///
/// # // from: examples/api/src/lib.rs#mount
/// fn timetable() -> Api {
///     Api::new("timetable")
///         .resource::<journeys::JourneyResource>()
///         .resource::<journeys::BoardResource>()
///         .resource::<reservations::ReservationResource>()
///         .view::<dashboard::Dashboard>()
///         .endpoint(signals::departed)
///         .endpoint(signals::other)
/// }
/// ```
///
/// The method and `path = "…"` are required, and one `rule(..)` at least;
/// `parameters(..)`, `options(..)`, `cached(..)` and `status = …` as a
/// view's and an action's. The function's arguments are an action's. It
/// becomes a unit struct of its name, which `Api::endpoint` takes; the
/// function is its associated function of the same name
/// (`departed::departed(..)`).
#[proc_macro_attribute]
pub fn endpoint(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = syn::parse_macro_input!(item as syn::ItemFn);
    view::endpoint(args.into(), item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A test of the application on PostgreSQL, given what it needs
/// (`zeste::testing::Test`): its database, the application, a client,
/// users, the mail and the jobs.
///
/// ```ignore
/// # // from: examples/api/tests/api.rs#test
/// #[zeste::test(app = api::app(), seed = "../seed.sql")]
/// async fn a_member_books_a_seat(t: Test) {
///     let alice = t.user("alice").await;
///     let client = t.client().as_user(&alice);
///     let seat = json!({ "journey": 1, "seat": 12 });
///     let booked = client.post("/reservations").json(&seat).await;
///     booked.assert_status(201);
///     // Booked already.
///     let again = client.post("/reservations").json(&seat).await;
///     again.assert_status(400);
/// }
/// ```
///
/// By default the test runs in a transaction rolled back at its end, on a
/// schema the test binary shares, migrated (and seeded) once (Django's
/// `TestCase`). `#[zeste::test(schema)]`: a schema of its own, migrated,
/// for what commits, runs concurrently or spawns tasks that write
/// (Django's `TransactionTestCase`).
///
/// - `app = expr`: the application (by default `<app crate>::app()`, the
///   crate `[workspace.metadata.zeste] app` names, else the package's);
/// - `seed = "file.sql"`: run once on the shared schema (each time on a
///   schema of the test's own), the path from the test's file;
/// - `sql = "file.sql"` (several): run before the test, in its
///   transaction.
///
/// Without `ZESTE_TEST_DATABASE_URL` the test fails; with
/// `ZESTE_TEST_SKIP_DATABASE=1` it passes without running. Needs zeste's
/// feature `testing`.
#[proc_macro_attribute]
pub fn test(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = syn::parse_macro_input!(item as syn::ItemFn);
    test::expand(args.into(), item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Declares the actions of a resource or a view, on its `impl` block.
///
/// ```ignore
/// # // from: examples/api/src/reservations/views.rs#actions
/// #[actions]
/// impl ReservationResource {
///     /// How many seats of a journey are booked, `GET /reservations/booked/3`.
///     #[action(GET, path = "booked/{journey}")]
///     pub async fn booked(ctx: &Ctx, #[path] journey: JourneyId) -> Result<i64, ApiError> {
///         let booked = Query::<Reservation>::new()
///             .filter(Reservation::journey_id().eq(journey))
///             .filter(Reservation::status().eq(Status::Booked));
///         Ok(ctx.db.count(&booked).await?)
///     }
///
///     /// Cancels a reservation: its seat is free again.
///     #[action(POST, throttle(user = "5/minute"))]
///     pub async fn cancel(
///         ctx: &Ctx,
///         mode: ReservationMode,
///         mut reservation: Reservation,
///     ) -> Result<ReservationOut, ApiError> {
///         reservation.status = Status::Cancelled;
///         reservation
///             .update(&ctx.db, &[ReservationColumn::Status])
///             .await?;
///         let params = QueryParams::default();
///         resource::serialize_one::<ReservationResource>(ctx, mode, reservation, &params).await
///     }
/// }
/// ```
///
/// Each function marked `#[action(GET)]`, `POST`, `PUT`, `PATCH` or
/// `DELETE` becomes a route named after it (or `name = "…"`), and that
/// name is what the rules refer to. Its URL is its name, or `path = "…"`,
/// whose segments `{name}` are read by `#[path] name: T` arguments (a
/// segment that is not a `T` is a 404); on a view, `path = ""` is the
/// view's own path. Arguments are recognized by name (a leading `_` is
/// ignored): `ctx: &Ctx`, `mode`, `params: &QueryParams`; or by their
/// mark: `#[query]`, `#[path]`, `#[body]`. On a resource, one more
/// argument, of any name, is the object: the action is then served at
/// `/<path>/{id}/<its path>` and the object is read from the base query
/// of the request's mode; without it the route is `/<path>/<its path>`.
/// A view's action has no object. The function returns
/// `Result<T, ApiError>`, `T` serialized and described.
///
/// `#[action(GET, cached)]`: the cache keeps its answers and `ETags` tags
/// them, as a list's, stale on a write to the resource's tables, and to
/// those of the models `cached(Line, Station)` names (a view's names them
/// all). Only for a GET that reads nothing but the database through those
/// tables (not a clock, not another service): its author says so, nothing
/// is kept otherwise. On another method, a compile error.
///
/// A resource needs `#[resource(.., actions)]` to serve them.
///
/// `#[actions(set = Scans)] impl R`: a named set of `R`'s actions, in any
/// file of the crate; it writes the type `pub struct Scans;` in the
/// block's module, and `R` lists its sets, `#[resource(.., actions(Scans,
/// options::Options))]` (a view: `#[view(.., actions(..))]`). Two sets
/// that name one action, or answer one route, do not compile; nor do
/// sets and an anonymous `#[actions]` block on one host.
#[proc_macro_attribute]
pub fn actions(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = syn::parse_macro_input!(item as syn::ItemImpl);
    let set = match actions::parse_set(args.into()) {
        Ok(set) => set,
        Err(error) => {
            // The mistake, and the block as an anonymous one's names.
            let (error, quiet) = (
                error.into_compile_error(),
                actions::placeholder(&item, None),
            );
            return quote::quote!(#error #quiet).into();
        }
    };
    let quiet = actions::placeholder(&item, set.as_ref());
    actions::expand(item, set)
        .unwrap_or_else(|error| {
            // The mistake, and what the resource looks for in the block:
            // one error, not those that would follow from its absence.
            let error = error.into_compile_error();
            quote::quote!(#error #quiet)
        })
        .into()
}

/// An export serializer: the columns of a list exported as a spreadsheet,
/// written from the output it exports (`zeste::api::export`).
///
/// ```ignore
/// # // from: examples/api/src/stations/exports.rs#export
/// #[derive(Export)]
/// #[export(of = StationOut, sheet = "Stations", name = "default")]
/// pub struct StationXlsx {
///     #[column(label = "Name", width = 24.0)]
///     pub name: Column,
///     #[column(label = "Region", from = region_details.name)]
///     pub region: Column,
///     #[column(label = "Platforms", style = "count")]
///     pub platforms: Column,
///     #[column(label = "Position", with = position, needs(position))]
///     pub position: Column,
///     #[columns(with = flags, needs(flags))]
///     pub flags: Columns,
/// }
///
/// fn position(station: &StationOut) -> Option<String> {
///     let point = station.position.flatten()?;
///     Some(format!("{:.4}, {:.4}", point.lat, point.lng))
/// }
///
/// /// A column per flag the exported stations have.
/// fn flags(station: &StationOut) -> Vec<(String, String, Cell)> {
///     let flags = station.flags.iter().flatten();
///     flags
///         .map(|flag| (format!("flag_{flag}"), flag.clone(), Cell::from("x")))
///         .collect()
/// }
/// ```
///
/// A `from` column reads the answer's JSON by the output's names (the
/// field's own by default); `with` calls a function of the typed output,
/// its result `Into<Cell>`. A column whose `from` field or `needs` are not
/// selected by the request is left out; the names are checked against the
/// output at compile time.
#[proc_macro_derive(Export, attributes(export, column, columns))]
pub fn derive_export(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    export::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The values of a column as an enum, declared once with their labels:
/// Django's `models.TextChoices`.
///
/// ```ignore
/// # // from: examples/api/src/models/reservation.rs#choices
/// #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
/// pub enum Status {
///     #[default]
///     #[choice("booked", "Booked")]
///     Booked,
///     #[choice("cancelled", "Cancelled")]
///     Cancelled,
/// }
/// ```
///
/// From it: the column (`pub status: Status`, with
/// `#[column(max_length = 10)]`), read and written as its value; the JSON
/// sent and received; an input's choices, a filter's values; the OpenAPI
/// document, with the labels; and comparisons, `status().eq(Status::Booked)`.
/// `value()`, `label()` and `CHOICES` are the `TextChoices` trait's.
///
/// A label left out is the variant's name, spaced. Two choices of the same
/// value do not compile.
///
/// A table that holds values from before its choices says so with one
/// more variant, `#[choice(other)] Other(String)`: such a value is then
/// read into it, written back as it was and sent as it is. Without it, it
/// is an error when its row is read, that names it. A client can only
/// send a choice, either way.
#[proc_macro_derive(TextChoices, attributes(choice))]
pub fn derive_text_choices(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    choices::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The values of a column of a PostgreSQL enumerated type (`CREATE TYPE
/// record_status AS ENUM ('OK', 'KO')`), declared once with their labels.
///
/// ```ignore
/// # // from: examples/queries/src/models/station.rs#enum-type
/// /// The state of a record.
/// #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, EnumType)]
/// #[enum_type(name = "record_status")] // optional: the enum's name in snake case
/// pub enum RecordStatus {
///     #[default]
///     #[choice("OK", "Active")]
///     Ok,
///     #[choice("KO", "Inactive")]
///     Ko,
/// }
/// ```
///
/// Everything an enum of choices (`TextChoices`) gives, but the column
/// (`pub status: RecordStatus`, no attribute; `Vec<RecordStatus>` an array)
/// is of the enumerated type, which the domain's migrations create and
/// change. A variant without `#[choice(..)]` has its name in snake case as
/// value (`InProgress`: `"in_progress"`), and as label its name spaced.
/// No variant keeps other values: the database refuses them. Its values
/// sort in their order of declaration.
#[proc_macro_derive(EnumType, attributes(enum_type, choice))]
pub fn derive_enum_type(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    enum_type::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Permission levels of objects, each bringing others: what a level brings
/// and what grants it, written once.
///
/// ```ignore
/// # // from: examples/queries/src/models/article.rs#levels
/// /// What a user may do with an article: `Edit` brings `Review` and
/// /// `Translate`, side by side, and each of them `Read`.
/// #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
/// #[levels(implies(Edit => [Review, Translate], Review => [Read], Translate => [Read]))]
/// pub enum Access {
///     Edit,
///     Review,
///     Translate,
///     Read,
/// }
/// ```
///
/// `#[levels(chain)]` says each level brings the ones after it. What each
/// brings is closed when the code compiles; a cycle, or a name that is no
/// level, does not compile. The enum is also an enum of choices (do not
/// derive `TextChoices` besides): a column of grants holds it as text,
/// each variant its name in capitals unless `#[choice("value", "Label")]`
/// says another. Its `Default` is its last level (a model read in part
/// holds it). `zeste::query::Levels` and `LevelSet` read it.
#[proc_macro_derive(Levels, attributes(levels, choice))]
pub fn derive_levels(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    levels::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A model's translated fields: each field marked `#[i18n]` becomes one
/// column per language of `[workspace.metadata.zeste] languages` (the
/// master's of the declared type, the others `Option<String>`), its other
/// attributes copied to each. Above the model's derives.
///
/// ```ignore
/// # // from: examples/site/src/models/article.rs#i18n
/// /// An article: its title, its address and its text in each language.
/// #[zeste::i18n]
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "library_article")]
/// pub struct Article {
///     pub id: ArticleId,
///     #[i18n]
///     #[column(max_length = 200)]
///     pub title: String, // title_fr: String, title_en: Option<String>, …
///     #[i18n]
///     #[column(max_length = 200, unique)]
///     pub slug: String,
///     #[i18n]
///     pub body: String,
///     #[column(db_default = "now()")]
///     pub published: Timestamp,
///     /// The tables of its text, by number: one grid for every language.
///     #[column(default = Json::default(), db_default = "'{}'::jsonb")]
///     pub tables: Json<BTreeMap<String, Table<Lang>>>,
/// }
///
/// # // from: examples/site/src/home.rs#title
/// // The title in the page's language, else in French.
/// let title = article.title(lang).to_owned();
///
/// # // from: examples/site/src/articles/mod.rs#by-slug
/// // The slug in that language, else in French: COALESCE(slug_en, slug_fr).
/// let query = Query::<Article>::new().filter(Article::i18n().slug(lang).eq(slug));
/// ```
#[proc_macro_attribute]
pub fn i18n(args: TokenStream, item: TokenStream) -> TokenStream {
    if let Err(error) = i18n::featured(proc_macro2::Span::call_site()) {
        return error.into_compile_error().into();
    }
    i18n::attribute(args.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The application's languages, for its translated fields (`#[i18n]`):
/// an enum whose variants are the codes of `[workspace.metadata.zeste]
/// languages` in the workspace's `Cargo.toml`, in that order, the master
/// first (`pt_br` is `PtBr`).
///
/// ```ignore
/// # // from: examples/site/src/lang.rs#lang
/// /// The languages of the site, as the workspace's `Cargo.toml` lists them
/// /// (`[workspace.metadata.zeste] languages = ["fr", "en", "es"]`): French,
/// /// the first, is the master.
/// #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
/// pub enum Lang {
///     Fr,
///     En,
///     Es,
/// }
/// ```
///
/// Implements `zeste::i18n::Language`, `Display` and `FromStr` (the
/// codes), serde as the codes. A variant missing, added or out of order
/// does not compile: adding `"es"` to the list breaks the build until the
/// enum (and every `match` on it) has it.
#[proc_macro_derive(Languages)]
pub fn derive_languages(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    if let Err(error) = i18n::featured(input.ident.span()) {
        return error.into_compile_error().into();
    }
    languages::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Makes a struct an input: what a client may send to create or change an
/// object, and how each value is checked (the write side of DRF's
/// `ModelSerializer`).
///
/// ```ignore
/// # // from: examples/api/src/stations/serializers.rs#input
/// /// What can be written of a station.
/// #[derive(Debug, Input)]
/// #[input(model = Station, unique(code))]
/// pub struct StationIn {
///     #[input(max_length = 8, validate = upper_case)]
///     pub code: Option<String>,
///     #[input(max_length = 200)]
///     pub name: Option<String>,
///     #[input(max_length = 100)]
///     pub city: Option<String>,
///     #[input(choices("open", "closed"), default = "open")]
///     pub status: Option<String>,
///     #[input(min = 0, max = 50, default = 0)]
///     pub platforms: Option<i32>,
///     pub opened: Option<Option<Date>>,
///     #[input(name = "region", fk)]
///     pub region_id: Option<RegionId>,
/// }
///
/// fn upper_case(code: &str) -> Result<(), String> {
///     match code.chars().any(char::is_lowercase) {
///         true => Err("Use upper case.".to_owned()),
///         false => Ok(()),
///     }
/// }
/// ```
///
/// Every field is an `Option`: `None` when the body does not send it (a
/// `PATCH` leaves it as it is, a `POST` or `PUT` refuses it as required
/// unless it has a `default` or is `optional`); a nullable column is an
/// `Option<Option<T>>`. The field writes the model's column of its name
/// (`column = …` for another), and its errors are DRF's.
///
/// `#[input(..)]` on a field: `name = "…"`, `column = …`, `description =
/// "…"`; the checks `max_length`, `min`, `max`, `choices("a", "b")`,
/// `allow_blank`, `keep_spaces`, `normalize = f`, `validate = f`; `default
/// = …`, `optional`; `fk` (or `fk = Model`): the key of an existing row
/// (`fk = false`: not checked, as without it); `m2m = LINK`: the keys of a many-to-many relation's targets; `folder =
/// "…"` for an upload; `skip`: read and checked, not written. On the
/// struct: `model = M` (required), `unique(a, b)` (repeatable), `validate =
/// f` (a check across fields). The book's chapter "Inputs" has each key.
#[proc_macro_derive(Input, attributes(input))]
pub fn derive_input(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    input::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The key of a table, named where its model cannot be seen (a model of a
/// crate above): `zeste::table_key!("accounts_user")`, or with its raw
/// type, `zeste::table_key!("network_note", Uuid)` (an `i64` by default; the
/// type must be in scope). It is the very type of the model's key alias
/// (`UserId`), in every crate: both are `Id<TableKey<HASH, Raw>>`, `HASH`
/// the table's name hashed.
///
/// ```ignore
/// # // from: examples/api/src/models/station.rs#table-key
/// #[fk(table = "auth_user", on_delete = set_null)]
/// pub manager_id: Option<zeste::table_key!("auth_user")>,
/// ```
///
/// `zeste check` reports a name that is no model's table, or another table
/// than the key's `#[fk(table = …)]`.
#[proc_macro]
pub fn table_key(input: TokenStream) -> TokenStream {
    struct Args(syn::LitStr, Option<syn::Type>);
    impl syn::parse::Parse for Args {
        fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
            let table = input.parse()?;
            let raw = match input.parse::<Option<syn::Token![,]>>()? {
                Some(_) => Some(input.parse()?),
                None => None,
            };
            Ok(Args(table, raw))
        }
    }
    let Args(table, raw) = syn::parse_macro_input!(input as Args);
    let raw = raw.map_or_else(|| quote::quote!(i64), |r| quote::quote!(#r));
    let tag = util::table_key_type(&table.value(), &raw);
    quote::quote!(::zeste::db::Id<#tag>).into()
}

/// Fields written once, to include in several structs: the columns every
/// model of a family has, the filters every filterset on a location has,
/// the output fields that go with them.
///
/// ```ignore
/// # // from: examples/api/src/models/mod.rs#field-group
/// zeste::field_group! {
///     tracked {
///         #[column(db_default = "now()")]
///         pub created: jiff::Timestamp,
///         #[column(max_length = 30, db_default = "'{}'")]
///         pub flags: Vec<String>,
///     }
/// }
///
/// # // from: examples/api/src/models/train.rs#with-fields
/// /// A train: an engine and the wagons it pulls.
/// #[zeste::with_fields(tracked)]
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "railway_train")]
/// #[reverse(name = wagons, model = Wagon, fk = "train_id")]
/// pub struct Train {
///     pub id: TrainId,
///     #[column(max_length = 10, unique)]
///     pub number: String,
///     #[column(max_length = 10)]
///     pub kind: TrainKind,
///     /// The station it is kept at.
///     #[fk(Station, on_delete = restrict)]
///     pub station_id: StationId,
/// }
/// ```
///
/// The group is a macro of that name, visible in the crate: bring it into
/// scope with `use`, or name it by its path in `with_fields`. Written
/// `pub tracked { … }`, it is visible from other crates too. The fields
/// are added after the struct's own, with their attributes, before the
/// derives run: for a derive they are fields like the others.
///
/// A group can leave a name open, given by each struct that includes it:
///
/// ```ignore
/// # // from: examples/api/src/shared.rs#open-group
/// zeste::field_group! {
///     at_station {
///         /// Those of the stations of this city.
///         #[filter(path = Root::station().city())]
///         pub city: Option<String>,
///     }
/// }
///
/// # // from: examples/api/src/trains/views.rs#open-group
/// #[zeste::with_fields(at_station(Root = Train))]
/// #[derive(Debug, Default, FilterSet)]
/// #[filterset(model = Train)]
/// pub struct TrainFilters {
///     #[filter(path = Train::kind())]
///     pub kind: Option<TrainKind>,
/// }
/// ```
#[proc_macro]
pub fn field_group(input: TokenStream) -> TokenStream {
    mixin::field_group(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A function of the application's database, declared once with its
/// types: the typed function that calls it in a query, and beside it the
/// module of the same name whose `FUNCTION` a domain creates it from.
///
/// ```ignore
/// # // from: examples/queries/src/models/article.rs#sql-function
/// zeste::sql_function!(
///     /// The text without accents, in capitals, its blanks single.
///     pub normalize_text(Option<String>) -> String
/// );
///
/// # // from: examples/queries/src/searching.rs#sql-function
/// let query = Query::<Article>::new().filter(normalize_text(Article::name()).eq(key));
///
/// # // from: examples/queries/src/models/mod.rs#migrations
/// pub fn migrations() -> zeste::migrations::Domain {
///     zeste::migrations::domain!("railway", schema())
///         .extension("unaccent")
///         .extension("vector")
///         .function(
///             normalize_text::FUNCTION,
///             include_str!("../../sql/normalize_text.sql"),
///         )
/// }
/// ```
///
/// An argument `T` takes a value never null, `Option<T>` any. A result
/// `T` is null only when an argument is (a `STRICT` function); an
/// `Option<T>` result may always be.
#[proc_macro]
pub fn sql_function(input: TokenStream) -> TokenStream {
    sql_function::sql_function(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Includes field groups in a struct: see [`field_group!`]. Write it above
/// the derives, which must see the fields.
#[proc_macro_attribute]
pub fn with_fields(args: TokenStream, item: TokenStream) -> TokenStream {
    mixin::with_fields(args.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// What a field group's macro calls. Not for direct use.
#[doc(hidden)]
#[proc_macro]
pub fn splice(input: TokenStream) -> TokenStream {
    mixin::splice(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A serializer whose fields are generated from its model's columns, as
/// DRF's `fields = "__all__"`, `fields = [...]` and `exclude = [...]`:
/// the book, "Serializers", "Fields from the model".
///
/// ```ignore
/// # // from: examples/api/src/trains/views.rs#serializer
/// #[zeste::serializer(model = Train, fields = all, mandatory(id))]
/// pub struct TrainOut {
///     #[nested(key = station_id, on_request)]
///     pub station_details: Option<crate::stations::StationBrief>,
/// }
/// ```
///
/// - `fields = all`, `fields(a, b)`, `exclude(a, b)` (with `all`): the
///   columns, by their names as sent (a key by its relation's,
///   `producer`); none of them: only the fields written;
/// - `mandatory(a, b)`: those fields always sent;
/// - `keys = columns`: keys sent under the column's name (`producer_id`);
/// - `alias(..)`, `prefix(..)`, `skip_nulls`, `parameters(..)`: the
///   derive's.
///
/// A field written with a column's name replaces the generated one, its
/// keys added to the model's; its type may be `_`, the model's. It writes
/// `#[derive(Debug, Clone, Serializer)]` and the `#[serializer(..)]` the
/// derive reads: other derives go below it.
#[proc_macro_attribute]
pub fn serializer(args: TokenStream, item: TokenStream) -> TokenStream {
    columns::attribute("serializer", args.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// An input whose fields are generated from its model's columns, with
/// what the model says of them: the book, "Inputs", "What the model
/// gives". Writes `#[derive(Debug, Input)]` and its `#[input(..)]`.
///
/// ```ignore
/// # // from: examples/api/src/trains/views.rs#input
/// #[zeste::input(model = Train, fields = all, exclude(created, flags))]
/// pub struct TrainIn {
///     #[input(normalize = str::to_uppercase)]
///     pub number: _,
/// }
/// ```
///
/// - `fields = all`, `fields(a, b)`, `exclude(a, b)`, `keys = columns`: as
///   `#[zeste::serializer]`'s; the columns an input may write (not the
///   key, unless the model gives it, not a generated column);
/// - `fk = false`: no key field is checked by the input (the database's
///   foreign key still refuses a missing row); a field says `fk` to check
///   its own;
/// - `validate = function`, `unique(a, b)`: the derive's.
///
/// Each field takes the column's type, `max_length`, `allow_blank`
/// (nullable text, or an empty default), a key's relation name and `fk`,
/// `optional` for a `db_default`, the model's Rust `default`; the struct
/// takes the model's unique sets. A field written with a column's name
/// adds its keys to these (`allow_blank = false`, `fk = false` turn those
/// off); its type may be `_`.
#[proc_macro_attribute]
pub fn input(args: TokenStream, item: TokenStream) -> TokenStream {
    columns::attribute("input", args.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// What a model's macro calls with its columns. Not for direct use.
#[doc(hidden)]
#[proc_macro]
pub fn with_columns(input: TokenStream) -> TokenStream {
    columns::with_columns(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[cfg(test)]
mod tests;

/// A text in the language `lang` says, from the crate's catalogues
/// (`locale/<code>.po`) read when the crate compiles: zeste's feature
/// `translate`, re-exported as `zeste::translate::tr` (whose
/// documentation has the forms and what is checked).
#[cfg(feature = "translate")]
#[proc_macro]
pub fn tr(input: TokenStream) -> TokenStream {
    translate::tr(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// An enum of messages (a variant each) or a struct (one message), each
/// said by `#[msg("text")]` (`plural = "…"`, `count = field`, `ctx =
/// "…"`, or `id = "a.b"`), its fields the values: `text(lang)` gives it in
/// a language, checked as `tr!` is. Re-exported as
/// `zeste::translate::Translate`.
#[cfg(feature = "translate")]
#[proc_macro_derive(Translate, attributes(msg))]
pub fn derive_translate(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    translate::derive_translate(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A struct that says its language, for `tr!(self, ..)`: the field marked
/// `#[language]`, else `lang`, else `page`. Re-exported as
/// `zeste::translate::HasLanguage`.
#[cfg(feature = "translate")]
#[proc_macro_derive(HasLanguage, attributes(language))]
pub fn derive_has_language(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    translate::derive_has_language(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// A library's list of its texts, `locale/<crate>.pot`, as the static it
/// registers with the application (`Application::catalogue`), and a test
/// that the list is its code's texts (`cargo test` fails on a text lost
/// or added without `zeste messages`): `catalogue!(pub static CATALOGUE);`.
/// Re-exported as `zeste::translate::catalogue`.
#[cfg(feature = "translate")]
#[proc_macro]
pub fn catalogue(input: TokenStream) -> TokenStream {
    let item = syn::parse_macro_input!(input as translate::CatalogueItem);
    translate::catalogue(item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// An application's translations of its libraries, each
/// `locale/<library>/<code>.po` of the calling crate, read and checked
/// when it compiles: `app.translations(zeste::translate::libraries!())`.
/// Re-exported as `zeste::translate::libraries`.
#[cfg(feature = "translate")]
#[proc_macro]
pub fn libraries(input: TokenStream) -> TokenStream {
    let _ = input;
    translate::libraries()
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// An askama template beside the Rust file that names it:
/// `#[zeste::template("list.html")]` on a struct (or an enum) finds
/// `list.html` in the same folder, refuses a file that is not there, and
/// writes `#[derive(askama::Template)]` with the file's path and the other
/// options given (`block = "rows"`). `{% extends %}` and `{% include %}`
/// look beside the template first, then in `templates/`. Re-exported as
/// `zeste::template` and `zeste::pages::template` (feature `pages`).
#[proc_macro_attribute]
pub fn template(args: TokenStream, item: TokenStream) -> TokenStream {
    let args = syn::parse_macro_input!(args as template::Args);
    let call = proc_macro::Span::call_site();
    let named = call.file();
    let folder = template::place::Folder::of(call.local_file(), &named);
    if folder.is_none() && !named.is_empty() {
        // The compiler names a file that cannot be found: said, never
        // guessed (an editor's server names none: `expand`'s fallback).
        let said = format!("`#[zeste::template]` cannot find the file it is in ({named})");
        return syn::Error::new(proc_macro2::Span::call_site(), said)
            .into_compile_error()
            .into();
    }
    template::expand(args, item.into(), folder)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
