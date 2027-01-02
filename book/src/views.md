# Views: endpoints that are not resources

Not every endpoint is a model's list and objects. A dashboard's figures,
a search across several models, a webhook, a computation, a status: each
is a URL that reads a request and answers JSON, with no model of its
own behind it. Django REST framework writes them as an `APIView` (a
class with a method per HTTP verb) or with `@api_view` (a function).

zeste writes them as a *view*: a struct with a path, its rules, and
actions. The actions are those of a [resource](resources.md), written
the same way ([Actions](actions.md)), without a model, a list, objects
or a serializer. A view of one action can also be written as a
function: an *endpoint*.

A view has everything an action has: the user signed in, rules checked
when the code compiles, typed query parameters and segments of the
path, a typed body, an answer that describes itself, the plugins' hooks
(the audit log, metrics, the cache), a panic answered as a 500, and its
place in the OpenAPI document, `zeste routes` and `zeste check`.

## A first view

The sample's dashboard shows the railway's figures. They belong to no
model alone: the journeys by status, the seats booked, a station's
traffic.

```rust
// sample/crates/timetable/timetable-api/src/dashboard.rs
{{#include ../../sample/crates/timetable/timetable-api/src/dashboard.rs:view}}
```

The domain's API mounts it beside its resources, with
[`Api::view`](api:zeste::api::Api::view):

```rust
// sample/crates/timetable/timetable-api/src/lib.rs
{{#include ../../sample/crates/timetable/timetable-api/src/lib.rs:9:14}}
```

Four things make it work:

1. `#[derive(View)]` and `#[view(path = "dashboard")]`: the view's URL.
2. `#[rule(..)]`, as on a resource ([Permissions](permissions.md#rules)):
   the staff may run every action, a signed-in user `figures` and
   `station`.
3. `#[actions]` on an `impl` block of the struct, with the functions
   marked `#[action(..)]`: the same attribute as a resource's.
4. Each action's `path`: `""` is the view's own path, `"stations/{station}"`
   a path below it. Without `path`, an action is at its name
   (`/dashboard/figures`), as a resource's is.

```text
GET /dashboard
Authorization: Bearer alice-token
```

```json
{{#include ../queries-project/out/sample-dashboard.json}}
```

## Several methods on one path

`figures` and `refresh` share the view's own path, `""`: a `GET
/dashboard` runs the first, a `POST /dashboard` the second, as an
`APIView`'s `get` and `post` methods do. A method the path does not
have is answered 405.

```text
POST /dashboard
Authorization: Bearer staff-token
```

```json
{{#include ../queries-project/out/sample-dashboard-refresh.json}}
```

Each action keeps its own name, and the rules name it: `refresh` is
the staff's. Alice, signed in, is refused with a 403 (anonymous, a
401):

```json
{{#include ../queries-project/out/sample-dashboard-refused.json}}
```

Two actions of one method at one place of the URL do not compile:
"the actions `summary` and `figures` both answer GET at the view's own
path: give one another `path` or another method".

An action is `GET`, `POST`, `PUT`, `PATCH` or `DELETE`
([Choosing the method](actions.md#choosing-the-method)).

## Segments of the path {#segments}

A path may name a *segment*: `stations/{station}`. The action reads it
with an argument of the same name, marked `#[path]`, as the type it
needs:

```rust
#[action(GET, path = "stations/{station}", cached(Journey))]
pub async fn station(ctx: &Ctx, #[path] station: StationId) -> Result<Traffic, ApiError> {
```

```text
GET /dashboard/stations/1
```

```json
{{#include ../queries-project/out/sample-dashboard-station.json}}
```

The segment is read as its type is read from text (`FromStr`): an
integer, a typed key (`StationId`), a `String`, a date, an enum of
choices. A segment that is not of its type names nothing, and is
answered 404 (before the rules: whoever asks), as Django answers a URL
that its `<int:pk>` does not match. `GET /dashboard/stations/paris` answers:

```text
{{#include ../queries-project/out/sample-dashboard-not-a-key.txt}}
```

The names are checked when the code compiles: a segment that no
argument reads, or a `#[path]` argument that names no segment, does not
compile ("the segment `{line}` of the action `line`'s path is read by
no argument: add `#[path] line: …`"). A segment is always there, so a
`#[path]` argument is not an `Option`.

A view's own path may have segments too, `#[view(path = "lines/{line}")]`:
each of its actions then reads them all. The actions of a resource take
segments in the same way ([Actions](actions.md#segments)).

In the OpenAPI document, a segment is a parameter `in: path`, with its
type's schema.

## The names of its parameters {#names}

An action of a view reads its query string by `#[query]` arguments, or
by the structs of its [`parameters(..)`](parameters.md). Any name is
allowed, those a resource's list reads included: a view has no list, no
serializer whose `fields` are chosen, no export.

```rust,ignore
{{#include ../../crates/zeste/tests/view_names.rs:view}}
```

So an API kept as it was, `?search=…&page_size=…`, is declared, checked
and documented like any other. Three names stay zeste's on every route:
`no_cache` and `nocache`, by which a request goes round the
[cache](cache.md), and `lang` with the feature `i18n`. A parameter named
so does not compile.

An action that pages its rows with [`ctx.paginate`](pagination.md#paginate)
reads `page` and `page_size` (or `limit` and `offset`, or `cursor`)
itself. Declared among the action's parameters, they are in its document
too.

## Who may call it

A view's rules are a resource's: who may run which action, the first
rule that lets the user in wins, a rule that names an action the view
does not have does not compile ("a rule of `Dashboard` names `sumary`:
the view has no such action"). A request no rule lets in is answered 401
when it is anonymous, 403 when it is signed in.

A view has no modes: it has no rows for a mode to choose. An action
that answers each user differently reads who asks from `ctx.user`.

## An endpoint: a view of one action

An endpoint is a view of one action, written as a function. Its
attribute holds what the view's would: the method, the path, the rules.
The sample's signalling system calls one when a train leaves:

```rust
// sample/crates/timetable/timetable-api/src/signals.rs
{{#include ../../sample/crates/timetable/timetable-api/src/signals.rs:endpoint}}
```

It is mounted with [`Api::endpoint`](api:zeste::api::Api::endpoint),
which takes the function: `.endpoint(signals::departed)`.

```text
POST /signals/departed
Authorization: Bearer staff-token

{"journey": "J100"}
```

```json
{{#include ../queries-project/out/sample-signals-departed.json}}
```

The same signal again is refused, on the body's field:

```json
{{#include ../queries-project/out/sample-signals-again.json}}
```

The attribute turns the function into a unit struct of its name, which
`Api::endpoint` takes; the function is still there, as the struct's
associated function of the same name: a test calls
`departed::departed(&ctx, departure)`. An argument may have the
function's name (`async fn bill(ctx: &Ctx, #[path] bill: BillId)`); a
variable made in its body may not, unless an argument does too: the name
is the struct there.

Use an endpoint for a URL of one action, and a view as soon as there
are two: the view says once the path and the rules they share, and
lists the actions together.

> **Coming from Django:** an `APIView` is `#[derive(View)]`; its `get`
> and `post` methods are two actions with `path = ""`; its
> `permission_classes` are the `#[rule(..)]`s; the URL's keyword
> arguments (`<int:line>`) are the `#[path]` arguments; `request.data`
> is a `#[body]` typed. `@api_view(["POST"])` is `#[endpoint(POST, path
> = "…", rule(..))]`, its URL written beside it rather than in
> `urls.py`. `@extend_schema` is not needed: the types describe the
> request and the answer.

## Applications and domains

A view belongs to a domain's API, as a resource does. A view of no
domain (a status, a search across domains) goes on the application,
with [`Application::view`](api:zeste::Application::view) and
[`Application::endpoint`](api:zeste::Application::endpoint), as
`.axum(..)` exists on both.

## What the plugins see

A view's call goes through the plugins' hooks as a resource's does
([Plugins](plugins.md)). [`Call::path`](api:zeste::api::Call::path) is
the view's path (`dashboard`, or an endpoint's), the operation's name
is the action's (`figures`), and [`Call::kind`](api:zeste::api::Call::kind)
says it is a view or an endpoint. So:

- the [audit log](audit.md) writes `dashboard` as the call's resource
  and `figures` as its operation;
- the [metrics](metrics.md) count it under the same labels;
- the [cache](cache.md) keeps a `cached` action's answers. A view has no
  tables of its own, so its `cached` actions name the models they read:
  `cached(Journey, Reservation)`. A write to one of their tables makes
  the answer stale. A view's `cached` action that names none does not
  compile. The cache is given the view as a resource is,
  `Cache::resource::<Dashboard>(ttl)`, or the view says it,
  `#[view(path = "dashboard", options(cache_ttl = 60))]`.

## In the document, the routes and the checks

The [OpenAPI document](openapi.md) gives the view a tag, its path, with
its doc comment as the description, and each action an operation:
`dashboard_figures`, its summary from the action's doc comment, its
rules in `x-allowed`. Nothing is written by hand.

`zeste routes` lists the views and endpoints with their domain:

```text
{{#include ../queries-project/out/sample-routes-timetable.txt}}
```

`zeste check` reports a path and a method served twice, by two
resources, views, endpoints or plugins' routes, and one path whose
segments are named two ways, which axum refuses to start with:

```text
GET /dashboard is served twice: by the view `dashboard` (summary) and by the view `dashboard` (again)
```

## What is not a view

A view reads a request and answers JSON. What answers something else
is a route of the web framework's own: static files, a WebSocket,
server-sent events, a file streamed from the storage, a redirect
([Routes that are not resources](cli.md#routes-that-are-not-resources)).

## Reference

### `#[derive(View)]`

| Attribute | Meaning |
| --- | --- |
| `#[view(path = "…")]` | The view's URL, without a leading `/`; segments `{name}` are read by every action. Required. |
| `#[view(parameters(P, …))]` | The [typed parameters](parameters.md) its actions read, listed in the document. |
| `#[view(options(name = value, …))]` | Options the plugins read (`cache_ttl`, `audit`). |
| `#[view(actions(Live, Totals))]` | Its actions in named sets, `#[actions(set = Live)] impl …` blocks in any file, instead of one `#[actions]` block ([Actions in several files](actions.md#action-sets)). |
| `#[view(title = "…")]` | Its name for readers ([Titles](openapi.md#titles)); its path's last segment as words when not given. |
| `#[rule(who, actions(..))]` | Who may run which action. At least one. No `mode`. |

The struct's doc comment is its tag's description in the OpenAPI
document. Its actions are in an `#[actions] impl` block, each an
[`#[action(..)]`](actions.md#reference).

### `#[endpoint(..)]`

| Key | Meaning |
| --- | --- |
| `GET`, `POST`, `PUT`, `PATCH` or `DELETE` | The method. Required. |
| `path = "…"` | Its URL, segments included. Required. |
| `rule(who)` | Who may call it; several are tried in order. At least one. |
| `parameters(..)`, `options(..)` | As a view's. |
| `cached(Model, …)` | On a `GET`: the cache keeps its answers, stale on a write to these models' tables. |
| `status = N` | The status of its answer, a 2xx other than 204. |
| `title = "…"` | Its name for readers ([Titles](openapi.md#titles)); its function's name as words when not given. |

Its name is the function's: the rules, the hooks and the document's
operation (`<path>_<name>`) use it.

### Types and functions

| Item | What it is |
| --- | --- |
| [`View`](api:trait@zeste::View) | The trait `#[derive(View)]` and `#[endpoint]` implement: its path, its rules, its parameters. |
| [`Host`](api:zeste::api::Host) | What hosts actions: a resource or a view. |
| [`Segments`](api:zeste::api::Segments) | The segments of a request's path, which `#[path]` arguments read. |
| [`Api::view`](api:zeste::api::Api::view), [`Api::endpoint`](api:zeste::api::Api::endpoint) | Mount a view, an endpoint, in a domain. |
| [`Application::view`](api:zeste::Application::view), [`Application::endpoint`](api:zeste::Application::endpoint) | The same, in no domain. |
| [`Call::kind`](api:zeste::api::Call::kind), [`Kind`](api:zeste::api::Kind) | What a hook is called around: a resource, a view or an endpoint. |
| [`Application::route_problems`](api:zeste::Application::route_problems) | The paths taken twice, which `zeste check` reports. |
