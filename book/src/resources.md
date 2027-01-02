# Resources

A *resource* serves one model over HTTP. It is what Django REST framework
calls a viewset, and most often a `ModelViewSet`: it answers the list of
objects, each object, the writes (create, update, delete) and the actions
you add to it.

In Django REST framework, a viewset is a class with attributes:
`queryset`, `serializer_class`, `filterset_class`, `search_fields`,
`ordering_fields`, `permission_classes`. A zeste resource says the same
things, but as attributes of a derive on an empty struct. The derive reads
them when the code compiles, so a mistake (a field that does not exist, a
rule that names an action the resource does not have) is a compile error,
not a 500 at the first request.

## A first resource

This is the trains resource of the sample application:

```rust
// sample/crates/fleet/fleet-api/src/trains/views.rs
use fleet_models::Train;
use zeste::Resource;

use super::filters::TrainFilters;
use super::serializers::{TrainIn, TrainOut};

/// Signed-in users read the trains; the staff writes them.
#[derive(Resource)]
#[resource(
    model = Train,
    path = "trains",
    out = TrainOut,
    filters = TrainFilters,
    input = TrainIn,
    delete,
    options(cache_ttl = 30, cache_by = "mode")
)]
#[rule(superuser)]
#[rule(staff)]
#[rule(authenticated, actions(list, retrieve))]
#[search(Train::name(), unaccent)]
#[search(Train::number(), starts_with)]
#[ordering(by(id, number, name), default("number"))]
pub struct TrainResource;
```

The struct has no fields and no methods: everything is in the attributes.
The keys of `#[resource(..)]` are:

- `model`: the model the resource serves (DRF's `queryset.model`).
- `path`: the URL prefix, as given to DRF's `router.register("trains", …)`.
- `out`: the [serializer](serializers.md), which says what an object looks
  like in an answer.
- `input`: the [input](inputs.md), which says what a client may write.
- `filters`: the [filterset](filters.md), which says what the list can be
  filtered on (django-filter's `FilterSet`).
- `delete`: the resource accepts `DELETE`, and answers an empty 204;
  `delete(answer = Consequences)` when its `deleting` hook answers a body
  ([Deleting](inputs.md#deleting)), which the OpenAPI document then
  describes.
- `without(..)`: operations it does not answer, though it could
  ([below](#which-routes-exist)).
- `options(..)`: settings read by [plugins](plugins.md#options-on-a-resource),
  here the cache.

The other attributes are `#[rule]`, which says who may do what
([Permissions](permissions.md)), and `#[search]` and `#[ordering]`, which
are DRF's `search_fields`, `ordering_fields` and `ordering`
([Filters](filters.md)).

> **Coming from Django:** there is no `Meta.ordering` on the model. The
> resource says its default ordering with `#[ordering(.., default("number"))]`.

### What it serves

That one struct serves six routes:

| Request | Action | Answer |
| --- | --- | --- |
| `GET /trains` | `list` | a page of trains, filtered, searched and ordered |
| `GET /trains/{id}` | `retrieve` | one train |
| `POST /trains` | `create` | the new train, with status 201 |
| `PUT /trains/{id}` | `update` | the train after the change |
| `PATCH /trains/{id}` | `partial_update` | the train after the change |
| `DELETE /trains/{id}` | `destroy` | an empty 204 |

The *action* names in the second column are the ones DRF uses. Rules name
them: `#[rule(authenticated, actions(list, retrieve))]` lets every
signed-in user read the trains, and nothing more.

A list answer is a page. It always has the same three keys:

```text
GET /trains?page_size=2
Authorization: Bearer alice-token
```

```json
{
  "parameters": {"page": "page", "pagesize": "page_size"},
  "nav": {"size": 2, "page": 1, "next": 2, "prev": null, "count": 3, "pages": 2},
  "results": [
    {"id": 2, "number": "FRET42", "name": "Armor Fret", "kind": "freight", "status": "active", "depot": 2},
    {"id": 3, "number": "TER77", "name": "Cornouaille", "kind": "passenger", "status": "maintenance", "depot": 3}
  ]
}
```

- `parameters` gives the names of the paging parameters, so a client does
  not have to hard-code them.
- `nav` says where the page is: its size, its number, the next and
  previous page numbers (`null` when there is none), the number of rows
  that match the request, and the number of pages.
- `results` holds the objects, as the serializer writes them.

[Pagination](pagination.md) explains `page` and `page_size`, and the
two other modes (limit and offset, a cursor). A retrieve answers one object, without the envelope:

```text
GET /trains/1
```

```json
{"id": 1, "number": "TGV8601", "name": "Atlantique", "kind": "passenger", "status": "active", "depot": 1}
```

### Which routes exist

A resource only serves what it has the pieces for:

- Without `input`, the resource is read-only, like DRF's
  `ReadOnlyModelViewSet`. `POST`, `PUT` and `PATCH` answer 405.
- Without `delete`, `DELETE` answers 405.
- `without(..)` takes away any of the six operations, by the names the
  rules use: `list`, `retrieve`, `create`, `update` (`PUT`),
  `partial_update` (`PATCH`), `destroy`. A DRF view made of some of the
  mixins only is a resource without the others:

  ```rust
  // UpdateModelMixin, RetrieveModelMixin, ListModelMixin: no create.
  #[resource(model = Area, path = "areas", out = AreaOut, input = AreaIn, without(create))]
  ```

  The rules are asked first, as DRF checks the permissions before it
  answers 405. A caller a rule admits (a rule without `actions(..)`
  covers every operation) gets a 405, with an [`Allow`](api:zeste::api::Allow) header naming the
  methods its path has. The others get the rules' 401 or 403. The
  [OpenAPI document](openapi.md) leaves the operation out.

  These do not compile: a name that is not one of the six; an operation
  the resource could not have anyway (`without(destroy)` without
  `delete`, `without(create)` without `input`); an input no operation
  uses any more; a rule naming an operation taken away.
- With `actions`, the resource also serves the
  [actions](actions.md) written in its `#[actions]` block, as DRF's
  `@action` methods.

A rule can only name actions the resource has. A typo in
`actions(list, retreive)` does not compile.

### An object by another field than its key {#lookup}

`/articles/talc` rather than `/articles/12`: `lookup = slug` names the
field the URLs name an object by, as DRF's `lookup_field`:

```rust
// crates/zeste/tests/lookup.rs
#[resource(model = Article, path = "articles", out = ArticleOut, input = ArticleIn,
           delete, actions, lookup = slug)]
```

```text
GET    /articles/talc          the article whose slug is talc
PATCH  /articles/talc
DELETE /articles/talc
GET    /articles/talc/shout    an object action, given the article
GET    /articles/12            404: the key is no longer the URL's
```

- **A text field** (a slug, a code): another type does not compile
  ("`lookup = ..` names a text field (a slug, a code): this one is
  `i32`").
- **Unique**: `zeste check` refuses a column that is not
  (`#[column(unique)]`, or a `#[unique(on(slug))]`): two objects could
  share a URL.
- A write that changes the slug answers the object at its new URL; the
  old one is a 404 (a [redirect](pages/assets.md#redirects) is the
  pages').
- The OpenAPI document's `{id}` is a text, "The object's `slug`".
- An object action's `id` (`ActionInput::id`) is still the key; its
  object is the one the URL names.
- The children of a [nested route](nested-routes.md) name their parent
  by its key.

A resource may also be served under its parent's objects,
`/trains/{train}/wagons`, beside its own routes or instead of them:
`nested(under = TrainResource, by = train_id)`, with zeste's feature
`nested-routes` ([Nested routes](nested-routes.md)).

## Putting the resources together {#mounting}

A resource is not tied to a web framework. The same resource is served by
actix-web or by axum.

Resources are grouped by *domain*: a part of the application with its own
models and its own API crate (see [Organising an application](crates.md)).
The API crate of a domain lists each of its resources once, in a function
that depends on neither framework:

```rust
// sample/crates/fleet/fleet-api/src/lib.rs
pub mod trains;

/// The API of this domain: its resources, mounted by the application.
pub fn api() -> zeste::api::Api {
    zeste::api::Api::new("fleet").resource::<trains::TrainResource>()
}
```

This list is the equivalent of the DRF router and its `register()` calls.
The application then gathers every domain's `api()` in one value,
`app()` (see [The command line](cli.md#the-application-described-once)).
When you add a resource with `zeste add resource`, the tool adds it to this
chain for you ([Starting a project](starting.md)).

To serve the application, you give it an [`AppState`](api:zeste::api::AppState). The state holds the
database, the way users sign in, and the tables of the application. Then
you mount the routes in the framework you use:

```rust
let app = sample::app();

// axum
let router = app.router(app.state(db));

// actix-web
App::new()
    .app_data(web::Data::new(app.state(db)))
    .configure(|cfg| app.configure(cfg))
```

Most applications do not write this code: `zeste serve` does it (see
[The command line](cli.md#serving)).

A single resource can still be mounted alone, for a test or a small
service: `zeste::api::axum::router::<R>()` for axum, and
`zeste::api::actix::scope::<R>()` for actix-web.

## Trailing slashes {#trailing-slashes}

zeste writes every path without a trailing slash: `/trains`,
`/trains/{id}`, `/trains/{id}/delay`. That is DRF's
`trailing_slash=False`. A client that calls `/trains/` gets a 404.

DRF's routers write the other form by default (`/trains/`), so a client
written for an existing DRF API may expect it. One setting of the
application chooses the form, with
[`TrailingSlash`](api:zeste::api::TrailingSlash), and a domain may
override it, as one DRF router can differ from another:

```rust
// crates/zeste/tests/trailing_slash.rs
use zeste::api::{Api, TrailingSlash};

Application::new("Slashes", "1")
    .trailing_slash(TrailingSlash::Always)       // /stations/, /stations/{id}/
    .api(
        Api::new("network")
            .resource::<StationResource>()
            .view::<Board>(),
    )
    .api(
        Api::new("legacy")
            .trailing_slash(TrailingSlash::Never)  // this domain keeps /legacy/stations
            .resource::<LegacyStations>(),
    )
    .endpoint(ping)
```

[`Application::trailing_slash`](api:zeste::Application::trailing_slash)
sets the form for every domain that does not say its own, and for the
views and endpoints of no domain.
[`Api::trailing_slash`](api:zeste::api::Api::trailing_slash) sets one
domain's. `TrailingSlash::Never` is the default, for an application and
for a project made by `zeste new`.

The setting covers every path zeste writes or reads: the list and the
objects of a resource, its [actions](actions.md), the
[views and endpoints](views.md) and their segments
(`/board/stations/{station}/`), the routes on axum and on actix-web, the
test client, the [OpenAPI document](openapi.md) and `zeste routes`. Under
`Always`, the application above serves:

```text
network
  /stations/                               GET POST
  /stations/{id}/                          GET PUT PATCH
  /stations/{id}/shout/                    GET
  /stations/count/                         GET
  /stations/by_name/{name}/                GET
  /board/                                  GET
  /board/stations/{station}/               GET
legacy
  /legacy/stations                         GET
  /legacy/stations/{id}                    GET
(the application)
  /ping/                                   POST
```

**The other form is a 404.** Under `Always`, `GET /stations` is not
found; under `Never`, `GET /stations/` is not found. zeste does not
redirect from one form to the other.

> **Coming from Django:** Django's `APPEND_SLASH` answers a `301` to the
> path with a slash added, and cannot do it for a `POST` without losing
> the body. zeste has no such redirect: a client calls the form the API
> says, the one its OpenAPI document shows.

The routes of the plugins follow the setting when a client of the API
calls them, and keep their path when something else reads them:

| Follow the setting | Keep their path |
| --- | --- |
| zeste-auth's `/auth/token`, `/auth/me`, every route below its prefix ([Signing in](signing-in.md#the-routes)) | `/openapi.json`, `/openapi/<domain>.json` (a file's name) |
| `/docs`, `/docs/<domain>` ([API documentation](docs.md#paths)) | `/metrics` ([Metrics](metrics.md)) |
| `/status` ([Health](health.md)) | `/ready`, the storage's files |

A plugin of your own says which with
[`Route::follows_trailing_slash`](api:zeste::api::Route::follows_trailing_slash)
([Plugins](plugins.md#route)).

[Nested routes](nested-routes.md) follow their domain's setting too:
`/stations/{station}/notes/` under `Always`.

The test client's typed calls build the form of the resource's domain:
`client.list::<StationResource>()` calls `/stations/` under `Always`. A
path written by hand (`client.get("/stations")`) is sent as it is
written, and gets what a real client would get: a 404 in the other form.

`zeste check` reports one path served in both forms, by two domains under
different settings, since a client would find one or the other:

```text
/stations/ (the resource `stations` (list)) and /stations (the resource `stations` (list)) are one path in two forms, with and without its trailing slash: a client finds one or the other; give their domains one trailing slash (Api::trailing_slash)
```

## Who is asking {#signing-in}

Before a resource runs, zeste finds out who sent the request. This part
belongs to the application: it implements the trait [`Authenticate`](api:zeste::api::Authenticate). The
trait reads the `Authorization` header and answers an [`Identity`](api:zeste::api::Identity), or no
identity for an anonymous request.

An `Identity` holds what the permission rules look at:

- `id`, the user's id;
- `is_superuser` and `is_staff`, as on Django's user;
- `groups`, the slugs of the user's groups;
- `data`, whatever else the application wants its resources to find
  there (read it back with `identity.data::<T>()`).

The sample application keeps a token in a column of its user table
(`accounts-ops`). A real application checks a signed token, for example
with [zeste-auth](signing-in.md).

A request without credentials is anonymous. A request with wrong
credentials is a 401, even on a resource that anonymous users may read:
a client that sends a bad token is told so, rather than silently treated
as anonymous. [Authentication](authentication.md) has the details.

## What a resource's code receives: the context {#the-context}

Everything a resource runs (a hook, an action, a loader of a serializer, a
mode's query) receives a [`Ctx`](api:zeste::api::Ctx), the *context* of the request. It is what
DRF gives you through `self.request`:

- `ctx.db` is the database the request works on. During a write, it is
  the write's transaction: what you do with it is kept or dropped with
  the write.
- `ctx.user` is the `Identity`, or `None` for an anonymous request.
- `ctx.parameters::<P>()` gives the request's
  [typed parameters](parameters.md) of type `P`.
- `zeste::action_is!(ctx, Resource, "list" | "create")` says whether one
  of these actions runs, the names checked when the code compiles. See
  [Permissions](permissions.md#a-query-that-depends-on-the-action).
  `ctx.action_unchecked()` gives the name as text, for code that works on
  any resource.
- `ctx.params` is the query string, read; `ctx.fields()` the names
  `fields=` asks for, as sent; `ctx.ordering()` the ordering asked for,
  before the resource resolves it.
- `ctx.upload(key)` is a file the request sent, once stored: what a
  behaviour reads its content from.
- `ctx.with_db(db)`, `ctx.with_params(params)` and
  `ctx.with_action(name)` give the same context on another database (a
  transaction an action opens: `ctx.with_db(tx.db().clone())`), with
  other parameters, or for another action.
- `ctx.database("stats")` and `ctx.primary()` give the other databases
  ([Databases](databases.md)).
- `ctx.tables()` gives every table of the application (used by
  [deletions](inputs.md#deleting)).
- `ctx.service::<T>()` gives a service a plugin shares, such as the
  mailer.

## What happens to a request {#a-request}

A request goes through the same steps for every resource. Here is a
list, `GET /stations`, from the client to the database and back; the
other operations differ in the middle (a body read, a row written):

```d2 title="A list request through zeste: each step, and the error it can answer"
shape: sequence_diagram
client: Client
adapter: "axum or actix-web"
zeste: "zeste: the request"
resource: "the resource: list"
db: PostgreSQL

client -> adapter: "GET /stations?fields=code,name&region=3"
adapter -> zeste: "the route: its resource, its operation"
zeste -> zeste: "authenticates: Authorization → ctx.user, or 401"
zeste -> resource: "through the hooks around it (metrics, cache)"
resource -> resource: "the rules: a mode, or 401, 403"
resource -> resource: "?fields=, the filters, the search: read, or 400"
resource -> resource: "the mode's query, filtered, searched, ordered"
resource -> db: "SELECT count(*)"
resource -> db: "SELECT the columns the fields read, LIMIT, OFFSET"
db -> resource: "the rows"
resource -> resource: "the serializer: its fields; the nested ones, one query per page"
resource -> zeste: "the page, or an ApiError"
zeste -> adapter: "200 {nav, results}, or the error's status and detail"
adapter -> client: "the answer"
```

Everything the request can get wrong is checked before the first query:
the [rules](permissions.md) choose the mode, then the fields asked for,
the [filters and the search](filters.md) are read. The mode's query is
the one its scope gives; the filters, the search and the
[ordering](filters.md#ordering) are added to it, and the page is cut from it. The
[serializer](serializers.md) reads only the columns its fields need. A
step that fails stops there, and its error is the answer
([below](#errors)); a panic is a `500` ([A panic is an
answer](contract.md#a-panic-is-an-answer)).

## When a request fails {#errors}

A request that fails gets one of these statuses:

| Status | When |
| --- | --- |
| 400 | a body or a query parameter that is not valid; the answer says what is wrong, field by field |
| 401 | no credentials where they are needed, or wrong credentials |
| 403 | the user is signed in, and no rule allows the action |
| 404 | no such object, or an object the user's [mode](permissions.md#modes) does not let them see |
| 405 | the resource does not do that (no `input`, no `delete`, `without(..)`), with an `Allow` header |
| 409 | a deletion refused because other rows still point to the object ([Inputs](inputs.md#deleting)) |

The body of an error is JSON. Most errors have a `detail` key, as in DRF:

```json
{"detail": "You do not have permission to perform this action."}
```

An invalid body is answered per field, with every error at once:

```json
{"number": ["An object with this value already exists."]}
```

A constraint that the database refuses (a uniqueness, a check, a foreign
key) is a 400 too, not a server error. Most of the time the input catches
it first and names the field ([Inputs](inputs.md)); when it does not, the
answer names the constraint:

```json
{"detail": "These values are not allowed (fleet_wagon_capacity_check)."}
```

Only a fault of the server is a 500. Its cause is logged, and never sent
to the client.

## Reference

### `#[resource(..)]`

| Key | Meaning | DRF |
| --- | --- | --- |
| `model = M` | the model served (required) | `queryset` |
| `path = "…"` | the URL prefix (required) | `router.register(prefix, …)` |
| `out = S` | the [serializer](serializers.md) (required) | `serializer_class`, read side |
| `input = I` | the [input](inputs.md); without it the resource is read-only | `serializer_class`, write side |
| `filters = F` | the [filterset](filters.md) | `filterset_class` |
| `lookup = field` | the field its URLs name an object by, a unique text ([Lookup](#lookup)) | `lookup_field` |
| `delete`, `delete(answer = T)` | `DELETE` is accepted; it answers `T` (its hook gives it), an empty 204 without | `DestroyModelMixin` |
| `without(..)` | operations it does not answer: `list`, `retrieve`, `create`, `update`, `partial_update`, `destroy` ([Which routes exist](#which-routes-exist)) | the mixins left out |
| `hooks` | you write `impl Writes for …` yourself, to [check or complete the writes](inputs.md#hooks) | `perform_create`, `perform_update`, `perform_destroy` |
| `touches(Model, …)` | the other resources its hooks write, by their models: `x-touches` on its `POST`, `PUT`, `PATCH`, `DELETE` ([What an action writes](actions.md#touches)) | says nothing |
| `answers(409, 422 = Type)` | what its hooks refuse a write with, for the document: listed on its `POST`, `PUT`, `PATCH`, `DELETE` ([The statuses its writes refuse with](inputs.md#answers)) | |
| `hooks_write(a, b)` | the columns the `creating` hook writes, by their names as sent: a creation's [required columns](inputs.md#required-columns) | |
| `mode = T` | the type of the resource's [permission modes](permissions.md#modes) | `get_queryset` per user |
| `query = …` | the base query of a resource without modes: the rows it can see; if it mentions `user`, an anonymous request sees no row | `get_queryset` |
| `actions` | the resource serves the [actions](actions.md) of its `#[actions]` block | `@action` |
| `actions(A, b::B)` | the resource serves the actions of its named sets, `#[actions(set = A)]` blocks in any file ([Actions in several files](actions.md#action-sets)) | a viewset's mixins |
| `behaviours(..)` | what it shares with other resources: [tracking, flags, markdown, images](behaviours.md) | mixins |
| `exports(..)` | its [export](exports.md) formats (`xlsx`) | |
| `parameters(..)` | the [typed parameters](parameters.md) it reads, besides its filters' and its behaviours' | |
| `options(..)` | settings that [plugins](plugins.md#options-on-a-resource) read: `cache_ttl = 60`, `audit = "skip"`, a bare name for `true` | |
| `page_size = N` | the default page size, 100 if not given | `PAGE_SIZE` |
| `max_page_size = N` | the largest page a client may ask for, 50 000 if not given | `max_page_size` |
| `pagination = …`, `count = …` | the list's [pagination](pagination.md): `pages` (the default), `limit_offset`, `cursor`, or `none`, and how it counts | `pagination_class` |
| `max_rows = N` | with `pagination = none`, the most rows the list answers: more is a 400 ([No pagination](pagination.md#none)) | `pagination_class = None` |
| `walk = "300ms"` | how long a page may be looked for along the index of its order: past it, its rows are found first ([a filter that keeps few rows](pagination.md#walk)) | `None`: as long as it takes |
| `ignore_unknown_fields` | an unknown name in `fields`, `omit` or `include` is ignored instead of being a 400 | |
| `title = "…"`, `one = "…"` | its name for readers, and one of its objects with its article (`"Stations"`, `"a station"`): the OpenAPI tag's display name and the summaries ([Titles](openapi.md#titles)); made from the path and the model when not given | |
| `main` | when several resources serve the table: the one its keys name in the OpenAPI document ([Whose key it is](openapi.md#whose-key)) | `zeste check` warns of a table without one |

A resource needs at least one `#[rule(..)]`: without one, nobody could
call it, and the derive refuses to compile.

The doc comment of the struct becomes the resource's description in the
[OpenAPI](openapi.md) document.

### The other attributes

| Attribute | Chapter |
| --- | --- |
| `#[rule(who, actions(..), mode = ..)]` | [Permissions](permissions.md) |
| `#[mode(Value, query = .., hide(..))]` | [Permissions](permissions.md#modes) |
| `#[search(path, mode)]` | [Filters](filters.md#search) |
| `#[ordering(by(..), default(..), hidden(..))]` | [Filters](filters.md#ordering) |

### Errors

| Status | `ApiError` | Body |
| --- | --- | --- |
| 400 | [`BadRequest(message)`](api:zeste::api::ApiError::BadRequest) | `{"detail": message}` |
| 400 | [`Validation(errors)`](api:zeste::api::ApiError::Validation) | `{"field": ["message", …], …}` |
| 400 | [`ApiError::field(Field::Name, message)`](api:zeste::api::ApiError::field) | `{"name": ["message"]}`: a `Validation` on one field of the input ([Inputs](inputs.md#hooks)) |
| 409 | [`ApiError::referenced(&error)`](api:zeste::api::ApiError::referenced) | `{"detail": "This object cannot be deleted: … still refers to it.", "referenced_by": "…"}`: a deletion refused by a `restrict` relation ([Deleting](inputs.md#deleting)) |
| 401 | [`Unauthorized`](api:zeste::api::ApiError::Unauthorized) | `{"detail": "Authentication credentials were not provided or are invalid."}` |
| 403 | [`Forbidden`](api:zeste::api::ApiError::Forbidden) | `{"detail": "You do not have permission to perform this action."}` |
| 404 | [`NotFound`](api:zeste::api::ApiError::NotFound) | `{"detail": "Not found."}` |
| 503 | [`Database(Pool(..))`](api:zeste::api::ApiError::Database) | `{"detail": "Service unavailable."}`: no connection was free in time, or a statement passed its limit of time ([Limits](limits.md)) |
| 405 | [`MethodNotAllowed`](api:zeste::api::ApiError::MethodNotAllowed) | `{"detail": "Method not allowed."}` |
| 413 | | `{"detail": "Request body too large."}`: a body larger than `ZESTE_BODY_LIMIT` bytes (32 MiB by default) |
| any | [`Response(status, body)`](api:zeste::api::ApiError::Response) | a status and a body of your own |
| 500 | [`Database(..)`](api:zeste::api::ApiError::Database), [`Internal(..)`](api:zeste::api::ApiError::Internal) | `{"detail": "Internal server error."}`; the cause is logged |
