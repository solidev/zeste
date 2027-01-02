# OpenAPI

An OpenAPI document describes an API: its routes, their parameters, the
JSON they take and send, and who may call them. Clients, code generators
and tools such as Swagger UI read it.

In a Django project, the document usually comes from `drf-spectacular`,
which reads the views and serializers and guesses what it cannot read.
The guesses are often wrong, and the project corrects them with
`@extend_schema`. In zeste, the document is written by the same derives
that serve the API. It cannot say something else than what the API does,
and there is nothing to guess.

## Getting the document

The document belongs to the application, the value returned by
[`app()`](cli.md#the-application-described-once). Every resource that an
api crate's `api()` mounts is in it:

```rust
let document: serde_json::Value = sample::app().openapi();
```

The command line writes it to a file:

```bash
zeste openapi --out openapi.json          # or: cargo run -p sample -- openapi
```

zeste does not serve the document by itself. The [docs plugin](docs.md)
serves it, with a page that shows it: install it, and `/docs` shows the
API to whoever asks, as the rules let them see it.

The sample freezes its document in a snapshot test
(`sample/tests/openapi.rs`). A change of the API then shows up as a
change of the snapshot, which someone reviews.

> **Coming from Django:** there is no `@extend_schema` to write. The
> document is what the derives say. `drf-spectacular`'s
> `SpectacularAPIView` and `SpectacularSwaggerView` are the
> [docs plugin](docs.md).

## One operation, as it is written

The tutorial's `PATCH /books/{id}`, after part 5 closed the catalogue to
the staff (its query parameters `fields`, `omit` and `include` left out
here):

```json
{{#include ../tutorial-project/out/x-openapi-patch.json}}
```

- `x-allowed` lists who the rules let in: `staff` here, from
  `#[rule(staff)]`; `security` says a bearer token is read.
- The body is the input's schema, `BookIn`, and the answer the
  serializer's, `BookOut`: the same structs that read and write.
- Every operation that can be refused says its `400`, `401`, `403`, and,
  on one object, `404`, with their bodies: `Error` (`{"detail": "…"}`),
  or for a 400 `FieldErrors` too (the messages per field).
- Its `description` says what it does, then who may call it, in words.

## What the document says

Each part of a resource adds its part of the document:

| From | The document gets |
| --- | --- |
| the resource | its routes, as they are served: no `POST` without an input, no `DELETE` unless the resource has `delete`, nothing `without(..)` takes away, one route per action |
| its rules | who may call each operation (`x-allowed`, and said in words in its description), and whether it needs credentials (`security`) |
| the serializer | the schema of the output, each field with its type; nested outputs by reference |
| the input | the schema of the body: required fields, `maxLength`, `minimum`, `maximum`, `enum`, nullable |
| the filterset | one parameter per filter, and one per alias |
| search, ordering, pages | `search`, `ordering` with the names it accepts, `page`, `page_size`, `fields`, `omit`, `include` |
| an action's `#[query]` arguments | the parameters of the action's route |
| an action's `#[path]` arguments | the segments of its path, parameters `in: path` ([Actions](actions.md#segments)) |
| a [view](views.md) or an endpoint | its tag, and an operation per action, as a resource's actions |
| an action's `#[body]` | the request's body, its type's schema as serde reads it ([Actions](actions.md#the-body)) |
| an action's answer, `T` in `Result<T, ApiError>` | its schema, which `T` must have: a number, a `Vec`, a map, an output, a [`Row`](queries/rows.md), a struct or an enum that derives [`JsonSchema`](api:derive@zeste::JsonSchema) ([Actions](actions.md#what-it-answers)) |
| `delete`, `delete(answer = T)` | the deletion's answer: an empty 204, or a 200 with `T`'s schema ([Deleting](inputs.md#deleting)) |
| a value's type | its schema: a date `format: date`, a moment `date-time`, a time of day `time`, an [`Interval`](api:zeste::db::types::Interval) `duration` (ISO 8601, `PT2H30M`), a uuid `uuid` |
| refusals | 400 (`FieldErrors` or `Error`), 401, 403, 404 (`Error`, `{"detail": "…"}`), 409 on a deletion (`Referenced`), 413 on an action with a `body_limit` of its own or `Uploads`, and 429 with `Retry-After` on a [throttled](throttling.md) operation; an action's own, `answers(409, 422 = Type)` ([The statuses it refuses with](actions.md#answers)) |
| `Application::description(..)` | `info.description`: what the API is, how to sign in |
| the plugins | their routes, when they describe them: zeste-auth's (`/auth/token`, `/auth/token/refresh`, `/auth/me`, `/auth/password`, `/auth/logout`, the codes, the reset, the activation, sign-up and email confirmation when on), tagged `auth` |
| [typed parameters](parameters.md) | the resource's, its behaviours' and its serializers', on the operations their `on(..)` names |
| the [export formats](exports.md) | `format` and `export` on every read, and the formats' media types |

An operation that no rule allows is left out of the document, since
nobody can call it.

Each field of an output, and each action's answer and body, has a type
that describes itself: [Types of your own](#types-of-your-own), below.

Routes that are not resources (a webhook, a health check) are not in
the document by themselves. `.describe(..)` adds them: see
[Routes that are not resources](cli.md#routes-that-are-not-resources).
An operation added this way says who may call it in its `x-allowed`
(`["anyone"]`, `["staff"]`…), as zeste's own do: the [document each user
is served](#the-document-each-user-is-served) leaves out an operation
that does not, and `zeste check` reports it:

```text
POST /hook: its operation in the OpenAPI document does not say who may call it: write `"x-allowed": ["anyone"]` (or `staff`, `authenticated`, `superuser`, `group(slug)`); the document served to each user leaves it out
```

## Whose key it is: `x-resource` {#whose-key}

An integer says nothing of what it names. A typed key does, and the
document says it:

```json
"region": {"type": "integer", "x-resource": "/regions"}
```

`x-resource` is the path, in this document, of the resource that serves
the key's table. A screen that reads it can show the region's name and
offer to choose another, with nothing declared beside the API. It is
wherever a typed key (`RegionId`) is: an output, an input, a filter (the
keys of a comma-separated list too), a parameter, the body of an action
and its answer. The schema of a serializer says it as well, of the object
itself: `region_details` is one of `/regions`.

Nothing is said where nothing is known:

- a field declared `i64`, even under `#[fk(Region)]`: the database knows
  whose key it is, the type does not. Write `RegionId`
  ([Primary keys](models/primary-keys.md#typed-keys));
- a table that no resource serves;
- a resource that the user this document is served to cannot call.

**Several resources on one table** (the lines, and the lines a user was
granted): one of them says `main`, `#[resource(model = Line, path =
"lines", main)]`. Without it the keys name none, and `zeste check` warns:

```text
warning: `/lines`, `/granted_lines` serve the table `network_line`: the OpenAPI document does not say which one its keys name (`x-resource`): write `main` in the `#[resource(..)]` of one
```

## Titles: what a reader sees {#titles}

A resource is named in the document by its path, `stations`, or
`api/v4/structures/producers` in an application ported from Django. A
path makes a poor name for a reader: documentation pages cut it, or
wrap it over three lines. So the document also gives each resource, view
and domain a *title*, which the pages show instead:

| What | Its title | Given by | Made from, when not given |
| --- | --- | --- | --- |
| a domain | its group of tags (`x-tagGroups`) | `Api::new("network").title("The network")` | the domain's name |
| a resource | its tag's `x-displayName`, the noun of its summaries | `#[resource(title = "Stations")]` | its path's last segment: `train_types` is "Train types" |
| one object of a resource | the summaries of the operations on one object | `#[resource(one = "a station")]` | its model's name: `TrainType` is "a train type" |
| a view | its tag's `x-displayName` | `#[view(title = "Dashboard")]` | its path's last segment |
| an endpoint | its tag's `x-displayName` | `#[endpoint(.., title = "Departure signals")]` | its function's name: `server_clock` is "Server clock" |

The sample gives its domains a title, and its endpoint of signals one:

```rust
// sample/crates/timetable/timetable-api/src/lib.rs
zeste::api::Api::new("timetable")
    .title("The timetable")
```

```rust
// sample/crates/timetable/timetable-api/src/signals.rs
#[endpoint(POST, path = "signals/departed", rule(staff), title = "Departure signals")]
```

The six standard operations are summarized from the titles: "List
stations", "Create a station", "Retrieve a station", "Replace a
station", "Change a station", "Delete a station". An action's summary
is its doc comment's first sentence, or its name as words ("Sync
count"). The `operationId`s do not change: they are the path's
(`stations_list`), what a client generated from the document calls.

Every tag an operation names is declared in `tags`, with its
description, and is in one group: a domain's, a plugin's (zeste-auth's
routes are in "Signing in"), or, for the application's own views and
routes, a group named after the application. A documentation page that
reads the groups (Scalar, ReDoc, RapiDoc) shows no tag outside one.

A title is a sentence for people: an empty one does not compile.

```text
error: an empty title: leave it out, and zeste makes one from the path
```

## One domain's document {#one-domain}

A large API reads better one domain at a time. The document of one
domain holds the domain's paths and tags, and every schema its
operations use, whichever domain defines it: a reservation's answer
nests a journey, which is the timetable's, so the booking domain's
document has the journey's schema too.

```bash
zeste openapi --domain booking
```

```json
{{#include ../queries-project/out/sample-openapi-domain-booking.json}}
```

(Its paths and its schemas' names; the command writes the whole
document.) A plugin's group is a domain too: `--domain auth` gives
zeste-auth's routes. A name that is no domain's is refused, with the
names there are. In code: [`app().documents().domain("booking")`](api:zeste::api::openapi::Documents::domain).

## The document each user is served {#the-document-each-user-is-served}

The whole document says every operation and who may call it. Published
as it is, it tells anyone the structure of the application: what the
staff can do, which groups exist, which fields only some users read.
So zeste writes a second document, for one user: the operations their
rules let them call, the schemas those operations use, and the fields
they may read. It is the document the [docs plugin](docs.md) serves, by
default.

- **The operations.** An operation is kept when one of the names in its
  `x-allowed` lets the user in, as the rules decide when it is called:
  `anyone`; `authenticated`, any signed-in user; `staff`; `superuser`;
  `group(..)`, by the user's groups and the patterns. An anonymous user
  gets only what `anyone` may call. zeste gives a superuser no privilege:
  a superuser sees what the rules let a superuser call, every operation
  when every resource says `#[rule(superuser)]`.
- **The schemas.** Only those the kept operations use, through each
  other. An input only the staff sends is not in an anonymous user's
  document.
- **The tags and groups.** Those left with no operation are left out.
  `securitySchemes` is left out when no operation kept needs a token.
- **The fields.** A field marked `#[field(readable(..))]` is left out of
  every schema for a user it does not let read it: `staff`, `superuser`,
  `authenticated` and `group(..)` as above, and `with = function` by
  calling the function with the user, as the answers do. A field the
  [mode](permissions.md#modes) of the user's rule hides is left out of
  that operation's answer: its schema is a copy of the output without
  it, named after what it leaves out.

On the sample, alice's reservations are read in the `Own` mode, which
hides `booked_by`:

```json
{{#include ../queries-project/out/sample-openapi-alice-reservations.json}}
```

How many operations each one sees, and the groups:

```text
{{#include ../queries-project/out/sample-openapi-anonymous.txt}}
```

```text
{{#include ../queries-project/out/sample-openapi-staff.txt}}
```

In code, [`app().documents()`](api:zeste::Application::documents) gives
the whole document and the cuts:
[`for_user(user)`](api:zeste::api::openapi::Documents::for_user) (`None`
for an anonymous user), [`domain_for_user(name,
user)`](api:zeste::api::openapi::Documents::domain_for_user).

> **Coming from Django:** `drf-spectacular` generates the schema for
> `request.user` when `SERVE_PUBLIC` is `False`: it leaves out the views
> whose permission classes refuse the user. zeste does the same from the
> rules, and also leaves out the fields the user may not read.

## A typed client: TypeScript {#typescript}

A front end (Angular, React, Vue) can type its calls from the document:
[openapi-typescript](https://openapi-ts.dev) writes a TypeScript type for
every path, operation and schema, and a misnamed field or a changed
answer is then a compile error in the front end, not a bug in a browser.

```bash
zeste openapi > openapi.json
npx openapi-typescript openapi.json -o src/api/schema.d.ts
```

```ts
import type { components, paths } from "./api/schema";
type Station = components["schemas"]["StationOut"];
type Stations = paths["/stations"]["get"]["responses"]["200"]["content"]["application/json"];
```

[openapi-fetch](https://openapi-ts.dev/openapi-fetch/) makes the calls
from those types; an Angular service can wrap `HttpClient` over them.

- Every operation has its `operationId`; an object of no known keys (a
  JSON column read as a map, GeoJSON's `properties`) is written with
  `additionalProperties: true`, so it is `{ [key: string]: unknown }`.
- An [SSE action](events.md)'s answer is a string to such a tool (it
  reads OpenAPI 3.1's `schema`, not 3.2's `itemSchema`); its event is a
  component named in the operation's `x-sse-event`:
  `JSON.parse(event.data) as components["schemas"]["Moved"]`. An enum
  of events ([`SseEvents`](events.md#names)) names each event's
  component in `x-sse-events` (`{"moved": "Moved", "left": "Moved"}`):
  the listener of `moved` reads a `components["schemas"]["Moved"]`.
- zeste checks this on its sample: `make openapi-ts` runs the generator
  and `tsc --strict` on the sample's document (it needs Node).

## Types of your own: `#[derive(JsonSchema)]` {#types-of-your-own}

Every type the document describes has a schema, through the
`JsonSchema` trait. zeste implements it for the usual types, the
[`Serializer`](api:derive@zeste::Serializer) derive for every output, the [`Row`](api:zeste::Row) derive for every row. A
struct or an enum of your own derives it, beside serde's `Serialize`:

```rust
#[derive(serde::Serialize, zeste::JsonSchema)]
pub struct Geocoded {
    pub lat: f64,
    pub lng: f64,
}
```

An action that answers such a struct is shown in [Actions](actions.md#a-struct-of-your-own),
with the document it gives. A type the derive cannot read implements the
trait by hand: one function that returns its schema. A field whose type
has no schema does not compile, in an output or in a derived struct, so
the document is never silently vague about a field. A body is described
as serde *reads* it, which may differ from what it sends ([The
body](actions.md#the-body)).

Each named schema is a component, referred to by `$ref`. Two types of
the same name in two modules are two components: the second is named by
its whole path (`network_api.regions.RegionOut`).

The derive reads the type as serde does:

- the doc comments are the descriptions; a unit variant's goes in its
  enum's description, as a list;
- a field is required unless serde may leave it out: an `Option` with
  `skip_serializing_if = "Option::is_none"` is not required, and never
  `null` when it is there;
- an `Option` that is always sent may be `null`;
- `#[schema(max_length = 254, format = "email")]` on a field says what its
  texts and numbers may be, and a body is held to it
  ([Actions](actions.md#limits));
- a map (`BTreeMap`, `HashMap`) is an object of any keys, each value of
  its type: its keys are the data's, not the struct's;
- serde's names are the names sent: `rename`, `rename_all`
  (`Standing`'s `snake_case`, in [Actions](actions.md#a-struct-of-your-own)).

Each type a field uses must have a schema too. A field whose type has
none is refused when the code compiles, at the field: "`Geocoded` has
no JSON schema". Derive `JsonSchema` on that type as well.

An enum is described in the form serde sends it: unit variants as a
string of a few values (`Standing` in the Actions example); otherwise one schema per variant,
`oneOf`, with its tag when the enum has `#[serde(tag = "…")]` (and
`content = "…"`). An `#[serde(untagged)]` enum is described as `anyOf`
its variants: an answer whose shape depends on the request (a different
`data` for each action named in the body) is written this way, one
variant per shape.

A generic struct is described once per type it is used with: an
envelope that wraps each action's `data`,

```rust
#[derive(Serialize, JsonSchema)]
pub struct Envelope<D> {
    pub data: D,
    pub message: String,
}
```

answered as `Envelope<StationOut>`, is a schema of its own,
`Envelope_for_StationOut`, whose `data` is the output's schema.

A field written by a function of yours (`#[serde(serialize_with =
"…")]`) does not say what it sends: tell the derive with
`#[schema(as = Type)]`, the type whose JSON the function writes. The
other serde attributes the derive reads, and those it refuses, are in the
[Reference](#derive-jsonschema).

## Descriptions come from the doc comments {#descriptions-the-doc-comments}

You do not write descriptions twice. Every doc comment (`///`) goes
where the document has a place for it:

| A doc comment on | Describes |
| --- | --- |
| a resource struct | its tag (in `tags`, at the top of the document) |
| a view struct, an endpoint's function | its tag ([Views](views.md)) |
| an output struct | its schema |
| an output's field | its property (before the "Always sent." that the field selection adds) |
| an input's field | the body's property |
| a filter's field | its query parameter, and its aliases |
| a typed parameter's field | its query parameter |
| an `#[action]` function | its operation: the first sentence is the summary, the rest the description |
| a filter's field without a comment, on a path | a sentence from its path and its lookup: "The objects whose `platforms` is at least this value." |
| a model's field | an output or input field of that column that has no comment of its own |

```rust
// sample/crates/network/network-api/src/stations/filters.rs
/// Stations offering every one of these services.
#[filter(path = Station::services(), lookup = contains)]
pub services: Option<Vec<String>>,
```

This filter's parameter in the document says "Stations offering every
one of these services.", followed by "Comma-separated." because its type
is a list.

A field is best documented once, on the model. Every serializer and
every input of that field then says the same. A comment on the
serializer's or the input's field replaces the model's.

The lines are kept as they are written, because descriptions in OpenAPI
are CommonMark. Rustdoc's links become their text (`` [`Writes`] ``
becomes `` [`Writes`](api:zeste::api::Writes) ``), since a client does not have the crate. A link
to a web address is kept.

Sometimes a doc comment is written for the readers of the code, not for
the users of the API. Then `#[field(description = "…")]`,
`#[input(description = "…")]`, `#[filter(description = "…")]` and
`#[parameter(description = "…")]` replace it, and `description = ""`
gives no description at all.

The actions that zeste's [behaviours](behaviours.md) add (`add_flag`,
`add_image`…) carry their own descriptions.

When you start from an existing database, [`zeste inspect`](inspect.md)
writes each column's database comment (`COMMENT ON COLUMN`, Django's
`db_comment`) as the model field's doc comment, so it reaches the
document too.

## What is not described yet

- In the whole document, the fields that a [mode](permissions.md#modes)
  hides (the [document each user is
  served](#the-document-each-user-is-served) leaves them out), and the
  404 of an object outside a mode.
- A filter read as text on a column of a few values (the sample's
  `status: Option<String>`): its parameter is a string, without the
  values. A filter typed by a [`TextChoices`](api:trait@zeste::TextChoices) enum lists them (`enum`), as
  the [tutorial](tutorial/part4-lists.md) shows.
- `examples`.
- A resource's own operations (create, update) refusing with a status
  of a hook's (a `409` from `creating`): `answers(..)` is an action's.
- Some plugins' routes, on purpose: `/status` and `/ready`
  ([Health](health.md)), `/metrics`, the storage's files, the mail
  plugin's webhook, the docs' `/docs` and `/openapi.json`. They serve
  the operations of the application, not its API's clients. `zeste
  routes` lists them apart.

## Reference

### Where to get it

| Code or command | Gives |
| --- | --- |
| [`app().openapi()`](api:zeste::Application::openapi) | The whole document, as a `serde_json::Value`. |
| [`app().document()`](api:zeste::Application::document) | The same before it is written, to add to it. |
| [`app().documents()`](api:zeste::Application::documents) | The whole document and its cuts ([`Documents`](api:zeste::api::openapi::Documents)): [`full()`](api:zeste::api::openapi::Documents::full), [`domain(name)`](api:zeste::api::openapi::Documents::domain), [`for_user(user)`](api:zeste::api::openapi::Documents::for_user), [`domain_for_user(name, user)`](api:zeste::api::openapi::Documents::domain_for_user), [`domains()`](api:zeste::api::openapi::Documents::domains). |
| `zeste openapi [--domain NAME] [--out FILE]` | The document as a file, or on standard output; one domain's with `--domain`. |
| [`Api::title(..)`](api:zeste::api::Api::title) | A domain's title: its group. |
| `#[resource(title = "…", one = "…")]`, `#[view(title = "…")]`, `#[endpoint(.., title = "…")]` | [Titles](#titles). |
| [`Document::group(name, title)`](api:zeste::api::openapi::Document::group), [`Document::tag(name, title, description)`](api:zeste::api::openapi::Document::tag) | In a `.describe(..)`: the group the next tags go to, and a tag declared. |
| [`app().document_problems()`](api:zeste::Application::document_problems) | The operations that do not say who may call them: what `zeste check` reports. |
| [`.describe(|document| …)`](api:zeste::Application::describe) on [`Api`](api:zeste::api::Api) or [`Application`](api:zeste::Application) | Adds routes that are not resources. |
| [`setup.describe(|document| …)`](api:zeste::api::Setup::describe) in a [plugin](plugins.md) | Adds the plugin's routes (zeste-auth's). |
| [`Application::description(..)`](api:zeste::Application::description) | `info.description`. |

### Extensions and conventions

| In the document | Meaning |
| --- | --- |
| `x-allowed` | On each operation: who may call it (`anyone`, `authenticated`, `staff`, `superuser`, `group(..)`). |
| `security: [{"bearer": []}]` | On an operation no `anyone` rule allows: it needs credentials. |
| `operationId` | `<path>_<operation>`: `stations_list`, `stations_count`; `stations_count_object` for an object action that shares its name with a list action; a view's `dashboard_figures`; an endpoint's its path, its slashes `_` (`signals_departed`, its function's name not repeated); a [nested form](nested-routes.md#openapi)'s `<path>_<form>_<operation>`, `notes_station_list`. |
| `tags` | One per resource, view or endpoint, its path, described by its doc comment; every tag an operation names is declared. |
| `x-resource` | On a typed key and on a serializer's object: the path of its [resource](#whose-key). |
| `x-touches` | On an operation that says it: the paths of the other resources it [writes](actions.md#touches), which a screen showing them reads again. |
| `format: money-cents` | On a whole number: an amount in [cents](models/column-options.md#format), shown in units. |
| `x-displayName` | On each tag: its [title](#titles). |
| `x-tagGroups` | At the top: one group per domain (its title), per plugin that declares one, and one for the application's own routes. |
| `summary` | "List stations", "Retrieve a station"…; an action's doc comment's first sentence. |

### `#[derive(JsonSchema)]` {#derive-jsonschema}

What the derive writes, by the form of the type:

| Type | Schema |
| --- | --- |
| a struct with named fields | an object, a component of its own referred to by `$ref` |
| a generic struct, `Envelope<D>` | a component per instance, `Envelope_for_StationOut` |
| a newtype, `struct Meters(f64)` | the inner type's schema |
| a tuple struct | an array of that many items (`prefixItems`) |
| a unit struct | `null` |
| an enum of unit variants | a string, `enum` of the names sent |
| an enum with data | `oneOf` its variants, in serde's representation (external, `tag`, `tag` and `content`); `anyOf` when `untagged` |

serde's attributes it reads:

| Attribute | On | Schema |
| --- | --- | --- |
| `rename`, `rename(serialize = "…")` | field, variant | the name sent |
| `rename_all`, `rename_all_fields` | type, variant | the names sent, serde's rules |
| `skip`, `skip_serializing` | field, variant | left out |
| `skip_serializing_if = "…"` | field | not required; `"Option::is_none"` on an `Option<T>` is `T`, never `null` |
| `flatten` | field | its keys are this object's: an object's properties, a map's `additionalProperties`, an enum's `oneOf` beside them |
| `tag`, `content`, `untagged` | type, variant | the enum's representation; `tag` on a struct adds its name as a property |
| `transparent` | type | its one field's schema |
| `into = "T"` | type | `T`'s schema |
| `default` | field, type | read (a body): may be absent |
| `skip_deserializing`, `rename(deserialize = "…")`, `rename_all(deserialize = "…")` | field, variant, type | read: left out, the name read |
| `deny_unknown_fields` | type | read: `additionalProperties: false` |
| `from = "T"`, `try_from = "T"` | type | read: `T`'s schema |
| `deserialize_with` | field | refused without `#[schema(as = Type)]` |
| `alias`, `bound`, `borrow`, `other`, `crate`, `expecting` | any | nothing |
| `serialize_with`, `with`, `getter` | field | refused without `#[schema(as = Type)]` |
| `remote`, `variant_identifier`, `field_identifier` | type | refused: implement [`JsonSchema`](api:trait@zeste::JsonSchema) by hand |

zeste's own attribute:

| Attribute | On | Meaning |
| --- | --- | --- |
| `#[schema(as = Type)]` | field | described as `Type` |
| `#[schema(description = "…")]` | type, field, variant | replaces the doc comment; `""` gives none |

zeste implements `JsonSchema` for the standard types an answer holds:
numbers, `bool`, `String`, `char`, `()` (`null`), `Option`, `Vec`,
slices and arrays, tuples (up to eight), `HashMap` and `BTreeMap` keyed
by text or integers, `HashSet` and `BTreeSet` (`uniqueItems`), `Box`,
`Arc`, `Rc`, `Cow`, references, dates, UUIDs, keys, files, points,
geometries, GeoJSON features and feature collections, and
`serde_json::Value` (`{}`, any JSON, refused as an action's answer or
body), and [`zeste::api::AnyJson`], the same said on purpose.

A JSON column (`Json<T>`, [JSON columns](models/fields.md#json)) is
described by `T`'s schema, as sent and as read, under `T`'s name among
the components: `#[zeste::json]` derives it, the doc comments of `T`'s
fields their descriptions. A map keyed by choices (`BTreeMap<Gamme,
i64>`) says its keys, `propertyNames` with the choices' `enum`. `Json`
alone stays `{}`, any JSON.

The derive writes two schemas: what serde sends (`schema`, an answer)
and what it reads (`read_schema`, a body: an `Option` field and a
`default` may be absent). When they are the same, they are one
component; otherwise what is read is `<Name>Request`.
