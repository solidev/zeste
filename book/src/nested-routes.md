# Nested routes: a resource under its parent

Some objects are best reached through the object they belong to: a
train's wagons at `/trains/{train}/wagons`, a station's notes at
`/stations/{station}/notes`. In Django REST framework, this is
`drf-nested-routers`: `NestedSimpleRouter(router, "trains",
lookup="train")` registers the wagons' viewset under the trains, and the
viewset reads `kwargs["train_pk"]` itself.

In zeste, the child resource says it, in one line of its attribute:

```rust
nested(under = TrainResource, by = train_id)
```

`under` is the parent resource, `by` the child's column that holds the
parent's key. zeste then does what DRF leaves to each viewset, and what a
viewset can forget:

- the list and every object are **filtered by the parent's key**: a wagon
  of another train is a 404 under this one;
- the parent is **read through its own resource**, its rules and its mode,
  for the user who asks: a train the user may not see, or that does not
  exist, is a 404 on every route below it;
- on a creation and a change, **the parent's key is the URL's**, whatever
  the body says of it.

A mistake in the declaration does not compile: a `by` that holds the key
of another table, a column that is no key, a form of the parent that does
not exist.

## Turning the feature on {#the-feature}

Nested routes are a feature of zeste, `nested-routes`. An application
that does not ask for it builds none of their code:

```toml
# Cargo.toml
zeste = { version = "…", features = ["nested-routes"] }
```

Without it, `nested(..)` (and `flat`) does not compile, and says which
feature to turn on:

```text
error: nested routes need zeste's feature `nested-routes`: `zeste = { version = "…", features = ["nested-routes"] }`
```

## A first nested resource

The railway's wagons are served under their train only:

```rust
// sample/crates/fleet/fleet-api/src/wagons.rs
{{#include ../../sample/crates/fleet/fleet-api/src/wagons.rs}}
```

The resource is mounted as any other, in its domain's API:

```rust
// sample/crates/fleet/fleet-api/src/lib.rs
zeste::api::Api::new("fleet")
    .title("The fleet")
    .resource::<trains::TrainResource>()
    .resource::<wagons::WagonResource>()
```

It serves the routes of a resource, under its parent's path and the
parent's key:

```text
{{#include ../queries-project/out/sample-routes-fleet.txt}}
```

The segment is named after the column without its `_id` (`train_id`
gives `{train}`), and reads the parent's key as the parent's own routes
do: a typed key, with its prefix when its model has one
(`/notes/note_0192…/replies`). A key that cannot be one of the parent's
is a 404.

```text
GET /trains/1/wagons?fields=id,position,kind
```

```json
{{#include ../queries-project/out/sample-nested-wagons.json}}
```

> **Coming from Django:** there is no router to nest. The parent is the
> resource named in `under`, mounted in the application in any domain;
> `zeste check` says when it is not ([below](#check)).

## What zeste checks on each request {#what-is-checked}

A request to a nested route goes through these steps, in this order:

1. **The resource's rules**, for the operation: a request no rule lets in
   is a 401 (anonymous) or a 403, as on the resource's own routes. They
   are asked first, so that they say nothing of the parents.
2. **Each parent**, the outermost first: it is read through its resource,
   as a `retrieve` of it would be (its rules for `retrieve`, its mode's
   query). A parent the user may not see, or that does not exist, is a
   404, whatever the route below it.
3. **The resource's own pipeline**: its mode, its query, its filters, its
   operation. Its query is restricted to the last parent's objects: an
   object of another parent is not found, and a list shows the parent's
   objects only.

The railway's wagons need a signed-in user; the stations and the notes
are anyone's. Station 3, Brest, is in Finistère (region 3), not in
Bretagne (region 2), and station 99 does not exist:

```text
{{#include ../queries-project/out/sample-nested-statuses.txt}}
```

The parent is read once per request, by one `SELECT count(*)` per level
on its key.

## Writing under a parent {#writes}

On a creation (`POST`) and a change (`PUT`, `PATCH`), the parent's key is
the URL's. The body need not send it; if it does (the key, `null`, or
another parent's key), it is ignored:

```text
POST /stations/3/notes?fields=station,text
{"text": "Windy platform", "station": 1}
```

```json
{{#include ../queries-project/out/sample-nested-note-created.json}}
```

(The answer's `id`, a new UUID, is left out here.)

- When the input has a field for the column (`#[input(name = "station",
  fk)] station_id`), the URL's key is that field's value, read and checked
  as any other (the key exists, the input's own checks).
- When it has none (the wagons' `WagonIn`), the URL's key is set on the
  insert, after the hooks.
- A `PATCH` that does not name the field leaves it as it is: the object is
  already the parent's.

The resource's [hooks](inputs.md#hooks) and behaviours run as on its own
routes. [`ctx.parents()`](api:zeste::api::Ctx::parents) tells them the
parents' keys (`[("station", "3")]`), as the URL has them.

## Keeping the resource's own routes, or not {#flat}

A nested resource keeps its own routes by default: the notes are served
at `/notes` and at `/stations/{station}/notes`. The developer chooses the
API's shape.

`flat = false` keeps the nested forms only. It is said on a nesting
(`nested(.., flat = false)`, as the wagons do) or on the resource
(`#[resource(.., flat = false)]`); either takes the resource's own routes
away, and the OpenAPI document leaves them out. `flat = false` on a
resource without `nested(..)` does not compile.

## Several parents {#several-parents}

`nested(..)` may be written several times: each is a *form* of the
resource, with its routes, its parent's filter and its parent's check.
Reservations under a journey and under a passenger:

```rust
// crates/zeste/tests/nested_routes.rs
#[derive(Resource)]
#[resource(model = Reservation, path = "reservations", out = ReservationOut,
           input = ReservationIn, pagination = cursor, page_size = 2,
           nested(under = JourneyResource, by = journey_id),
           nested(under = PassengerResource, by = passenger_id))]
#[rule(anyone)]
#[ordering(by(id, seat), default("id"))]
pub struct ReservationResource;
```

`/journeys/{journey}/reservations` and
`/passengers/{passenger}/reservations` are served, and `/reservations`.
A reservation of another passenger is a 404 under this one. A nullable
key (`passenger_id: Option<PassengerId>`) is a parent's key as well. Under
a passenger, a creation's journey comes from its body, its passenger from
the URL.

All the forms share the resource: its rules, its modes, its serializer,
its input.

## Forms under forms {#chains}

A route may go down several levels:
`/regions/{region}/stations/{station}/notes`. Each level's parent is
checked, inside the level above: a station of another region is a 404
under this region, and so is every note below it.

The levels are **named**, never guessed. A nesting may have a name, and a
resource goes under that form of its parent by naming it. The railway's
stations have a form for the regions:

```rust
// sample/crates/network/network-api/src/stations/views.rs
#[resource(
    model = Station,
    path = "stations",
    …
    // The stations of a region, `/regions/{region}/stations`: a form
    // named for the notes to go under it.
    nested(name = "in_region", under = crate::regions::RegionResource, by = region_id)
)]
pub struct StationResource;
```

The notes go under the stations, and under the stations of a region:

```rust
// sample/crates/network/network-api/src/keyed.rs
{{#include ../../sample/crates/network/network-api/src/keyed.rs:notes}}
```

`under = StationResource` is the station's own routes (`/stations/{id}`):
`/stations/{station}/notes`. `under = StationResource::in_region` is its
form `in_region`: `/regions/{region}/stations/{station}/notes`. No other
combination is made: a form exists because one `nested(..)` says it.

```text
GET /regions/3/stations?fields=id,code,name
```

```json
{{#include ../queries-project/out/sample-nested-region-stations.json}}
```

A form that does not exist does not compile:

```text
error[E0277]: `StationResource` has no nested form of the name `under = …` gives it
```

### The name of a form {#names}

A form is named by `name = "…"`, a Rust name. Without it, it is named by
its segments: `train` for `under = TrainResource, by = train_id`,
`in_region_station` for the notes under `StationResource::in_region`. Two
forms of one resource with one name do not compile.

The name is a constant of the resource, which the code names a form by:
`WagonResource::train`, `StationResource::in_region`,
`NoteResource::in_region_station` (the test client's calls take it,
[below](#testing)). It is in each operation's id in the OpenAPI document
(`notes_in_region_station_list`) and in `zeste routes`.

## Lists, actions and exports under a parent {#lists}

A list under a parent is the resource's list, on top of the parent's
filter: its [filters, search and ordering](filters.md), its
[pagination](pagination.md) (a cursor's pages included), its fields, its
[exports](exports.md) (`?format=csv` exports the parent's rows).

The resource's [actions](actions.md) are served under each form:
`/stations/{station}/notes/{id}/shout`, `/stations/{station}/notes/count`.
An object action is given an object of the parent. A list action sees the
parent's rows when it reads them as the list does, through
[`list_query`](api:zeste::api::resource::list_query) or
[`base_query`](api:zeste::api::resource::base_query). A query it writes
itself (`Query::<Station>::new()`) is not restricted: the railway's
`/regions/{region}/stations/count` counts every station, as
`/stations/count` does.

## Turning nested routes off {#switches}

Once the feature is on, nested routes are served unless something says
otherwise, at three places, as the [trailing slash](resources.md#trailing-slashes):

```rust
Application::new("Nested", "1")
    .nested_routes(false)                   // none, for the domains that do not say
    .api(
        Api::new("network")
            .nested_routes(true)            // this domain's are served
            .resource::<StationResource>()
            .resource::<NoteResource>(),
    )
```

- [`Application::nested_routes`](api:zeste::Application::nested_routes)
  for every domain that does not say its own;
- [`Api::nested_routes`](api:zeste::api::Api::nested_routes) for one;
- `ZESTE_NESTED_ROUTES=off` turns them all off, whatever the code says
  (`on`, or a variable set to nothing, leaves them as the code says;
  [Settings](settings.md)).

Off, the nested routes are not mounted, not in the OpenAPI document, not
in `zeste routes`; the resources' own routes are served. A resource that
keeps its nested forms only (`flat = false`) then has no route at all,
which `zeste check` reports.

## In the OpenAPI document {#openapi}

Each form's operations are the resource's, under their own paths: the
same schemas, the same rules (`x-allowed`), the resource's own tag. The
parents' segments come first among the parameters, typed as their keys
(a prefixed key with its pattern):

```json
{{#include ../queries-project/out/sample-openapi-nested.json}}
```

- The operation ids carry the form's name (`notes_station_list`,
  `notes_in_region_station_list`): each is unique.
- A creation's body does not require the parent's field: its schema is the
  input's, without it among the required fields (`NoteIn_in_station`).
- The document served to each user keeps a form's operations by the
  resource's rules, as its own ([OpenAPI](openapi.md)).

## Paths, routes, the cache and the hooks {#around}

- **The trailing slash** of the domain applies:
  `/stations/{station}/notes/` under `TrailingSlash::Always`.
- **`zeste routes`** lists the forms with the resources' routes:

  ```text
  {{#include ../queries-project/out/sample-routes-nested.txt}}
  ```

- **axum and actix-web** serve them beside the resources' own routes
  (`/stations/{id}` and `/stations/{station}/notes`), and so does zeste's
  own dispatcher, which the test client calls.
- **The cache** keeps an answer per form and per parent (the path's keys
  are in its key). A write to the resource makes every form's answers
  stale, and so does a write to a parent's table, which may change what
  the user sees ([Cache](cache.md)).
- **Throttling** counts a form's requests in its resource's budget
  ([Throttling](throttling.md)).
- **The hooks** around a call ([Plugins](plugins.md)) are told the
  parents: [`Call::parents`](api:zeste::api::Call::parents) gives each
  segment and its key, [`Call::form`](api:zeste::api::Call::form) the
  form's name. `Call::path` is the form's path
  (`stations/{station}/notes`), which the [audit log](audit.md) writes as
  its resource, beside the URL.

## In tests {#testing}

The test client's typed calls take a form and its parents' keys:

```rust
// crates/zeste/tests/nested_routes.rs
// One parent: its key, typed (another table's does not compile) or raw.
let notes = client.nested(NoteResource::station, StationId::new(1)).list().await;
// Two levels: a tuple, the outermost first.
let chain = client.nested(NoteResource::in_region_station, (1, 1));
assert_eq!(chain.path(), "/regions/1/stations/st_1/notes");
let created = chain.create(&json!({ "text": "calm" })).await;
let shout = chain.action("shout").on(created.id.unwrap()).send().await;
```

[`Client::nested`](api:zeste::testing::Client::nested) gives
[`NestedCalls`](api:zeste::testing::NestedCalls): `list`, `retrieve`,
`create`, `update`, `partial_update`, `destroy` and `action`, as the
client's own, under the parents. A key of another table does not
compile:

```text
error[E0277]: these are not the keys of this form's parents: one key per parent, the outermost first, each its parent's (typed or raw)
```

A form that is not mounted (nested routes off) fails the test with a
sentence. Paths written by hand (`client.get("/stations/st_1/notes")`)
are sent as written.

## What `zeste check` says {#check}

`zeste check` (and `zeste::testing::check`) reports, before the
application is served:

- a parent that is not mounted in the application, whose rules and query
  could not be read:

  ```text
  /stations/{station}/notes: its parent `StationResource` is not mounted in the application: mount it (`Api::resource::<StationResource>()`), whose rules and query say which of its objects a user may see
  ```

- a parent whose rules let nobody retrieve it, under which every route is
  a 404;
- two forms at one path (two resources of one path under one parent):

  ```text
  /stations/{station}/notes: two nested forms at one path, `notes` nested as `station` and `notes` nested as `station`: a client reaches one only; give one of them another path
  ```

- a resource that keeps its nested forms only while nested routes are
  off: none of its routes is served.

The compile errors are in [Compile errors](errors.md#nested-routes).

## Reference

### `nested(..)` in `#[resource]`

| Key | What it says |
| --- | --- |
| `under = ParentResource` | the parent, by its own routes: `/<parent path>/{segment}/<path>` |
| `under = ParentResource::form` | a form of the parent: its levels, then the parent |
| `by = column` | the child's column that holds the parent's key, typed as the parent model's key; it names the segment (`train_id`: `{train}`) |
| `name = "…"` | the form's name, a Rust name; its segments joined when not given |
| `flat = false` | the resource's own routes are not served |

`flat = false` may also be written in `#[resource]` itself. Each
`nested(..)` is a form; several may be written.

### The switches

| Where | What it does |
| --- | --- |
| [`Application::nested_routes(bool)`](api:zeste::Application::nested_routes) | on unless `false`, for the domains that do not say |
| [`Api::nested_routes(bool)`](api:zeste::api::Api::nested_routes) | one domain's, over the application's |
| [`Application::nests(&api)`](api:zeste::Application::nests) | whether a domain's nested forms are served |
| `ZESTE_NESTED_ROUTES=off` | none, whatever the code says |

### What the code reads

| Item | What it gives |
| --- | --- |
| [`Ctx::parents`](api:zeste::api::Ctx::parents), [`Ctx::form`](api:zeste::api::Ctx::form) | in a hook, an action, a mode's query: the parents' keys, the form |
| [`Call::parents`](api:zeste::api::Call::parents), [`Call::form`](api:zeste::api::Call::form) | the same, in a hook around a call |
| [`resource::base_query`](api:zeste::api::resource::base_query) | a resource's query in a mode, restricted to the parent on a nested route |
| [`Client::nested`](api:zeste::testing::Client::nested), [`NestedCalls`](api:zeste::testing::NestedCalls), [`ParentKeys`](api:zeste::testing::ParentKeys) | the test client's calls of a form |
| [`Api::nested`](api:zeste::api::Api::nested), [`Mounted::is_nested`](api:zeste::api::Mounted::is_nested) | the forms a domain mounts |

### What the derive writes

| Item | What it is |
| --- | --- |
| [`Form<R, K>`](api:zeste::api::nesting::Form) | a form, as a constant of the resource (`NoteResource::station`); `K` the parents' keys |
| [`Nesting<R>`](api:zeste::api::nesting::Nesting) | a form's parents, its column, its filter |
| [`Level`](api:zeste::api::nesting::Level) | one parent: its path, its segment, how it is checked |
| [`HasForm`](api:zeste::api::nesting::HasForm) | a resource's form by its name, for `under = R::form` |
| [`KeyTo`](api:zeste::api::nesting::KeyTo), [`KeyedBy`](api:zeste::api::nesting::KeyedBy) | what checks `by` against the parent model's key |
| [`ServeNested`](api:zeste::api::nesting::ServeNested) | a form behind [`Served`](api:zeste::api::serve::Served) |
| [`Resource::nestings`](api:zeste::api::Resource::nestings), [`Resource::FLAT`](api:zeste::api::Resource::FLAT) | the resource's forms, and whether its own routes are served |
