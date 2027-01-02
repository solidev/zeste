# Filters, search, ordering, pages

A list endpoint rarely sends every row in one block. The client narrows
it (`?status=open`), searches it (`?search=rennes`), sorts it
(`?ordering=-platforms`) and reads it one page at a time (`?page=2`).
In Django REST framework, these four jobs belong to four tools:
`django-filter`'s `FilterSet`, DRF's `SearchFilter`, DRF's
`OrderingFilter`, and a pagination class. zeste has the same four, and
this chapter takes them in that order.

All four are declared on the [resource](resources.md), and all four are
described in the [OpenAPI document](openapi.md) without extra work.

## Filtersets {#filtersets}

A *filterset* is a struct whose fields are the filters of a list. Each
field is one query-string parameter. It is the equivalent of a
`django-filter` `FilterSet`, written as a Rust struct with a derive:

```rust
// sample/crates/network/network-api/src/stations/filters.rs
{{#include ../../sample/crates/network/network-api/src/stations/filters.rs:4:35}}
```

The resource names its filterset with `filters = …`:

```rust
// sample/crates/network/network-api/src/stations/views.rs
#[derive(Resource)]
#[resource(model = Station, path = "stations", out = StationOut,
           filters = StationFilters, /* … */)]
pub struct StationResource;
```

A client then filters the list with the field names:

```text
GET /stations?status=open&min_platforms=4
GET /stations?services=wifi,bar
```

The first request runs `WHERE status = 'open' AND platforms >= 4`. The
second keeps the stations whose `services` array holds both `wifi` and
`bar`. Filters add up: every filter the request uses must match.

Every field of a filterset is an `Option`. It is `None` when the request
does not use the filter, and the filter is then not applied. A field
without `Option`, or a field without `#[filter(..)]`, does not compile.

### How the value is read

The type inside the `Option` says how the parameter's text is read:

- `String`: the text as it is sent.
- `bool`: `true` or `1`, `false` or `0` (in any case).
- a number (`i64`, `f64`…) or a date (`Date`): parsed with the
  type's `FromStr`. `?day=2030-05-01` reads a `Date`.
- a model's key (`RegionId`, [Primary keys](models/primary-keys.md#typed-keys)):
  read as the key it holds (`?region=3`).
- `Vec<…>` of one of these: a comma-separated list. `?status=planned,arrived`
  gives `vec!["planned", "arrived"]`. Empty items are skipped
  (`1,,2` is `[1, 2]`). The name sent several times is the same list
  (`?status=planned&status=arrived`, django-filter's multiple choices);
  a filter of one value reads the last one.
- an enum of choices ([`TextChoices`](api:trait@zeste::TextChoices), [Types of your
  own](models/custom-types.md)): one of its values; another value is a
  400, `{"status":["Enter a valid value."]}`, and the OpenAPI document
  lists the values. The [tutorial](tutorial/part4-lists.md#filters)
  filters its books by a `BookStatus`.

### A filter on a column: `path` and `lookup`

The most common filter compares a column with the value. `path` names
the column, through the model's typed paths (`Station::status()`), and
`lookup` says how to compare. This is django-filter's
`filters.CharFilter(field_name="status", lookup_expr="exact")`.

Without a `lookup`, a single value is compared with `=` (`eq`), and a
list with `IN` (`in`):

```rust
// sample/crates/timetable/timetable-api/src/journeys/filters.rs
/// One of these statuses.
#[filter(path = Journey::status(), alias = "status")]
pub statuses: Option<Vec<String>>,
```

```text
GET /journeys?status=planned,arrived
```

This runs `WHERE status IN ('planned', 'arrived')`.

The other lookups compare differently: `ge` for "at least", `contains`
for an array that holds every value, and so on. The full list is in
[the lookups table](#the-lookups) at the end of this chapter.

A path can follow a foreign key, as in a query: any typed path of the
model works.

The path may be an expression of the row: a part of a date
([Dates and times](queries/dates.md)), Django's `departs_at__year`. An
interval, a time of day are read in any of their forms:

```rust
// sample/crates/timetable/timetable-api/src/journeys/filters.rs
#[filter(path = Journey::departs_at().year())]
pub year: Option<i32>,
#[filter(path = Journey::stops().dwell(), lookup = ge)]
pub dwell_ge: Option<Interval>,
```

```text
GET /journeys?year=2030
GET /journeys?dwell_ge=PT2M     (or 00:02:00)
```

A wrong value is refused, as any: `{"dwell_ge": ["Enter a valid duration."]}`.

### A filter written as a function: `method`

Some filters are not a comparison: they need a sub-query, a join, or a
computation. For these, `method` names a function. The function receives
the list's query and the value, and gives back the query, narrowed. This
is django-filter's `filters.BooleanFilter(method="has_departures")`.

```rust
// sample/crates/network/network-api/src/stations/filters.rs
/// `region`: the stations of the region and of every region below it.
pub fn in_region(q: Query<Station>, region: RegionId) -> Query<Station> {
    let below = Region::descendants(region);
    q.with(&below)
        .join_cte(&below.r(), Station::region_id().eq(below.c().key()))
}

/// `has_departures`: stations a journey leaves from (or none does).
pub fn has_departures(q: Query<Station>, value: bool) -> Query<Station> {
    let leaving = Query::<Journey>::new()
        .filter(Journey::origin_id().eq(Station::id().outer()))
        .exists();
    q.filter(if value { leaving } else { !leaving })
}
```

The value is passed by value for a number, a boolean or a date. A text is
lent as `&str`, and a list as a slice (`&[StationId]`):

```rust
// sample/crates/timetable/timetable-api/src/journeys/filters.rs
pub fn through(q: Query<Journey>, stations: &[StationId]) -> Query<Journey> { … }
```

A filter on a key has the key's type, `RegionId` for `region`: the query
string's `?region=3` is read as a region's key, and the function cannot
compare it with another table's.

A method is a plain function, not an `async` one. When it needs data
from the database first (an object by its id, say), it writes that
lookup as a sub-query of the query it returns, as `has_departures` does
above. The database runs everything in one statement.

### Another name for a parameter: `alias`

`alias = "…"` gives a filter a second name. In the stations' filterset,
`?in=3` is the same as `?region=3`. Both names are in the OpenAPI
document. You can repeat `alias` for more names.

When you want the parameter to have a different name from the field
(for example, a name that is a Rust keyword), use `name = "…"`.

### A filter that reads the other filters

A method declared with `filters` also receives the whole filterset, as
`&Self`. It can then read the values of the other filters. This is
useful when one filter only means something together with another:

```rust
// Not in the sample: a fragment.
#[filter(method = longer_than, filters)]
pub min_km: Option<f64>,

pub fn longer_than(q: Query<Journey>, km: f64, filters: &JourneyFilters) -> Query<Journey> {
    match filters.origin {
        Some(origin) => …,
        None => q,
    }
}
```

### A filter that reads the request {#a-filter-that-reads-the-request}

A method declared with `ctx` also receives the request's context,
`&Ctx`. It can read who is asking (`ctx.user`), which action runs
(`zeste::action_is!(ctx, Resource, "list")`), and the request's
[typed parameters](parameters.md).

```rust
// sample/crates/booking/booking-api/src/reservations/filters.rs
use zeste::api::Ctx;

/// `true`: only the reservations the user made.
#[filter(method = mine, ctx)]
pub mine: Option<bool>,

pub fn mine(q: Query<Reservation>, mine: bool, ctx: &Ctx) -> Query<Reservation> {
    match ctx.user.as_ref() {
        Some(user) if mine => q.filter(Reservation::booked_by_id().eq(UserId::new(user.id))),
        _ => q,
    }
}
```

Why make this a filter, and not part of a [mode](permissions.md#modes)'s
query? Because a filter is listed in the OpenAPI document, and a client
can use it inside a nested list too. A mode's query that read the query
string by hand would be invisible to both.

With both `filters` and `ctx`, the function takes four arguments, in
this order: `(query, value, filters, ctx)`.

In a [nested list](serializers.md#filtering-a-nested-list)
(`?fields=reservations_details(mine=1)`), `filters` holds the nested
field's filters, and `ctx` is still the whole request.

> **Coming from Django:** a django-filter method can read
> `self.request.query_params` for any parameter it likes. A zeste filter
> cannot read a parameter by its name. A value that is not a filter is a
> [typed parameter](parameters.md), declared in a struct and read with
> `ctx.parameters::<P>()`. This is what keeps the OpenAPI document
> complete.

### What happens with wrong or missing values

zeste follows django-filter here:

- An empty value is ignored: `?status=` does not filter.
- An unknown parameter is ignored: `?whatever=1` does not filter, and is
  not an error.
- A boolean that cannot be read leaves the filter off: `?has_departures=maybe`
  lists every station.
- Any other value that cannot be read is a **400**, which names the
  parameter. All the errors of the request come back together:

```text
GET /stations?region=abc
```

```json
{"region": ["Enter a number."]}
```

The message follows the field's type: "Enter a number.", "Expected a date
as YYYY-MM-DD." for a `Date` (each type of date has
[one format](models/fields.md#client-dates), and its sentence says it), or
"Enter a valid value." for another type read with its `FromStr`. In a URL
the `+` of an offset is a space: a client writes `%2B01:00`, or `Z`. The OpenAPI document gives the same
type: `integer`, `number`, or a `string` of format `date`, `date-time` or
`time`.

The errors come before the first query runs.

Filters apply to lists. A retrieve (`GET /stations/1`) ignores them.

### Parameters a list refuses: `refuse(..)`

An unknown parameter is ignored. That is a trap when a parameter *was*
a filter, or is one in the application you port: `?line=3` answered
with every train looks like the trains of line 3. A filterset names the
parameters it refuses:

```rust
// sample/crates/fleet/fleet-api/src/trains/filters.rs
#[filterset(model = Train, refuse(line))]
pub struct TrainFilters {
    // …
}
```

```text
GET /trains?line=3
```

```json
{"line": ["This filter is not supported."]}
```

- Sent with a value, a refused parameter is a **400** shaped as any
  filter's error, with the others of the request: its name, and the
  message `This filter is not supported.`.
- Sent empty (`?line=`), it is ignored, as an empty filter is.
- The OpenAPI document lists it, `deprecated`, a text, its description
  the error it gets.
- A name both refused and read by a filter does not compile: `` `line`
  is refused and read: a parameter is either a filter or refused, once
  ``.

> **Coming from Django:** django-filter has no such thing: a filter left
> out of a port is simply unknown, and ignored. `refuse` keeps a client
> that still sends it from reading a wrong list.

## Search {#search}

`?search=…` finds the rows where every term of the search appears in at
least one of the resource's *search fields*. It is DRF's `SearchFilter`
with its `search_fields`. Each `#[search(..)]` attribute on the resource
adds one field, with a *mode* that says how the term must match:

```rust
// sample/crates/network/network-api/src/stations/views.rs
#[search(Station::name(), unaccent)]
#[search(Station::code(), starts_with)]
pub struct StationResource;
```

```text
GET /stations?search=gare rennes
```

This finds the stations whose name contains both "gare" and "rennes",
in any case and with or without accents. A station whose code starts
with "RNS" is found by `?search=rns`.

The value is split as DRF splits it: on spaces and on commas. A quoted
phrase (`"train de nuit"`) stays one term. Each term must match at least
one field; a row is listed when every term matches.

Two fields with the same mode repeat a word, which clippy takes for a
mistake (`duplicated_attributes`, an error under `-D warnings`). Allow it
in the application's `Cargo.toml` (or above the resource,
`#[allow(clippy::duplicated_attributes)]`):

```toml
[workspace.lints.clippy]
duplicated_attributes = "allow"
```

A crate of the workspace reads it with `lints.workspace = true`.

`%` and `_` in a search are plain characters, not SQL wildcards.

### The search modes

A mode is the second argument of `#[search(..)]`. Without one, the mode
is `contains`.

| Mode | A term matches when… | DRF prefix |
| --- | --- | --- |
| `contains` | it is anywhere in the text, whatever the case | (none) |
| `starts_with` | the text starts with it, whatever the case | `^` |
| `exact` | it is the whole value, whatever the case | `=` |
| `unaccent` | it is anywhere in the text, whatever the case and the accents (PostgreSQL's `unaccent` extension) | `&` |
| `full_text` | PostgreSQL's full-text search finds it, the text's vector made on the fly; `full_text("french")` in a configuration | `@` |
| `unaccent_full_text` | full-text search finds it, whatever the accents; `unaccent_full_text("french")` | `#` |
| `stored("french")` | a stored `tsvector` column matches it, read as a search box's (`websearch_to_tsquery`), served by its GIN index ([Lookups](queries/lookups.md#full-text)) | |
| `regex` | the text matches it as a regular expression, whatever the case (`~*`) | `$` |

`full_text` makes each row's vector at every search, in the server's
default configuration unless one is given: no index serves it. On a
table that grows, keep the vector in a generated `TsVector` column, give
it `#[index(gin(..))]`, and search it with `stored`:

```rust
// crates/zeste/tests/full_text.rs
#[search(Article::search(), stored("french"))]
```

`stored` on a column that is not a `TsVector` does not compile: "`String`
is not a `tsvector`: a stored search mode reads a `TsVector` column".
The other modes read a text (a `String`, an enum of `TextChoices`, a
`File`, a text key): on another column, "`i32` is not a text:
`#[search(..)]` looks into a text column". Search such a column as text:
`#[search(Model::tags().expr().wrap::<String>("CAST({} AS text)"))]`.

The prefixes `^`, `=`, `@` and `$` are DRF's own. `&` and `#` come from a
real Django application that extended DRF's search filter; zeste keeps
them as modes.

`unaccent` and `unaccent_full_text` need PostgreSQL's `unaccent`
extension. The domain of the models says so, and its migrations create
it:

```rust
// sample/crates/network/network-models/src/lib.rs
zeste::migrations::domain!("network", schema())
    .extension("postgis")
    .extension("unaccent")
```

Without it, `zeste check` (and [`zeste::testing::check`]) fails, naming the
resource whose search needs it, instead of the first search answering
500.

A regular expression that the database cannot read is a 400. A regular
expression runs as it is sent: on a large table, it reads every row.

### Searching through a tree

A station belongs to a region, and regions form a tree (a country, its
regions, their departments). A search for "Bretagne" should find the
stations of Brittany, and also the stations of every department inside
it. `tree(..)` does this:

```rust
// sample/crates/network/network-api/src/stations/views.rs
#[search(tree(Station::region_id(), Region::name()), unaccent)]
```

The first argument is the row's key to the tree (`Station::region_id()`).
The second is the tree's column to search (`Region::name()`). A station
matches when its region's name, or the name of any region above it,
matches the term, at any depth. zeste walks the tree once per term
(`Region::subtree_where`).

> **Coming from Django:** a Django project writes this as one search
> field per level: `region__name`, `region__parent__name`,
> `region__parent__parent__name`… and stops at some depth. A tree search
> has no depth limit. See [Trees](models/trees.md).

### Going further: how the case-insensitive modes are written

`contains`, `starts_with`, `exact` and `unaccent` are written the way
Django writes its case-insensitive lookups on PostgreSQL:
`UPPER(field) LIKE UPPER('%term%')`, not `ILIKE`. The rows found are the
same, except for a few rare letters (such as the Turkish dotted i). It
is also faster when the database's locale is not `C`, because `ILIKE`
lowercases both sides on every row: 1.6 times faster on 475,000 French
communes in `fr_FR.utf8`.

An index that helps these searches is a trigram index on the same
expression:

```sql
CREATE INDEX … USING gin (upper(name) gin_trgm_ops);
```

## Ordering {#ordering}

`?ordering=name` sorts a list by a name; `?ordering=-name` sorts it the
other way. This is DRF's `OrderingFilter`. The resource says which names
a client may use (DRF's `ordering_fields`), and the ordering to use when
the request gives none (DRF's `ordering`):

```rust
// sample/crates/network/network-api/src/stations/views.rs
#[ordering(
    by(id, name, code, platforms, departures = Station::departures().count()),
    default("name")
)]
pub struct StationResource;
```

```text
GET /stations?ordering=-platforms,name
```

This sorts by platforms, most first, then by name. Several names are
separated by commas.

A name in `by(..)` is a column of the model, by default. With `=`, it is
any expression: `departures = Station::departures().count()` sorts by
the number of journeys that leave from the station.

The names of `default(..)` are checked when the code compiles: each must
be one of `by(..)` or of `hidden(..)` (below), with or without its `-`.

A name the client asks for that is not allowed is dropped, as DRF does. When no allowed name
is left, the default ordering applies. An unknown name is never an
error.

> **Coming from Django:** there is no `Meta.ordering` on the model. A
> resource says its default ordering with `#[ordering(.., default("name"))]`.

### Every ordering ends with the primary key

zeste adds the primary key at the end of every ordering. This makes the
order *total*: two rows never compare equal. Without it, two stations
with the same name could swap places between two requests, and a client
reading page 1 and then page 2 could see one of them twice, and miss
another. With it, pages never overlap and never skip a row.

### A name for the default only: `hidden`

Sometimes the default ordering needs a name that clients should not use.
In Django, this is `ordering` naming a field that `ordering_fields` does
not list. In zeste, such a name goes in `hidden(..)`, always with an
expression:

```rust
// A fragment: the stations by region name, then by name.
#[ordering(
    by(id, name, code),
    default("region__name", "name"),
    hidden(region__name = Station::region().name())
)]
```

`?ordering=region__name` is then dropped like an unknown name, but the
default ordering still uses it.

### Where the nulls go: `nulls_last`

PostgreSQL puts the nulls of a column last when it sorts ascending, and
first when it sorts descending. A name can place them itself, the same
both ways: its expression is an [`OrderItem`](api:zeste::query::OrderItem)
with `.nulls_last()` (or `.nulls_first()`). An article never billed has
no `last_billed`, and comes last whichever way the list is sorted:

```rust
// A fragment: the never billed articles last, both ways.
#[ordering(
    by(id, last_billed = Article::last_billed().asc().nulls_last()),
    default("-id")
)]
```

```text
GET /articles?ordering=last_billed    ORDER BY "last_billed" NULLS LAST, "id"
GET /articles?ordering=-last_billed   ORDER BY "last_billed" DESC NULLS LAST, "id"
```

`-last_billed` turns the order around and leaves the nulls where the
name put them. A list [paginated by a cursor](pagination.md) cannot
use such a name: a cursor reads past the nulls where PostgreSQL puts
them, and `zeste check` says so.

> **Coming from Django:** this is `F("last_billed").asc(nulls_last=True)`
> in an `OrderingFilter` of your own, which turned `desc` the same way.

### An ordering that depends on the request

An ordering expression is given the request's context, `ctx`. It can
read [typed parameters](parameters.md#behaviours-and-zestes-own), for
example to sort by distance to a point the request sends. When the
expression is an `Option` and is `None` for this request, the name is
dropped like an unknown one.

## Pages {#pages}

A list is always answered in pages, in zeste's envelope: the names of the
paging parameters, where the page sits (`nav`), and the rows
(`results`):

```text
GET /stations?page_size=2
```

```json
{
  "parameters": { "page": "page", "pagesize": "page_size" },
  "nav": { "size": 2, "page": 1, "next": 2, "prev": null, "count": 6, "pages": 3 },
  "results": [ … ]
}
```

By pages (`?page=2`) by default; by limit and offset, or by a cursor,
when the resource says so; counted exactly, estimated, or not at all.
[Pagination](pagination.md) says it all: the three modes, the counts,
what a cursor can follow, and what each costs on a large table.

## Reference

### `#[filterset(..)]` {#ref-filterset}

| Key | Meaning |
| --- | --- |
| `model = M` | The model whose rows the filters narrow. Required. |
| `refuse(a, b)` | Parameters answered with a 400 (`{"a": ["This filter is not supported."]}`), `deprecated` in the document. |

### `#[filter(..)]` {#ref-filter}

Every field of a filterset has one, and its type is `Option<T>`.

| Key | Meaning |
| --- | --- |
| `path = M::col()` | Compares this column (or path) with the value. |
| `lookup = …` | How `path` compares: see the next table. Only with `path`. |
| `method = f` | Calls `f(query, value)` instead. Either `path` or `method`, not both. |
| `filters` | With `method`: `f` also takes the filterset, `&Self`. |
| `ctx` | With `method`: `f` also takes the request, `&Ctx` (after `filters`). |
| `alias = "…"` | One more name for the parameter. Repeatable. |
| `name = "…"` | The parameter's name, when it is not the field's. |
| `description = "…"` | The OpenAPI description, instead of the doc comment. `""` gives none. |

A filter may not be named `no_cache` or `nocache`: those names belong to
the [cache](cache.md). No filter may share a name with another parameter
of the resource either (see
[Parameters](parameters.md#what-does-not-compile)).

### The lookups {#the-lookups}

| `lookup` | SQL | Django lookup | Use |
| --- | --- | --- | --- |
| `eq` (default for one value) | `col = $1` | `exact` | |
| `in` (default for a list) | `col IN (…)` | `in` | a `Vec` |
| `ne` | `col <> $1` | `exclude(…)` | |
| `lt`, `le`, `gt`, `ge` | `<`, `<=`, `>`, `>=` | `lt`, `lte`, `gt`, `gte` | |
| `contains` | `col @> $1` on an array, `col LIKE '%term%'` on a text | `contains` | an array column holds every value; a text holds the term, case-sensitive |
| `startswith`, `endswith` | `col LIKE 'term%'`, `col LIKE '%term'` | `startswith`, `endswith` | case-sensitive; `%` and `_` in the value are plain characters |
| `overlap` | `col && $1` | `overlap` | an array column holds at least one value |
| `iexact` | `UPPER(col) = UPPER($1)` | `iexact` | |
| `icontains` | `UPPER(col) LIKE UPPER('%term%')` | `icontains` | `%` and `_` in the value are plain characters |
| `istartswith`, `iendswith` | `UPPER(col) LIKE UPPER('term%')`, `… '%term'` | `istartswith`, `iendswith` | the same |
| `under(Model, ..)` | `col IN (subtree)` | — | a key to a tree model: the value's rows and every row below them (`Model::subtree`) |
| `above(Model, ..)` | `col IN (ancestry)` | — | a key to a tree model: the value's rows and every row above them (`Model::ancestry`) |

The case-insensitive lookups are written as Django writes them on
PostgreSQL, for the reasons given in [the search
section](#going-further-how-the-case-insensitive-modes-are-written).

The tree lookups take the options of the tree walk after the model:

```rust
// sample/crates/network/network-api/src/stations/filters.rs
/// Stations of these regions, or of a region one level below them.
#[filter(path = Station::region_id(), lookup = under(Region, max_down = 1))]
pub regions_under: Option<Vec<RegionId>>,
```

| Lookup | Options |
| --- | --- |
| `under` | `max_down`, `down_to_level`, `at_level`, `include_self` |
| `above` | `max_up`, `up_to_level`, `at_level`, `include_self` |

### `#[search(..)]` {#ref-search}

`#[search(path, mode)]` or `#[search(tree(key, tree_column), mode)]`,
repeatable. The modes are `contains` (the default), `starts_with`,
`exact`, `unaccent`, `full_text`, `unaccent_full_text` and `regex`.

### `#[ordering(..)]` {#ref-ordering}

| Key | Meaning |
| --- | --- |
| `by(a, b, c = expr)` | The names a client may order by: a column of the model, or `name = expression`. |
| `default("a", "-b")` | The ordering when the request gives none (or none allowed). |
| `hidden(name = expr)` | Names only the default may use. |
| `name = path.asc().nulls_last()` | A name whose nulls are last both ways (`.nulls_first()`: first). |

### Page parameters {#ref-pages}

The pagination's parameters and keys are in [Pagination's
reference](pagination.md#ref-pages).
