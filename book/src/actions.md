# Actions

A resource answers six standard operations: `list`, `retrieve`,
`create`, `update`, `partial_update` and `destroy`. Real APIs need more:
"cancel this reservation", "delay this journey", "how many stations are
there?". These are *actions*: routes of your own, mounted on the
resource. An endpoint that belongs to no model (a dashboard, a webhook)
has the same actions on a [view](views.md).

In Django REST framework, they are the methods of a `ViewSet` decorated
with `@action`. An action with `detail=True` works on one object
(`/journeys/{id}/delay`); one with `detail=False` works on the list
(`/stations/count`). zeste has the same two kinds, and says which one an
action is from its arguments.

## A first example

The sample's journeys have two actions: `rooms`, which reads, and
`delay`, which writes.

```rust
// sample/crates/timetable/timetable-api/src/journeys/views.rs
use zeste::api::{ApiError, Ctx, QueryParams, resource};
use zeste::{Resource, actions};

/// The body of `delay`.
#[derive(Debug, serde::Deserialize, zeste::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Delay {
    /// How many minutes later it leaves: 1 to 1440.
    pub minutes: i64,
}

#[derive(Resource)]
#[resource(model = Journey, path = "journeys", /* … */ actions)]
#[rule(superuser)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve, rooms))]
pub struct JourneyResource;

#[actions]
impl JourneyResource {
    /// What each wagon of the journey has left.
    #[action(GET)]
    pub async fn rooms(
        ctx: &Ctx,
        journey: Journey,
        #[query] kind: Option<String>,
        #[query(default = false)] free_only: bool,
    ) -> Result<Vec<Room>, ApiError> {
        let rooms = booking_ops::rooms(&ctx.db, &journey).await?;
        Ok(rooms
            .into_iter()
            .filter(|room| kind.as_ref().is_none_or(|kind| *kind == room.kind))
            .filter(|room| !free_only || room.free > 0)
            .collect())
    }

    /// Moves a journey that has not left by a number of minutes.
    #[action(POST)]
    pub async fn delay(
        ctx: &Ctx,
        journey: Journey,
        #[body] delay: Delay,
    ) -> Result<JourneyOut, ApiError> {
        …
        resource::serialize_one::<JourneyResource>(ctx, (), moved, &QueryParams::default()).await
    }
}
```

Three things make this work:

1. `actions` in `#[resource(..)]` tells the resource that it has
   actions.
2. `#[actions]` on an `impl` block of the resource struct collects the
   functions marked `#[action(..)]`.
3. Each action is an `async fn` with the HTTP method in its attribute.
   Its name is the function's name, and it is also the last part of its
   URL.

A resource whose actions are about several topics splits them into named
sets, a file each ([Actions in several files](#action-sets)).

Both actions take a `journey: Journey`, so they work on one object:

```text
GET /journeys/1/rooms?kind=sleeper
```

```json
[{"wagon": 3, "position": 3, "kind": "sleeper", "capacity": 2, "taken": 1, "free": 1}]
```

```text
POST /journeys/1/delay
{"minutes": 15}
```

The answer of `delay` is the journey as it is afterwards, exactly as
`GET /journeys/1` would send it.

## Choosing the method

An action is `GET`, `POST`, `PUT`, `PATCH` or `DELETE`.

Use `GET` for an action that changes nothing. Such an action may be
answered by a [replica](databases.md) of the database, and it may be
[kept by the cache](#kept-by-the-cache). Use another method for an
action that writes. An action always answers a body, a `DELETE`'s too.

## What an action writes besides its resource {#touches}

A screen that shows a list refreshes it when the list's resource was
written. An action that writes another resource says so with `touches`,
and the [OpenAPI document](openapi.md) names it, for the screens to read:

```rust
// crates/zeste/tests/touches.rs
{{#include ../../crates/zeste/tests/touches.rs:touches}}
```

```json
"x-touches": ["/bills"]
```

`touches` takes models, as `cached` does: the document gives the paths of
the resources that serve them, and `zeste check` refuses a model no
resource serves. `touches()` says the action writes its own resource
only. An [endpoint](views.md) has no resource: it names all it writes.
The hooks of a resource may write others too: `#[resource(..,
touches(Bill))]` says it of its creations, updates and deletions. On a
`GET`, `touches` does not compile.

The [tests' client](testing.md#touches) fails a request that wrote a
resource's table its `touches` does not name.

## What an action receives {#what-an-action-receives}

An action asks for what it needs through its arguments. zeste recognises
most of them by their name, and two by an attribute:

| Argument | What it is |
| --- | --- |
| `ctx: &Ctx` | The request's context: the database, the user, the typed parameters. |
| `mode: ReservationMode` | The user's [mode](permissions.md#modes), for a resource that has modes. |
| `params: &QueryParams` | The whole query string, to hand to `list_query` or `serialize_one`. |
| `#[query] name: T` | One parameter of the query string, read as `T`. Required. |
| `#[query] name: Option<T>` | The same, optional. |
| `#[query(default = …)] name: T` | The same, optional, with a default. |
| `#[body] name: T` | The JSON body, read as a type that derives `Deserialize` and `zeste::JsonSchema`. `Option<T>` when the body may be absent; [`zeste::api::AnyJson`] for any JSON. |
| `#[path] name: T` | A segment of the action's path, `{name}`, read as `T` ([Segments of the path](#segments)). |
| `#[parameters] name: P` | A struct of [typed parameters](parameters.md) (`#[derive(Parameters)]`), read with the action's: its errors are the request's 400, it is described with the action's parameters. The same as `ctx.parameters::<P>()`, written in the signature. |
| any other argument (`journey: Journey`) | The object. Its presence makes the action a *detail* action. |

### The object

When an action has an argument that is none of the above, zeste takes it
as the object: the action is then mounted under an id,
`/journeys/{id}/rooms`. The object is read in the user's mode, through
the same query as a retrieve. A user who cannot see the journey gets a
404, and the action does not run.

An action without such an argument is a *list* action, mounted on the
resource itself: `/stations/count`. An action has at most one object.

The names count, so a misspelt one is caught when the code compiles. A
`&Ctx` or a `&QueryParams` under another name is refused, with the name
to give it. A misspelt `mode` (`mod: ReservationMode`) is taken as the
object, and its type is then refused on that argument:
"`ReservationMode` is not this action's object".

A `#[query]` parameter cannot take a name zeste reads itself (`page`,
`page_size`, `ordering`, `search`, `fields`, `omit`, `include`, `format`,
`export`, `no_cache`, `nocache`, and `lang` with the feature `i18n`),
nor be read twice: give it another
with `#[query(name = "…")]`. On a [view](views.md#names), only `no_cache`,
`nocache` and `lang` are zeste's.

### Query parameters

A `#[query]` argument is read from the query string under its own name
(a leading `_` is dropped). `#[query(name = "…")]` reads another name.

A missing required parameter, or a value that is not of its type, is a
400 before the action runs. Every wrong parameter is reported in the
same answer:

```text
GET /journeys/1/rooms?free_only=perhaps
```

```json
{"free_only": ["Enter true or false."]}
```

The message follows the parameter's type, as a filter's does: "Enter a
number.", "Expected a date as YYYY-MM-DD.", "Enter true or false."…

An action can also read [typed parameters](parameters.md): a struct
whose `on(..)` names the action is read before the action runs, like
for a standard operation.

### The body

A `#[body]` argument is the JSON body, read into its type with serde. A
body that does not fit the type is a 400, said as an input's errors are
(`{"detail": "Expected a JSON object."}`, `{"address": ["This field is
required."]}`). With
`#[serde(deny_unknown_fields)]`, as on `Delay`, an unknown key is
refused too.

#### What its texts and numbers may be {#limits}

A field of the body says more than its type with `#[schema(..)]`:

```rust
// crates/zeste/tests/limits.rs
{{#include ../../crates/zeste/tests/limits.rs:body}}
```

The document says it (`maxLength`, `minimum`, `format`), and the body is
held to it as it is read: the action runs only on a body that fits. The
errors are an [input's](inputs.md), all in one answer, each at its place:

```json
{
  "email": ["Enter a valid email address."],
  "lines": {"1": {"label": ["Ensure this field has no more than 10 characters."]}}
}
```

| Option | The value |
| --- | --- |
| `max_length = N`, `min_length = N` | a text of at most, at least `N` characters |
| `min = N`, `max = N` | a number, its bounds included |
| `format = "email"` | a text that reads as an email address |
| `format = "uri"` | a text that is an `http://` or `https://` address, and no other (`javascript:…` in a link is a script) |
| `format = "money-cents"` | a whole number of cents: said for the screens, which show `1250` as `12.50`; not checked |

On an `Option`, they are the value's when there is one; on a list, each
item's. A limit on a type it does not fit, or a format that is not in
this table, does not compile.

The same type in a [JSON column](models/fields.md#json) is held to the same
limits when an input writes it, and `zeste dbcheck` reports the rows
written before. zeste checks nothing in an `untagged` enum, whose variant
serde does not tell, nor in a type whose `JsonSchema` is written by hand
without its [`check`](api:zeste::api::openapi::JsonSchema::check).

The `#[query]` arguments are described in the [OpenAPI](openapi.md)
document, as parameters, and the `#[body]` as the request's body, from
its type: so the type derives `zeste::JsonSchema` beside serde's
`Deserialize`, or the action does not compile ("`Delay` has no JSON
schema"). The schema says what serde *reads*: a field that is an
`Option`, or has `#[serde(default)]`, may be absent;
`#[serde(skip_deserializing)]` is left out, `rename(deserialize = "…")`
names it, `deny_unknown_fields` closes the object
(`additionalProperties: false`). When that differs from what the same
type sends, the body's schema is a component of its own, `DelayRequest`.
(`alias` is not described: the document names one key per field.)

A body whose JSON has no shape worth describing (a webhook's, read key by
key) says so in its type: `#[body] body: zeste::api::AnyJson`, which
`Deref`s to the `serde_json::Value` it holds, and is described as any
JSON. A bare `serde_json::Value` is refused ("the action `hook` reads any
JSON…"): the free-form body is then a choice the signature shows, not a
forgotten derive. The body is read through `#[body]` only: a parameter
named `body` without the attribute is refused.

A body that is not an input has no field enum: to refuse it on one of its
keys, `ApiError::field_unchecked("minutes", "…")` takes the key as text
([Inputs](inputs.md#hooks)).

## What it answers {#what-it-answers}

An action returns `Result<T, ApiError>`, where `T` serializes to JSON
and describes itself: a number, a `Vec`, an output, rows, a struct of
yours. Its keys go out in the order the type writes them, as a list's do.

`T` has a JSON schema (it implements [`zeste::api::openapi::JsonSchema`]: a
number, a string, a `Vec`, an `Option` or a map of them, an output, a
[`Row`](queries/rows.md), a struct or an enum that
derives [`JsonSchema`](api:derive@zeste::JsonSchema)), and the [OpenAPI document](openapi.md) describes
the answer with it. A type without one does not compile: "`Geocoded` has
no JSON schema", at the return type, which says what to derive.

A bare `serde_json::Value` is refused too ("the action `raw` answers any
JSON (`serde_json::Value`), which the OpenAPI document cannot
describe…"), and so are an `Option`, a `Vec` or a map of them. When the
answer truly has no shape (a third party's answer passed along), say so
with `zeste::api::AnyJson`:

```rust
#[action(GET)]
pub async fn raw(ctx: &Ctx) -> Result<zeste::api::AnyJson, ApiError> {
    let answer: serde_json::Value = /* … */;
    Ok(zeste::api::AnyJson(answer))
}
```

It is described as `{"description": "Any JSON."}`, and the choice is in
the signature, where a reader finds it. The return type is written as
`Result<T, ApiError>`: an `impl Serialize` cannot be described.

Three kinds of answers have their schema written for you:

- rows read from the database: a struct that derives [`Row`](api:zeste::Row) (below);
- an object as the resource sends it: its output, through
  `serialize_one` (below);
- anything your code computes: a struct or an enum that derives serde's
  `Serialize` and zeste's `JsonSchema` ([A struct of your
  own](#a-struct-of-your-own)).

### Rows as the answer

An action that answers rows read from the database answers them best as
a struct that derives `Row`: the query reads it, it serializes itself,
and the document describes it. Here, the replies to the notes on a
station:

```rust
// book/queries-project/src/answers.rs
{{#include ../queries-project/src/answers.rs:row}}
```

`GET /replies/on_station?code=PAR` answers:

```json
{{#include ../queries-project/out/answers-row.txt}}
```

The keys go out with their model's prefix (`#[model(prefix = "rep")]`),
as a serializer sends them; `name = "station"` is the field's name on
the wire. The document describes the answer, the prefixes included, and
the doc comments as the fields' descriptions:

```json
{{#include ../queries-project/out/answers-openapi.txt}}
```

A row nested in the answer (`#[row(nested = note.station)]`, [Rows
inside a row](queries/rows.md#nested-rows)) goes out as an object in
the object, and the document describes it as a schema of its own,
referenced: two answers that nest the same row share it.

A field computed in Rust is `#[row(skip)]`: it is not read, and the
code sets it before it answers. The sample's `rooms` answers such rows:
each wagon's columns are read, and what the journey's reservations take
is counted after.

```rust
// sample/crates/booking/booking-ops/src/lib.rs
{{#include ../../sample/crates/booking/booking-ops/src/lib.rs:15:34}}
```

A `Row` is a fixed answer: choosing
its fields with `?fields=`, hiding them by rule, answering in a mode are
a [serializer's](serializers.md) job, through `serialize_one` below.

To answer an object as a read of the resource would, in the user's
mode, use `serialize_one`:

```rust
resource::serialize_one::<JourneyResource>(ctx, (), moved, &QueryParams::default()).await
```

Its arguments are the context, the mode (`()` for a resource without
modes), the model's row, and the query string that chooses the fields.
`QueryParams::default()` gives the default fields; passing the action's
`params` lets the client choose them with `?fields=…`.

### A struct of your own {#a-struct-of-your-own}

An answer that your code computes, rather than reads, is a struct of
yours. Derive serde's `Serialize` to send it, and zeste's `JsonSchema` to
describe it: the same struct does both, so the document cannot say
something else than what is sent. Here, how the notes on a station
stand:

```rust
// book/queries-project/src/answers.rs
{{#include ../queries-project/src/answers.rs:plain}}
```

`GET /notes/summary?code=PAR` answers:

```json
{{#include ../queries-project/out/answers-plain.txt}}
```

And the document says:

```json
{{#include ../queries-project/out/answers-plain-openapi.txt}}
```

The derive reads the struct as serde does: the doc comments are the
descriptions, serde's names are the names sent, a field serde may leave
out is not required (`latest`, left out when it is `None`). An enum, a
generic struct, a field written by a
function of yours: [Types of your own](openapi.md#types-of-your-own)
says how each is described, and lists the serde attributes the derive
reads.

> **Coming from Django:** this is drf-spectacular's
> `@extend_schema(responses=…)` with nothing to keep in step: the type
> the action returns is the one that describes it.

### The status

An action answers 200. An action that creates something says so with
`status`:

```rust
#[action(POST, status = 201)]
```

The status must be a 2xx, and not 204, since an action always answers a
body. The [`Images`](images.md) behaviour's `add_image` and the [`Logo`](api:zeste::images::Logo)
behaviour's `set_logo` answer 201, as a real Django application's did.
The [OpenAPI document](openapi.md) gives the action's answer under its
status.

### The statuses it refuses with {#answers}

Besides its success, the document lists what zeste answers for every
action: `400` (a parameter or the body refused), `401`, `403`, `404`
(the object, a segment, or what the action looks for), a `413` when the
action has a `body_limit` of its own or reads `Uploads`, a `429` when it
is throttled, a file's `206`, `304` and `416`. A refusal of the action's
own, `ApiError::Response(409, json!({"detail": "…"}))`, is said with
`answers(..)`:

```rust
#[derive(serde::Serialize, zeste::JsonSchema)]
pub struct CompileErrors { pub lines: Vec<String> }

#[action(POST, answers(409, 422 = CompileErrors))]
pub async fn compile(project: Project) -> Result<Compiled, ApiError> {
    // …
}
```

A bare status is described with zeste's `Error` schema (`{"detail":
"…"}`) and its reason ("Conflict."); `422 = CompileErrors` with the
type's schema, named in the components. The sample's reservations say
their `cancel`'s `409`:

```rust
{{#include ../../sample/crates/booking/booking-api/src/reservations/cancel.rs:throttle}}
```

The [tests' client](testing.md#each-answer-held-to-the-openapi-document) then holds a 409 to the
document as any other answer: no `.unchecked()`. A status the action
answers and does not declare still fails its test.

Each mistake is a build error: a status that is not a refusal
(`answers(201)`: the success is `status = …`), `500` (every operation
may fail), a status written twice, or a bare status zeste already lists
for this action (`answers(404)`, a `413` with a `body_limit`, a `429`
with a `throttle(..)`, a file GET's `416`). With a type, such a status
replaces zeste's description: `answers(404 = Missing)`.

The refusals of a resource's hooks are said on the resource:
[`#[resource(.., answers(409))]`](inputs.md#answers).

> **Coming from Django:** drf-spectacular's
> `@extend_schema(responses={409: …})`, checked when it compiles.

### Events as they come {#sse}

An action marked `sse` answers a stream of events
([`Sse<T>`](api:zeste::api::Sse)) instead of one value: the browser reads
them with `EventSource` as they come. Its rules and its object are
checked before the stream starts. [Events](events.md) says how a job
publishes them and how the action sends them.

```rust
#[action(GET, sse)]
pub async fn live(ctx: &Ctx, journey: Journey) -> Result<Sse<JourneyEvent>, ApiError> { … }
```

An `sse` action is a `GET`, never `cached`. An action that answers an
`Sse` without `sse` does not compile, nor an `sse` action that answers
something else: each says which mark is missing. Its events have names
of their own with an enum of events (`#[derive(SseEvents)]`), ids with
`.ids(..)`, and the action resumes a stream from the id the browser
sends back, an argument `last: LastEventId` ([Events](events.md#names)).

### A file {#a-file}

An action that returns `Result<Download, ApiError>` answers a file
([`Download`](api:zeste::api::Download)) rather than JSON, Django's
`FileResponse`. Its rules, its mode and its object are checked before
it runs, as for any action: a file of an object the user may not see is
a 404 before the storage is read. A reservation's ticket, made as it is
sent, and its scans, files of the storage:

```rust
// sample/crates/booking/booking-api/src/reservations/downloads.rs
{{#include ../../sample/crates/booking/booking-api/src/reservations/downloads.rs:ticket}}
```

A `Download` is one of three:

- `Download::stored(key)`: a file of the application's storage (the
  [storage](files.md) plugin, `Storage`), streamed, its `Range` (`206`),
  `ETag` and `304` answered by the storage;
- `Download::streamed(type, pieces)`: bytes made as they are sent (a zip
  of exports), never held whole; `.length(n)` when the length is known;
- `Download::bytes(type, bytes)`: a small file made in memory.

`.named("ticket.txt")` names the file the browser saves (a stored file's
is its key's last part), `.attachment()` has it saved rather than shown.
`file = "application/pdf"` says its type in the OpenAPI document (a
range, `image/*`, will do), and a stored file is answered with it;
without it, the document says `application/octet-stream`. A `GET` also
answers `HEAD`, and its `206`, `304` and `416` are in the document.

A file action is never `cached` (its `ETag` and its `304` are the
storage's), nor `sse`. One that answers a stored file in an application
without a storage is told by `zeste check`.

## Segments of the path {#segments}

An action's URL is its name, unless `path = "…"` gives another. A path
may name *segments*, `{name}`, which the action reads with arguments of
the same name marked `#[path]`. The sample's stations are found by their
code:

```rust
// sample/crates/network/network-api/src/stations/views.rs
{{#include ../../sample/crates/network/network-api/src/stations/views.rs:by_code}}
```

```text
GET /stations/by_code/REN?fields=id,name
```

```json
{{#include ../queries-project/out/sample-stations-by-code.json}}
```

A segment is read as its type is read from text: an integer, a typed
key, a `String`, a date, an enum of choices. One that is not of its type
names nothing: the request is answered 404, as Django answers a URL its
path converter does not match, **before the rules**: an anonymous
request to `/stations/by-code/…` with a segment that is not one is told
404, not 401. The names are checked when the code
compiles, both ways: a segment that no argument reads, or a `#[path]`
argument that names no segment, does not compile. The [OpenAPI
document](openapi.md) describes each segment as a parameter `in: path`.

On a resource, a list action's path starts with a text: a segment
first (`{code}/near`) would be where an object's `{id}` is. A detail
action's segments follow the object's, `/stations/{id}/<its path>`, and
are not named `id`. An empty path is a [view's](views.md): its own URL.

## Who may run it {#its-rule}

An action is allowed like any other operation: by its name in the
[rules](permissions.md#rules). In the example above, `rooms` is open to
everyone, because the `anyone` rule names it. `delay` is named by no
rule that lists actions, so only the users whose rule allows everything
(here, the superusers and the staff) may run it.

A rule that names an action that does not exist does not compile.

## An action over the list {#an-action-over-the-list}

Some actions answer about the rows the list would show: a map of them,
their counts, a summary. Such an action should follow the same filters,
search and ordering as the list, so that `?status=closed` means the
same thing on both.

`zeste::api::resource::list_query::<R>(ctx, mode, params)` gives that
query. It is the mode's query, with the filters, the behaviours'
filters, the search, and the ordering the request asks for, but without
the page. A filter that cannot be read is a 400, as on the list.

```rust
// sample/crates/network/network-api/src/stations/views.rs
#[action(GET, cached)]
pub async fn geojson(ctx: &Ctx, params: &QueryParams) -> Result<FeatureCollection, ApiError> {
    let query = zeste::api::resource::list_query::<StationResource>(ctx, (), params)?;
    let query = query.select((Station::id(), Station::name(), Station::status(), Station::position()));
    let rows = ctx.db.rows(&query).await?; // (StationId, String, String, Option<Point>)
    Ok(FeatureCollection::new(
        rows.into_iter()
            .map(|(id, name, status, position)| {
                Feature::new(id, position).with("name", name).with("status", status)
            })
            .collect(),
    ))
}
```

```text
GET /stations/geojson?status=closed
```

This maps the closed stations: every one of them, in the list's order.

## Kept by the cache {#kept-by-the-cache}

By default, the [cache](cache.md) does not keep the answers of an
action, and [`ETags`](api:zeste::cache::ETags) does not tag them. A `GET` action whose answer can
be kept says so with `cached`:

```rust
// sample/crates/network/network-api/src/stations/views.rs
/// How many stations there are.
#[action(GET, cached)]
pub async fn count(ctx: &Ctx) -> Result<i64, ApiError> {
    Ok(ctx.db.count(&Query::<Station>::new()).await?)
}
```

A `cached` action is kept as a list is kept: per user (or per rule),
made stale by any write to the resource's tables, and answered with a
304 to a client that already has it.

Say `cached` only of an action that reads nothing but the database,
and only through those tables. An action that reads others names their
models, `cached(Journey, Reservation)`: a write to one of their tables
makes its answer stale too. A [view](views.md) has no tables of its own:
its `cached` actions name every model they read. The sample's `clock` action, which sends
the server's time, is not `cached`: the cache cannot see the clock
change. `cached` on a `POST` or a `PATCH` does not compile. The [`Flags`](api:zeste::behaviours::Flags)
behaviour's `get_flags` is `cached`.

## A list action and an object action with the same name {#a-list-action-and-an-object-action-of-the-same-name}

A list action and an object action may share a name. In the sample,
`/stations/count` counts every station, and `/stations/{id}/count`
counts the stations of that station's city. They are two functions;
the second one takes its URL name from `name`:

```rust
// sample/crates/network/network-api/src/stations/views.rs
#[action(GET, cached)]
pub async fn count(ctx: &Ctx) -> Result<i64, ApiError> { … }

/// How many stations its city has, itself included.
#[action(GET, cached, name = "count")]
pub async fn city_count(ctx: &Ctx, station: Station) -> Result<i64, ApiError> { … }
```

Whether the URL has an id says which function runs. A rule that names
`count` allows both, and both read the typed parameters declared
`on(count)`. In the OpenAPI document, the list action's operation id is
`stations_count`, and the object action's is `stations_count_object`.

A real Django application had such a pair: `POST /producers/action`
(create a producer, look up a company number) and
`POST /producers/{id}/action`.

Otherwise **a name is one action**: a request finds its action by name,
and the name is its rules', its throttle's and its operation id's. Two
list actions (or two object actions) of one name do not compile, even of
two methods. One URL answering two methods (DRF's `@action(methods=..)`
and `.mapping`) is two actions of two names at one `path`:

```rust
#[action(GET, name = "options")]
pub async fn get_options(ctx: &Ctx, project: Project) -> Result<Options, ApiError> { … }

#[action(PATCH, path = "options")]
pub async fn set_options(ctx: &Ctx, project: Project, #[body] o: Options) -> Result<Options, ApiError> { … }
```

A rule names each: `#[rule(staff, actions(retrieve, options, set_options))]`.

## Actions in several files {#action-sets}

A resource's `#[actions]` block is one file. Once its actions are about
several topics, give each topic a file and a named set of actions,
`#[actions(set = Name)]`, and list the sets on the resource, as a DRF
viewset lists its mixins:

```rust
// sample/crates/booking/booking-api/src/reservations/cancel.rs
#[actions(set = Cancel)]
impl ReservationResource {
    #[action(POST, throttle(user = "10/minute"), answers(409))]
    pub async fn cancel(ctx: &Ctx, mode: ReservationMode, reservation: Reservation)
        -> Result<ReservationOut, ApiError> { … }
}

// sample/crates/booking/booking-api/src/reservations/views.rs
#[derive(Resource)]
#[resource(
    model = Reservation,
    path = "reservations",
    // …
    actions(cancel::Cancel, downloads::Downloads, uploads::ScanUploads),
)]
pub struct ReservationResource;
```

The functions stay the resource's: `Self` is the resource, its mode and
its object are as in any block, and nothing else changes: the rules name
the actions whatever their set, the routes and the OpenAPI document are
the same. `set = Cancel` writes a type `pub struct Cancel;` in the
block's module, which the resource names by its path; a view lists its
sets the same way, `#[view(path = "board", actions(Live, Totals))]`.

What the compiler refuses:

- two sets with an action of one name (both on the list, or both on an
  object), or two actions of one method at one place of the URL: the
  error names both actions and their sets;
- a set listed twice, or one written for another resource;
- sets and an anonymous `#[actions]` block on one resource (or the keys
  `actions` and `actions(..)` together): a resource has one or the
  other. Name the block and list it.

A set the resource does not list is dead code: the compiler warns that
its type is never used.

## Where the work goes {#where-the-work-is}

An action is HTTP: it reads a request and writes an answer. The work it
does belongs to the domain, in an `ops` crate, as a function that knows
nothing about HTTP. That function can then be called from anywhere (a
job, a command, a test) and tested alone:

```rust
// sample/crates/booking/booking-ops/src/lib.rs
pub async fn cancel(db: &Db, reservation: ReservationId) -> Result<Reservation, Refused> { … }

// sample/crates/booking/booking-api/src/reservations/cancel.rs
#[action(POST)]
pub async fn cancel(
    ctx: &Ctx,
    mode: ReservationMode,
    reservation: Reservation,
) -> Result<ReservationOut, ApiError> {
    let cancelled = booking_ops::cancel(&ctx.db, reservation.id)
        .await
        .map_err(refused)?;
    let params = QueryParams::default();
    resource::serialize_one::<ReservationResource>(ctx, mode, cancelled, &params).await
}
```

`refused` is the API crate's function that turns the domain's refusal
into an [`ApiError`](api:zeste::api::ApiError), on the input's field when there is one
([Inputs](inputs.md#hooks)). See [Organising an application](crates.md).

### An action and its transaction

An action is not a write of the resource: its `ctx.db` is the pool's, and
each statement is its own transaction. An action that writes several
rows opens one, and gives it to what it calls, here through a context on
it:

```rust
let tx = ctx.db.begin().await?;
let ctx = ctx.with_db(tx.db().clone());
// … every statement on ctx.db is in the transaction …
tx.commit().await?;
```

A function of an `ops` crate that takes a `&Db` and must be atomic by
itself uses [`zeste::db::hooks::atomic`], which joins a transaction already
open ([Transactions](queries/transactions.md)). The sample's
`booking_ops::cancel` opens its own, which is why it cannot be called from
a write's hook.

> **Coming from Django:** a DRF `@action` often holds the business logic
> itself. zeste does not stop you, but the sample keeps actions thin, the
> way a Django project would move logic into a `services.py`.

## Reference

### `#[action(..)]`

| Key | Meaning |
| --- | --- |
| `GET`, `POST`, `PUT`, `PATCH` or `DELETE` | The HTTP method. Required. |
| `name = "…"` | The action's name (its URL, its rules), when it is not the function's. |
| `path = "…"` | Its URL, when it is not its name; segments `{name}` read by `#[path]` arguments. `""` on a view: the view's own path. |
| `cached` | On a `GET` only: the cache keeps its answers and [`ETags`](api:zeste::cache::ETags) tags them. |
| `cached(Model, …)` | The same, stale on a write to these models' tables too. A view's `cached` names them all. |
| `touches(Model, …)` | Not on a `GET`: the other resources it writes, by their models; `x-touches` in the document ([What an action writes](#touches)). `touches()`: none. |
| `status = N` | The status of its answer: a 2xx other than 204. 200 by default. |
| `sse` | On a `GET` only, not `cached`: it answers [`Sse<T>`](api:zeste::api::Sse), events sent as they come ([Events](events.md)). |
| `body_limit = "2 GiB"` | The largest body it reads (bytes, `KiB`, `MiB`, `GiB`), instead of `ZESTE_BODY_LIMIT`; a `413` past it ([Limits](limits.md#a-body-larger-than-most)). |
| `parts(name = "file", …)`, `parts(*)` | The parts an action reading `Uploads` takes (`"file"`, `"files"`, `"text"`, `"texts"`), for the document; required with `Uploads`. |
| `answers(409, 422 = Type)` | The refusals it answers besides zeste's, for the document (and the tests' client): `Error` bare, the type's schema with a type; a 4xx or a 5xx, not 500, not one zeste lists already unless typed ([The statuses it refuses with](#answers)). |
| `file = "type/subtype"` | It answers a file ([`Download`](api:zeste::api::Download)) of this type, for the document; `application/octet-stream` without it. Not `cached`, not `sse` ([A file](#a-file)). |

### Arguments

| Argument | Meaning |
| --- | --- |
| `ctx` | `&Ctx`, the request. |
| `mode` | The resource's mode. |
| `params` | `&QueryParams`, the query string. |
| `#[query]`, `#[query(name = "…")]`, `#[query(default = …)]` | One query parameter, typed. Not `Option` with `default`. |
| `#[body]` | The JSON body, typed: `Deserialize` and `zeste::JsonSchema` ([`zeste::api::AnyJson`] for any JSON). |
| `#[path]` | A segment of its path, typed (`FromStr`); one that does not parse is a 404, before the rules. |
| `#[parameters]` | A struct of typed parameters, read and described with the action's. |
| `uploads: Uploads` | The body, a form read as it comes, after the rules and the object ([Uploads streamed](files.md#uploads-streamed)). Needs `parts(..)`; not with `#[body]`. |
| `last: LastEventId` | An `sse` action's: the `Last-Event-ID` the browser sends when it connects again, `None` on a first connection ([Resuming a stream](events.md#resuming)). |
| one other argument | The object: a detail action, `/<path>/{id}/<name>`. |

A name with a leading `_` (`_ctx`) means the same as without it. An
action has no `self`, and is always an `async fn`.

### Routes

| Action | Route | Operation id |
| --- | --- | --- |
| with an object | `/<path>/{id}/<its path>` | `<path>_<name>`, or `<path>_<name>_object` when a list action has the same name |
| without | `/<path>/<its path>` | `<path>_<name>` |
| a view's | `/<view's path>/<its path>`, or the view's path when its own is `""` | `<view's path>_<name>` |

Its path is its name unless `path = "…"` says otherwise.
