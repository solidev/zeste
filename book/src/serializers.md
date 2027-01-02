# Serializers: what an answer contains

A *serializer* says what an object looks like in an answer: which keys
the JSON has, and where each value comes from. It is the read side of
Django REST framework's `ModelSerializer`.

In DRF, one `ModelSerializer` usually does two jobs: it turns an object
into JSON, and it reads and validates the JSON a client sends. zeste splits
these two jobs into two structs:

- the **serializer** (this chapter) says what goes out;
- the **input** ([Inputs](inputs.md)) says what can be written.

They are separate because they are rarely the same. An answer has nested
objects, counts, values the application computes, and ids sent under the
name of their relation. A write has none of these: it has the columns a
client may change, with their checks (a maximum length, a list of
choices, a key that must exist). With one class, DRF needs `read_only`,
`write_only` and `read_only_fields` to tell the two apart. With two
structs, each one only has what it needs, and a field that is not in the
input cannot be written, whatever the serializer sends.

A serializer answers a resource's objects: the client chooses its fields
(`?fields=`), the rules hide some, and nested objects are loaded per
page. An [action](actions.md) that answers a fixed shape, read by one
query, may answer a [row of its own](queries/rows.md) instead: a struct
that derives [`Row`](api:zeste::Row), whose columns are checked when the code compiles,
with none of a serializer's options.

## A first serializer

This is part of the serializer of the sample's stations:

```rust
// sample/crates/network/network-api/src/stations/serializers.rs
use network_models::Station;

#[zeste::serializer(model = Station, fields = all, mandatory(id, code, name, status))]
pub struct StationOut {
    // … fields that are not columns: below
}
```

`model = Station` says which model the serializer reads, like DRF's
`Meta.model`. `fields = all` is DRF's `fields = "__all__"`: one field per
column of the model, with the column's type (the keys are the model's,
[Primary keys](models/primary-keys.md#typed-keys): a `StationId`, a
`RegionId`). A foreign key goes out under its relation's name, `region`
for `region_id`, as DRF sends it. `mandatory(..)` names the fields always
sent. The resource names the serializer with `out = StationOut`
([Resources](resources.md)).

The attribute writes the struct again with these fields, then
`#[derive(Debug, Clone, Serializer)]`, which writes the JSON itself: do
not also derive `serde::Serialize`. `cargo expand` shows what it wrote,
the struct a developer would write by hand:

```rust
#[derive(Debug, Clone, Serializer)]
#[serializer(model = Station)]
pub struct StationOut {
    #[field(mandatory)]
    pub id: Option<StationId>,
    #[field(mandatory)]
    pub code: Option<String>,
    // …
    pub opened: Option<Option<Date>>,
    #[field(name = "region")]
    pub region_id: Option<RegionId>,
    #[field(name = "manager")]
    pub manager_id: Option<Option<UserId>>,
}
```

That form, the derive with every field written, is still a serializer:
[Fields from the model](#fields-from-the-model) says how the two meet.

A request for one station gets:

```text
GET /stations/3
```

```json
{"id": 3, "code": "BRE", "name": "Brest", "city": "Brest", "status": "open",
 "platforms": 6, "services": ["wifi"], "opened": null, "photo": null,
 "position": null, "opens_at": null, "region": 3, "manager": null}
```

The fields come in DRF's order: the key, the fields written in the
struct, the model's columns, the keys to other models last.

### Why every field is an `Option`

Every field of a serializer is an `Option`. The client chooses which
fields it wants (see [below](#choosing-fields)), and `None` means "this
field was not asked for". A field that was not asked for is not read from
the database, and its key is not in the JSON. It is not sent as `null`:
it is absent.

A column that can be `NULL` therefore has two `Option`s:
`Option<Option<Date>>`. The outer one says whether the field was
selected; the inner one is the value, `None` for `NULL`. A selected
`NULL` goes out as `null`, as `"opened": null` above.

The derive checks this: a field that is not an `Option` does not compile.

## Fields from the model {#fields-from-the-model}

`#[zeste::serializer(model = M, ..)]` generates fields from the model's
columns. Which ones:

| Key | The columns | DRF |
| --- | --- | --- |
| `fields = all` | every column | `fields = "__all__"` |
| `fields(id, name, region)` | these, in this order | `fields = [...]` |
| `fields = all, exclude(photo, position)` | all but these | `exclude = [...]` |
| none of them | none: only the fields written | |

```rust
// Two lines where five were written by hand.
#[zeste::serializer(model = Region, fields(id, name, parent), mandatory(id, name))]
pub struct RegionOut;
```

**Names are the names as sent**, as in `?fields=`, `hide(..)` and a
nested field's `fields(..)`: a key by its relation's name (`parent`, not
`parent_id`), a raw identifier without `r#` (`type`). `keys = columns`
sends the keys under their columns' names instead (`parent_id`), and the
lists then name them so.

**What each column becomes** is what a developer writes by hand:

| Column | Field |
| --- | --- |
| `code: String` | `pub code: Option<String>` |
| `opened: Option<Date>` | `pub opened: Option<Option<Date>>` |
| `#[fk(Region)] region_id: RegionId` | `#[field(name = "region")] pub region_id: Option<RegionId>` |
| `r#type: String` | `pub r#type: Option<String>`, sent as `type` |
| `signature: Option<Bytes>` | `pub signature: Option<Option<Bytes>>`, sent in base64 as DRF sends a `BinaryField` |
| named by `mandatory(..)` | `#[field(mandatory)]` added |

A type that another crate may not see (`Date`, `RegionId`) is named
through the model (`zeste::query::ColumnType<Station, …>`): nothing to
import. `cargo doc` and the editor's hover show each generated field with
a sentence that says its type in words; its OpenAPI description is the
column's doc comment.

**The order** is DRF's: the key, then the fields written in the struct,
then the other columns in the model's order, the keys to other models
last. With `fields(..)`: the key when listed, the fields written, then the
list's order. JSON keys have no order for a client; the document and an
answer read side by side with Django's read better so.

### Times as Django wrote them: `times = local` {#times-local}

A port of a Django application whose answers must not change sends its
times as Django did with `USE_TZ = False`: the local time, without its
zone ([`zeste::django::time`](api:zeste::django::time), feature `django`).
By hand, each such field says `#[field(with = local)]` and is a
`LocalDateTime`. `times = local` says it once for every `Timestamp` column
generated or written with `_`:

```rust
#[zeste::serializer(model = Brand, fields = all, times = local)]
pub struct BrandOut;
// created: `#[field(with = local)] Option<LocalDateTime>`,
// a nullable one through `local_opt`: `Option<Option<LocalDateTime>>`
```

A field that says its own `with = …` keeps it. On a model without a
`Timestamp` column, `times = local` is refused: "`times = local`: `Brand`
has no `Timestamp` column". `local` is the only format zeste has.

### Fields written beside them {#fields-written-beside-them}

A field written in the struct stays as it is: a [nested
object](#nested-objects), an [annotation](#values-the-database-computes), a
[computed value](#values-the-application-computes). A field written with
a column's name **replaces** the generated one, as a declared field does
in DRF; its keys are added to those the model gives, and `_` takes the
model's type:

```rust
#[zeste::serializer(model = Station, fields = all)]
pub struct StationOut {
    /// Only the staff see who manages a station.
    #[field(readable(staff))]
    pub manager_id: _,       // still sent as `manager`, an `Option<Option<UserId>>`
    #[field(on_request)]
    pub services: _,
}
```

A type may be written instead of `_`: it must be the model's, or the
compiler says "mismatched types". `with = function` changes the type, so
the field then writes it. `#[field(column = position, with = lat)] pub
lat: …` reads a column under another name, as before: it replaces
nothing.

A field written that is no column, and says no kind of its own, is a
mistake:

```text
error: `nmae` is not a column of `Station`: a field of another kind says so (`#[annotated]`, `#[computed]`, `#[nested]`…), or `column = …` names the column
```

### The derive, written by hand

`#[derive(Serializer)]` with `#[serializer(model = M)]` is what the
attribute writes, and it is still public: a serializer may write every
field by hand, or a `macro_rules!` of the application may write one. Its
fields are only those written; a key goes out under the Rust field's
name unless `name = "…"` says another (below). The attribute writes
`Debug`, `Clone` and the derive itself: a `#[derive(..)]` of them below
it is refused, since it would see the struct before its fields are
generated. Other derives go below it.

The model's name is also a macro, which its derive writes beside it
(hidden): the attribute calls it to read the columns. `model = X` where
`X` is not a model is the compiler's "cannot find macro `X` in this
scope".

## The name of a field in the JSON {#field-names}

The key in the JSON is the name of the Rust field, unless the field says
another one with `name = "…"`. A raw identifier loses its `r#`:
`pub r#type: Option<String>` goes out as `"type"`.

A foreign key is the common case. The model's field is `region_id`, and
DRF sends it under the relation's name, `region`. A field generated from
the model does so; with the derive written by hand, zeste does the same
only when you say so:

```rust
#[field(name = "region")]
pub region_id: Option<RegionId>,
```

Without `name`, the key is `region_id`.


A field can also read a column of another name, with `column = …`:

```rust
// crates/zeste/tests/derive.rs
#[field(name = "editor", column = edited_by)]
pub editor_id: Option<Option<i64>>,
```

## Choosing which fields are sent {#choosing-fields}

By default, an answer has every field except those marked `on_request`.
The client can change this with three query parameters:

| Parameter | What is sent |
| --- | --- |
| `fields=a,b` | only `a`, `b`, and the `mandatory` fields |
| `omit=a,b` | everything that would be sent, except `a` and `b`, even if they are mandatory |
| `include=a,b` | the default fields, and also `a` and `b` (usually `on_request` fields) |

This is what the `DynamicFieldsMixin` of many DRF projects does. Two keys
of a field control it:

- `mandatory`: the field is always sent, even when `fields` does not name
  it. Only `omit` removes it. The `id` is usually mandatory.
- `on_request`: the field is not sent by default. A client must ask for
  it with `fields` or `include`. Use it for costly fields: nested objects,
  counts, computed values.

For example, with `id`, `code`, `name` and `status` mandatory:

```text
GET /stations?fields=city&page_size=1
```

```json
{"parameters": {…}, "nav": {…},
 "results": [{"id": 3, "code": "BRE", "name": "Brest", "city": "Brest", "status": "open"}]}
```

```text
GET /stations?fields=city&omit=name,status,code&page_size=1
```

```json
{"parameters": {…}, "nav": {…}, "results": [{"id": 3, "city": "Brest"}]}
```

A few rules apply at the edges:

- A name that is not a field is a 400:
  `{"detail": "Unknown field(s): nope."}`. A resource declared with
  `ignore_unknown_fields` ignores such names instead.
- An empty `fields=` selects no field, except the mandatory ones.
- `fields` and `include` add up: `?fields=id,name&include=departures_count`
  sends the three. (The Django mixin zeste follows did not read `include`
  when `fields` was given; a client that sends both means the sum.)
- A field the user may not read is never sent, even when it is asked for
  (see [Who may read a field](permissions.md#who-may-read-a-field) and a
  mode's `hide(..)` in [Permissions](permissions.md#modes)).
- The same parameters apply to the answer of a write: a `POST` or a
  `PATCH` with `?fields=…` gets those fields back.

**A list reads only the columns its fields need.** `GET /stations?fields=city`
reads the columns of `city` and of the mandatory fields, not the whole
row.

### A field that brings others: `implies`

Sometimes a field only makes sense with another one: a client that asks
for a book's tags also needs its title, say. `implies(..)` selects the
other fields too, one level deep:

```rust
// crates/zeste/tests/derive.rs
#[nested(many, m2m = BOOK_TAGS, on_request, implies(title))]
pub tags_details: Option<Vec<TagOut>>,
```

### A field sent by default when a parameter is there

A distance to a point only exists when the request gives the point.
`default_with = "near"`, together with `on_request`, sends the field by
default when the request has a non-empty `near` parameter, and keeps it
on request otherwise:

```rust
#[computed(loader = near_km, key = id, optional, on_request, default_with = "near", reads())]
pub near_km: Option<i64>,
```

`fields` and `omit` still decide: `?near=…&fields=id,name` does not send
`near_km`. With `optional` on the `#[computed]` field and a loader that
gives no value without `near`, the key is not there either. The
parameter is read at every level, so this also works for a field of a
nested serializer.

### Leaving a null out

A selected field whose value is `NULL` goes out as `null`. Sometimes you
want the key to be absent instead. DRF does that when a dotted source
goes through a null key (`source="manager.username"` on a station
without a manager), and some serializers drop every null. `skip_null`
does the same for one field:

```rust
/// The manager's user name; absent for a station without a manager.
#[annotated(expr = Station::manager().username(), skip_null, on_request)]
pub manager_name: Option<Option<String>>,
```

```text
GET /stations?fields=id,manager_name&omit=code,name,status&ordering=id
```

```json
{"parameters": {…}, "nav": {…},
 "results": [{"id": 1, "manager_name": "sam"}, {"id": 2, "manager_name": "sam"}, {"id": 3}, …]}
```

`#[serializer(.., skip_nulls)]` puts `skip_null` on every field that can
be null. The OpenAPI document then says that the field is never null,
and may be absent.

An answer read back as the output (a test's typed call, [Testing](testing.md#typed-calls))
reads a field left out as `None`, as one not selected: Brest's
`manager_name` is `None`, not `Some(None)`. The derive writes that
`Deserialize` for every output: each field by its JSON name, a key
without its prefix, a key the output does not have refused.

## Objects inside an object {#nested-objects}

A *nested field* sends a related object, or a list of them, inside the
answer. It is DRF's nested serializer (`region = RegionSerializer()`).
There are three kinds:

```rust
/// One object, behind a foreign key.
#[nested(key = region_id, fields(id, name), on_request)]
pub region_details: Option<RegionOut>,

/// Behind a foreign key that can be null.
#[nested(key = passenger_id, on_request)]
pub passenger_details: Option<Option<PassengerOut>>,

/// A list: the rows that point to this one.
#[nested(many, by = Wagon::train_id(), fields(id, position, kind, capacity), on_request)]
pub wagons_details: Option<Vec<WagonOut>>,
```

- `key = region_id` names the model's foreign key. The type is the
  nested serializer. For a nullable key, write `Option<Option<S>>` so that
  a missing target goes out as `null`.
- `many, by = Wagon::train_id()` sends the rows whose `train_id` is this
  row's id. The type is `Option<Vec<S>>`.
- `many, m2m = LINK` sends the targets of a many-to-many relation
  (`LINK` is the constant that the model's `#[m2m(..)]` makes, a
  `Link<A, B>`; a link that does not lead to the nested serializer's
  model does not compile).
- `fields(..)` fixes which fields of the nested serializer are sent
  there. Without it, the nested serializer sends its own default fields.
  The names are those the nested serializer sends (`parent`, not
  `parent_id`), checked when the code compiles. From the tutorial,
  `fields(id, nmae)` on the book's author:

```text
{{#include ../tutorial-project/out/p3-mistake-nested.txt:2:6}}
```

The nested serializer must derive `Clone`, since several rows of a page
can point to the same object.

```text
GET /stations?fields=region_details&page_size=2
```

```json
{"parameters": {…}, "nav": {…},
 "results": [{"id": 3, "code": "BRE", "name": "Brest", "status": "open",
              "region_details": {"id": 3, "name": "Finistère"}},
             {"id": 6, "code": "MIL", "name": "Milano Centrale", "status": "open",
              "region_details": {"id": 5, "name": "Italia"}}]}
```

**Nested objects are read for the whole page.** zeste runs one query per
nested field, whatever the number of rows, never one per row. This is
what you would write by hand in DRF with `select_related` and
`prefetch_related`; here there is nothing to forget.

> **Coming from Django:** a serializer can use a serializer of another
> domain. The trains send their depot with `StationBrief`, which the
> network domain shares in its `network-shared` crate
> ([Organising an application](crates.md)).

### Choosing fields inside a nested field {#inside-a-nested-field}

The same three parameters choose the fields inside a nested field, with
the same rules:

| Parameter | What is sent |
| --- | --- |
| `fields=id,region_details[parent]` | `region_details`, with `parent` and its mandatory fields |
| `fields=region_details.parent` | the same, in a short form; it can be repeated |
| `include=region_details[parent]` | what the field sends by default, and `parent` (added to `fields` when both are given) |
| `omit=region_details[name]` | what the field sends, without `name`; `omit=region_details` removes the whole field |

Selections go as deep as the nested fields do, up to five levels. A name
given several times is merged: `wagons_details.kind,wagons_details.capacity`
is `wagons_details[kind,capacity]`. When a request says nothing about a
nested field, it sends what the derive fixes with `fields(..)`.

**A nested field only opens what it says.** Inside a nested field, a
request can ask for the fields that the derive sends there (its
`fields(..)`, or the child's default fields) and the fields named in
`allow(..)`. Any other name is unknown there, and is a 400. Without
`allow`, a request can narrow what the field sends, never widen it:

```rust
#[nested(key = region_id, fields(id, name), allow(parent), on_request)]
pub region_details: Option<RegionOut>,
```

```text
GET /stations?fields=region_details.parent&page_size=2
```

```json
{"parameters": {…}, "nav": {…},
 "results": [{"id": 3, "code": "BRE", "name": "Brest", "status": "open",
              "region_details": {"id": 3, "name": "Finistère", "parent": 2}},
             {"id": 6, "code": "MIL", "name": "Milano Centrale", "status": "open",
              "region_details": {"id": 5, "name": "Italia", "parent": null}}]}
```

`allow(*)` opens every field of the child serializer, the `on_request`
ones included. The names of `allow(..)` are checked as those of
`fields(..)` are: "`allow(..)` of `region_details` names `parnet`:
RegionOut has no such field".

### Filtering a nested list {#filtering-a-nested-list}

A `many` nested field can take filters, an ordering and a search. The
derive names them:

```rust
#[nested(
    many,
    by = Wagon::train_id(),
    fields(id, position, kind, capacity),
    filters = WagonFilters,                   // a FilterSet of the nested model
    ordering(by(position, capacity)),         // as a resource's #[ordering]
    search(Wagon::kind()),                    // as a resource's #[search]
    on_request
)]
pub wagons_details: Option<Vec<WagonOut>>,
```

`ordering(..)` and `search(..)` are written as a resource's (see
[Filters](filters.md)), and checked the same way: the names of
`default(..)`, the search modes. A bare name in `by(..)` is a column of
the nested model.

The client gives them in parentheses, right after the field's name:

```text
GET /trains?fields=wagons_details(kind=freight)
GET /trains?fields=wagons_details(positions=1,2;ordering=-capacity)[kind,capacity]
GET /trains?fields=wagons_details(search=sleep).kind
```

```text
GET /trains?fields=wagons_details(kind=freight)[kind]&omit=number
```

```json
{"parameters": {…}, "nav": {…},
 "results": [{"id": 2, "wagons_details": [{"id": 4, "kind": "freight"}, {"id": 5, "kind": "freight"}]},
             {"id": 3, "wagons_details": []},
             {"id": 1, "wagons_details": []}]}
```

- Filters are separated by `;`, because a value can be a comma-separated
  list. A value cannot hold `;` or `)`.
- The filters come before the selection: `wagons_details(kind=freight)[id]`.
- They narrow the rows of the field (a `query = ..` of the derive still
  applies), for the whole page, in the same single query. A client's
  `ordering` replaces the derive's.
- These are 400 errors that name the field: an unknown filter, a wrong
  value, the same filter given two values, and parentheses on a field
  that takes none (a foreign key's target, a value). For example:
  `` {"detail": "Unknown filter(s) for `wagons_details`: colour."} ``.
- The filterset is usually the one of the nested model's own resource.
  The ordering and the search can be that resource's too, given as
  functions: `ordering = LabelResource::ordering`,
  `search = LabelResource::search`. A function is also the way for an
  ordering that depends on the request (`ctx`).

A real Django application often sends values under made-up names, such as
`cdata_12` for "the data with key 12". With zeste, this becomes a filter:
`cdata_details(keys=12,14)`.

### Two serializers that nest each other {#nested-both-ways}

A person's positions, and a position's person: two serializers cannot
nest each other, even `on_request`, nor through a third. The compiler
says it in its own words: "cycle detected when computing type"
(`E0391`), at the two derives. Give the way back a serializer without
the nested field:

```rust
#[derive(Debug, Clone, Serializer)]
#[serializer(model = Position)]
pub struct PositionOut {
    pub id: Option<i64>,
    // Not `PersonOut`, which nests `PositionOut`.
    #[nested(key = person_id, on_request)]
    pub person: Option<PersonBrief>,
}
```

`fields(..)` does not end the circle: the type is still the one that
nests.

## The ids of a many-to-many relation {#the-ids-of-an-m2m-relation}

For a many-to-many field, DRF sends the list of the related ids by
default. `#[m2m_ids(..)]` does the same:

```rust
// sample/crates/network/network-api/src/lines/serializers.rs
/// The images of its gallery, added and removed by the actions of `Images`.
#[m2m_ids(hop = network_models::LINE_IMAGES, link_order)]
pub images: Option<Vec<ImageId>>,
```

`hop` is the relation's constant, `<MODEL>_<RELATION>`, made by the
model's `#[m2m(..)]` ([Models](models/index.md)). The ids are read in one query
per page, as the target's keys (`ImageId`). They are ordered by the related key or, with `link_order`, by
the link table's `id`, which is the order in which the links were made.

DRF reads `instance.images.all()`, so the ids come in the target model's
`Meta.ordering`. zeste does not know such an ordering, so you say it with
`query = ..`, a query on the target. The ids are read through it, in its
order, and only those it keeps are sent (still one query per page, with
the link table joined to the target):

```rust
#[m2m_ids(
    hop = network_models::LINE_IMAGES,
    query = Query::<Image>::new().order_by([Image::title().asc()]),
    on_request
)]
pub images_by_title: Option<Vec<ImageId>>,
```

`query` and `link_order` say two different orders, so they cannot be
used together.

## Values the database computes {#values-the-database-computes}

`#[annotated(expr = …)]` adds an SQL expression to the list's query. It
is DRF's `queryset.annotate(..)` with a field that reads the annotation:

```rust
#[annotated(expr = Station::departures().count(), on_request)]
pub departures_count: Option<i64>,

#[annotated(
    expr = Train::wagons().filter(|w| w.kind().ne("freight")).sum(|w| w.capacity()),
    on_request
)]
pub seats: Option<Option<i64>>,
```

```text
GET /trains?fields=wagons_count,seats&omit=number&ordering=id
```

```json
{"parameters": {…}, "nav": {…},
 "results": [{"id": 1, "wagons_count": 3, "seats": 8},
             {"id": 2, "wagons_count": 2, "seats": null},
             {"id": 3, "wagons_count": 1, "seats": 50}]}
```

**The field's type is the expression's.** For an expression of type `T`,
the field is an `Option<T>`, or an `Option<Option<T>>` to send a null as
one (the outer `Option` is the selection's). A count is an `i64`, a sum
of integers an `i64`; a `max` keeps its column's type. Another type does
not compile, at the expression. From the tutorial, a count read as an
`i32`:

```text
{{#include ../tutorial-project/out/p3-mistake-count.txt:2:3}}
```

A function given by `with = …` is held to the same: it takes what the
expression gives.

The expression is only computed when the field is asked for. It can be
any expression of the [query layer](queries/aggregates.md), and the same
expression can order the list. It can use `ctx`, the request (its user,
its parameters), and it can be an `Option`: when it is `None` for a
request, the field is left out.

## Values the application computes {#values-the-application-computes}

Some values are easier to compute in Rust than in SQL. A *loader* is an
async function that receives the keys of the whole page and gives back a
value for each key. It is called once per page, and usually runs one
query:

```rust
#[computed(loader = region_path, key = region_id, on_request, reads(Region))]
pub region_path: Option<Vec<String>>,

/// The names of each region's ancestors and its own, from the root.
async fn region_path(
    ctx: &Ctx,
    ids: Vec<RegionId>,
) -> Result<HashMap<RegionId, Vec<String>>, ApiError> {
    let up = Region::ancestors_of(ids); // its rows: start, key, parent, height
    let select = Query::<Region>::new()
        .with(&up)
        .join_cte(&up.r(), Region::id().eq(up.c().key()))
        .select((up.c().start(), Region::name()))
        .order_by([up.c().start().asc(), up.c().height().desc()]);
    let rows = ctx.db.rows(&select).await?; // a Vec<(RegionId, String)>
    let mut out: HashMap<RegionId, Vec<String>> = HashMap::new();
    for (start, name) in rows {
        out.entry(start).or_default().push(name);
    }
    Ok(out)
}
```

`key` names the model's field whose values are given to the loader, with
that field's type: `region_id` is a `RegionId`. A key
that the loader gives no value for gets the type's default value (an
empty list here). With `optional`, the field is left out for that row
instead.

`reads(Region)` says which models' tables the loader reads besides the
serializer's own: a [cache](cache.md) of the answers is made stale by a
write to them. zeste cannot tell what a function reads, so a `#[computed]`
field without `reads(..)` is one whose answers the cache does not keep.
`reads()` says it reads nothing else (`near_km`, from the station
itself). An `#[annotated]` field's tables are found from its expression,
unless the expression uses `ctx`: then it takes `reads(..)` too.

This replaces DRF's `SerializerMethodField`, which runs once per object
and so often makes one query per row.

A loader that reads [typed parameters](parameters.md) says so on the
serializer: `#[serializer(model = Station, parameters(StationFilters))]`.

## Names that stand for fields {#names-that-stand-for-fields}

A column that a client shows is not always a field. A list may show
`region_name`, which the client reads from `region_details`. The
serializer can say which names bring which fields:

```rust
#[derive(Debug, Clone, Serializer)]
#[serializer(
    model = Station,
    alias(departures = (departures_count, planned_departures)),
    prefix(region_ = region_details),
)]
pub struct StationOut { … }
```

| Request | What it brings |
| --- | --- |
| `fields=departures` | `departures_count` and `planned_departures` |
| `fields=region_name,region_code` | `region_details`, once |
| `fields=region` | the field `region`: a field's own name is the field |
| `omit=departures` | removes the two counts |

- An **alias** is one name. A **prefix** matches every longer name that
  starts with it and that is not a field or an alias. Every matching
  prefix applies.
- What they bring is read as if the request had named it: it must be a
  field the user may read and, inside a nested field, one the field lets
  the request reach. Its own `implies(..)` apply.
- They take no selection and no filters: `departures[id]` is a 400. Give
  the selection to the field itself.
- A nested serializer's aliases work inside its field.
- The derive checks that each target is a field, and that an alias is not
  a field's name. A field that brings others says so with `implies(..)`.
- The OpenAPI document lists them in the `fields` parameter.

## Types of your own {#types-of-your-own}

A type of your application used in a serializer must say its JSON schema,
for the [OpenAPI](openapi.md) document. An enum of choices
([`TextChoices`](api:trait@zeste::TextChoices)) says it already: an enumeration of its values, with their
labels. For another type, implement [`zeste::api::openapi::JsonSchema`];
without it, the code does not compile ([Types of your
own](models/custom-types.md)).

## Reference

### Kinds of fields

| Attribute | The value | DRF |
| --- | --- | --- |
| none, or `#[field(..)]` | the model's column of the same name, or `column = …` | a model field |
| `#[nested(key = fk, ..)]` | the target of a foreign key, through a serializer | a nested serializer |
| `#[nested(many, by = Child::fk(), ..)]` | the rows that point to this one | `many=True` on a reverse relation |
| `#[nested(many, m2m = HOP, ..)]` | the targets of a many-to-many relation | `many=True` on an m2m |
| `#[m2m_ids(hop = HOP, ..)]` | the ids of a many-to-many relation | `PrimaryKeyRelatedField(many=True)` |
| `#[annotated(expr = …, ..)]` | an SQL expression, computed by the database | `annotate()` |
| `#[computed(loader = f, key = k, ..)]` | a value computed by a function, for the whole page | `SerializerMethodField` |

### Keys every kind takes

| Key | Meaning |
| --- | --- |
| `name = "…"` | the key in the JSON; by default the Rust field's name (without `r#`) |
| `description = "…"` | the OpenAPI description, instead of the doc comment; `""` gives none |
| `format = "…"` | what the text or the number is, for the screens (`"money-cents"`): [the formats](models/column-options.md#format); a column's own by default, unless `with` changes it |
| `mandatory` | always sent, unless `omit` names it |
| `on_request` | sent only when `fields` or `include` names it |
| `default_with = "param"` | with `on_request`: sent by default when the request has `param`, not empty |
| `skip_null` | a null value is left out, as if not selected; only on a field that can be null (`Option<Option<T>>` or `Option<Json>`, any JSON) |
| `implies(a, b)` | selecting this field also selects `a` and `b` (one level) |
| `readable(..)` | who may read the field: `staff`, `superuser`, `authenticated`, `group("…", …)`, `with = function` ([Permissions](permissions.md#who-may-read-a-field)) |

### Keys of each kind

| Kind | Keys |
| --- | --- |
| `#[field]` | `column = other` (the model's field); `with = function` (turns the model's value into the output's: a date format, a unit) |
| `#[nested]` | `key = fk` (a foreign key) and optionally `via(Model, field)` (through one intermediate model); or `many` with `by = Child::fk()` or `m2m = LINK`; `from = field` (the row's own key, when it is not `id`); `query = …` (the rows of a `many` relation, when not all of them; required when the related model is [scoped](models/scopes.md#scoped-models)); `fields(..)`; `allow(..)` or `allow(*)`; for `many` only: `filters = F`, `ordering(by(..), default(..), hidden(..))` or `ordering = f`, `search(path, mode)` (repeatable) or `search = f` |
| `#[m2m_ids]` | `hop = HOP` (required); `key = field` (the row's own key, when it is not `id`); `link_order` or `query = …` |
| `#[annotated]` | `expr = …` (required); `from = field` (the row's own key, when it is not `id`); `with = function` (the value is read as the type the function takes, then turned into the field's); `reads(Model, …)` for an expression that uses `ctx` |
| `#[computed]` | `loader = f` and `key = field` (required); `optional`; `reads(Model, …)`, the tables the loader reads (without it, the cache does not keep the answers that select it); `levels = M` instead of `loader`: the user's levels on each object, from `M`'s grants, `by = field` for the object a key points to ([Per object](permissions-objects.md#the-levels-of-a-page-computedlevels--m)) |

The loader of a `#[computed]` field is
`async fn(ctx: &Ctx, keys: Vec<K>) -> Result<HashMap<K, V>, E>`, `K`
being the type of its `key` field (`RegionId` for `key = region_id`,
`StationId` for `key = id`).

The target of a foreign key (`#[nested(key = ..)]`) is read whatever the
target model's scope, and it takes no `query`, `filters`, `ordering` or
`search`: a target that a filter left out could not be told apart from
no target.

### `#[zeste::serializer(..)]` on the struct

| Key | Meaning |
| --- | --- |
| `model = M` | the model (required) |
| `fields = all`, `fields(a, b)` | the columns generated: every one, or these in this order, by their names as sent |
| `exclude(a, b)` | with `fields = all`: all but these |
| `mandatory(a, b)` | these fields always sent: `#[field(mandatory)]` on each |
| `keys = columns` | keys sent under their columns' names (`region_id`), and named so in the lists |
| `times = local` | every `Timestamp` column as Django's local time (`with = local`, a `LocalDateTime`; feature `django`) |
| `alias(name = field, other = (a, b))` | names that stand for fields |
| `prefix(name_ = field)` | every longer name starting with `name_` that is not a field or an alias |
| `skip_nulls` | `skip_null` on every field that can be null |
| `parameters(P, ..)` | the typed parameters its loaders read |

`#[derive(Serializer)]` with `#[serializer(..)]` takes `model`, `alias`,
`prefix`, `skip_nulls` and `parameters`: the fields are those written.

The doc comment of the struct becomes its description in the OpenAPI
document, and each field's doc comment becomes the field's.

### The selection syntax

```text
list    := item ("," item)*
item    := name ("(" filters ")")? ("." item | "[" list "]")?
filters := filter (";" filter)*
filter  := name "=" value
```

A selection goes at most five levels deep, and one parameter holds at
most 200 names, all levels together. Filters in `omit` are a 400: they
mean nothing there.

### Nulls and joins

A dotted value read through a join, such as `Station::manager().username()`,
is null both when the key is null and when the value itself is null. On a
nullable column, `skip_null` leaves out both. DRF sends `null` for the
second case.
