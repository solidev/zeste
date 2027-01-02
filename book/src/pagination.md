# Pagination

A list is answered one page at a time. Django REST framework has three
pagination classes for it: `PageNumberPagination` (`?page=3`),
`LimitOffsetPagination` (`?limit=50&offset=100`) and `CursorPagination`
(`?cursor=…`, the position of the next page, opaque to the client). zeste
has the same three, with one answer shape for all of them, and a choice
DRF does not make for you: how the rows are counted. A short list can
also go unpaginated (DRF's `pagination_class = None`): a bare array,
with a guard on its length.

A resource says its mode, or takes the application's (pages by
default). A client does not choose it: the mode is part of what the
resource answers, as its fields are.

| Mode | Asked with | When to choose it |
| --- | --- | --- |
| `pages` (the default) | `?page=3&page_size=50` | most lists: a person reads page 1, 2, 3 or the last one |
| `limit_offset` | `?limit=50&offset=100` | a client that thinks in rows: a table with virtual scrolling, a JavaScript grid |
| `cursor` | `?cursor=…&page_size=50` | the large tables (millions of rows), and feeds that grow while they are read |
| `none` | nothing: every row, `max_rows` at most | short lists a front reads whole: trees, choices of a form ([No pagination](#none)) |

## The answer: parameters, nav, results

Every list answers the same three keys, whatever its mode: the names of
the query parameters its pagination reads (`parameters`), where the page
sits (`nav`), and the rows (`results`). The stations of the
[sample](sample.md) are paginated by pages:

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

`next` and `prev` are what to send back for the pages beside this one:
a page number here, an offset in the second mode, a cursor in the third.
They are not URLs: the client knows the resource it asked, and adds the
value to its own request (with its filters, its search, its ordering).

> **Coming from Django:** DRF answers `{count, next, previous, results}`,
> `next` and `previous` as URLs. zeste's shape is the one of a real Django
> application's custom pagination class, kept so that its front end works
> unchanged, and extended to the two other modes.

## Pages {#pages}

`?page=2` asks for the second page, `?page=last` for the last one;
`?page_size=20` for 20 rows a page. `count` is the number of rows after
the filters and the search, not the number of rows in the table.

A page that does not exist (`?page=99`, `?page=abc`) gives the first
page, not an error. A page size that is missing, not a number, or not
positive gives the resource's default size. A size larger than the
resource's maximum is cut down to the maximum.

The default size is 100 rows, and the maximum is 50,000. A resource can
change both, whatever its mode:

```rust
#[resource(model = Station, path = "stations", out = StationOut,
           page_size = 25, max_page_size = 1000)]
```

> **Coming from Django:** this is DRF's `PageNumberPagination` with
> `page_size_query_param = "page_size"` and `max_page_size`. Unlike DRF,
> a page out of range is not a 404.

## Choosing the mode {#choosing}

`#[resource(pagination = …)]` says a resource's mode: `pages`,
`limit_offset`, `cursor` or `none`. The sample's trains are read by a grid that
scrolls by rows, its reservations by a cursor:

```rust
// sample/crates/fleet/fleet-api/src/trains/views.rs
#[derive(Resource)]
#[resource(
    model = Train,
    path = "trains",
    out = TrainOut,
    pagination = limit_offset,
    // …
)]
pub struct TrainResource;

// sample/crates/booking/booking-api/src/reservations/views.rs
#[derive(Resource)]
#[resource(
    model = Reservation,
    path = "reservations",
    // …
    pagination = cursor
)]
#[ordering(by(id, code, created), default("-id"))]
pub struct ReservationResource;
```

The application's default is for the resources that do not say theirs,
as DRF's `DEFAULT_PAGINATION_CLASS`:

```rust
zeste::Application::new("Railway", "1.0")
    .pagination(zeste::api::Pagination::LimitOffset)
    .count(zeste::api::Count::Estimate)
```

A request cannot change the mode: a `?cursor=` sent to a list of pages is
an unknown parameter, ignored as any other (`limit`, `offset` and
`cursor` are zeste's names, which no filter can take).

## Limit and offset {#limit-offset}

`?limit=2&offset=1` asks for two rows, after the first one:

```text
GET /trains?limit=2&offset=1&fields=id,number
```

```json
{{#include ../queries-project/out/sample-pagination-offset.json}}
```

`next` is the offset of the next page (`null` on the last), `prev` the
offset of the previous one (`null` on the first; never below 0). The
limit follows the rules of a page size: 100 without one, cut down to the
maximum. A `limit` or an `offset` that is not a number is a 400, where a
page number that is not one gives the first page:

```text
GET /trains?offset=last
```

```json
{ "detail": "`offset` is how many rows to skip, from 0: `last` is not." }
```

This mode reads its page as pages do, with SQL's `LIMIT` and `OFFSET`.

## A cursor {#cursor}

A cursor resource answers no count and no page number: only the cursors
of the pages beside this one.

```text
GET /reservations?page_size=2&fields=id,code
```

```json
{{#include ../queries-project/out/sample-pagination-cursor.json}}
```

The client sends `next` back, as it was given, to read the next page:

```text
GET /reservations?page_size=2&fields=id,code&cursor=eyJvIjoiLWlkIiwi…
```

```json
{{#include ../queries-project/out/sample-pagination-cursor-next.json}}
```

and `prev` to go back. A client follows the pages: it cannot jump to page
40,000, and there is no last page. That is the price of the mode, and on
a large table it is not much of one: nobody reads page 40,000 by hand,
and an [export](exports.md) reads from the start.

### What a cursor holds

A cursor is base64url (the URL-safe alphabet, unpadded) of a small JSON:
the name of the ordering it was made for, the values of the ordering's
terms at the edge of the page, their kinds, and which way to read. The
`next` above reads:

```json
{{#include ../queries-project/out/sample-pagination-cursor-decoded.json}}
```

- `o`: the ordering, as the request wrote it (`?ordering=-created,code`),
  or the default's (`-id` here).
- `v`: the values of its terms on the last row of the page (for `prev`:
  the first row). The ordering ends with the primary key, so they name
  one row.
- `k`: one letter a value, its kind: `i` an integer, `f` a number, `t` a
  text (and choices, texts in SQL), `d` a date, `s` a moment (`timestamp
  with time zone`), `l` a local date and time, `u` a uuid, `n` a
  `numeric`, `b` a boolean, `e` a PostgreSQL enum's label.
- `d`: `n` reads the rows after the position, `p` those before it.

The client is not meant to read it, and it is not signed: a cursor
written by hand only moves the position, since its values are bound as
parameters of the query, never written into its SQL. A value that its
kind does not read, or that its column cannot take (a text where a date
is compared, a label its enum does not have), is a 400:

```json
{ "detail": "`cursor` is not one this list gave: send back a page's `next` or `prev` as it is, or start again without `cursor`." }
```

### The ordering goes with the cursor

`?ordering=` works as on any list, among the resource's ordering names
([Ordering](filters.md#ordering)). A cursor carries the ordering it was
made for: sent with another one, it would be the position of a row in
an order that is not the page's, so it is refused rather than followed
somewhere else:

```text
GET /reservations?ordering=code&cursor=eyJvIjoiLWlkIiwi…
```

```json
{{#include ../queries-project/out/sample-pagination-cursor-refused.json}}
```

Filters and search apply as usual: the cursor is only the position.

### How a page is read {#keyset}

A cursor's page is read by *keyset pagination* (also called seek
pagination): the rows after the position, in the ordering, the first
`page_size` of them. The query has no `OFFSET`: its cost is the cost of
the first page, at any depth, when an index serves the ordering.

The ordering always ends with the primary key ([Ordering](filters.md#ordering)):
its values name one row, and no row is read twice or skipped. For a
cursor, the key goes in the direction of the last term, so that `-date`
is `date DESC, id DESC`: one direction, which an index on `(date, id)`
serves read backwards.

When every term goes one way and none can be null, the condition is a
row comparison, which PostgreSQL reads from an index on those columns:

```rust,ignore
{{#include ../queries-project/src/pagination.rs:one-way}}
```

```sql
{{#include ../queries-project/out/pagination-one-way.sql}}
```

It reads Milano Centrale, Paris Montparnasse and Quimper, keys
`{{#include ../queries-project/out/pagination-one-way.txt}}`.

A list reads one row more than its page (`LIMIT 101` for a page of 100),
to know whether there is a next page, and does not send it.

**Mixed directions.** A row comparison cannot go two ways (`platforms`
descending, `name` ascending): the condition is spelt out, term by term.
The first term's bound comes first (`platforms <= $1`), for PostgreSQL to
start reading an index there:

```rust,ignore
{{#include ../queries-project/src/pagination.rs:mixed}}
```

```sql
{{#include ../queries-project/out/pagination-mixed.sql}}
```

It reads Rennes, Brest and Quimper (10, 6 and 4 platforms), keys
`{{#include ../queries-project/out/pagination-mixed.txt}}`.

**Nulls.** PostgreSQL puts the nulls last in an ascending order and first
in a descending one; a cursor's `ORDER BY` says it in words (`NULLS
FIRST`, `NULLS LAST`), which is the order an index keeps. After a value,
an ascending term also reads the nulls that come after it; after a null,
a descending term reads every value. The stations by opening date, the
newest first, after Brest, which never opened:

```rust,ignore
{{#include ../queries-project/src/pagination.rs:null}}
```

```sql
{{#include ../queries-project/out/pagination-null.sql}}
```

It reads Quimper and Toulouse (never opened either, after Brest by
name), then Milano, Rennes and Paris by their dates: keys
`{{#include ../queries-project/out/pagination-null.txt}}`. Whether a term
can be null is known from its column's type (`Option<Date>`), when
the code compiles.

**The page before.** `prev` reads the rows before the position: every
term reversed (`ASC` and `DESC`, `NULLS FIRST` and `NULLS LAST`), the
rows read backwards, then turned back, so the page reads in the list's
order:

```rust,ignore
{{#include ../queries-project/src/pagination.rs:before}}
```

```sql
{{#include ../queries-project/out/pagination-before.sql}}
```

Read backwards, Quimper then Brest (keys
`{{#include ../queries-project/out/pagination-before.txt}}`); the page
sends Brest, then Quimper.

The condition is [`zeste::api::pagination::beyond`], public: a query of
your own can be read by keyset too.

### What a cursor can follow {#what-a-cursor-can-follow}

A cursor follows columns: of the model, or of a model its keys point to
(a join, one row each). An ordering name that orders by an aggregate, an
annotation or an expression, or through a relation to many, has no
value to seek from in an index, and a cursor resource refuses it when the
code compiles:

```rust
#[derive(Resource)]
#[resource(model = City, path = "cities", out = CityOut, pagination = cursor)]
#[rule(anyone)]
#[ordering(by(name, bills = City::bills().count()), default("name"))]
pub struct CityResource;
```

```text
error: a cursor follows columns: this ordering name orders by a value computed (an aggregate, an annotation, an expression) or through a relation to many
```

The column is of a type the cursor holds: its value at the edge of the
page goes into the cursor, and comes back as a parameter of the next
page's query, where PostgreSQL compares it in the column's own order,
the order of `ORDER BY`:

| The column | Its kind | Compared as |
| --- | --- | --- |
| `i16`, `i32`, `i64`, `f32`, `f64`, `Decimal` | `i`, `f`, `n` | numbers |
| `bool` | `b` | `false` before `true` |
| `String`, a stored file's key | `t` | texts, by the column's collation |
| choices (`#[derive(TextChoices)]`) | `t` | texts: by their values (`large`, `medium`, `small`), not in the order the enum declares them |
| a PostgreSQL enum ([`EnumValue`](api:zeste::db::types::EnumValue)) | `e` | the enum: in the order its labels are declared (`CREATE TYPE … AS ENUM ('sad', 'ok', 'happy')`) |
| `Date`, `DateTime`, `Timestamp` | `d`, `l`, `s` | dates and times |
| `Uuid` | `u` | uuids |
| a typed key (`StationId`, `zeste::table_key!(..)`) | its raw key's | its raw key |

Each of them nullable too (`Option<…>`: the nulls placed as above). An
array, a geometry, JSON, a vector, a time of day, or a type of your own
has no kind: a cursor resource ordered by one does not compile either
([`CursorValue`](api:zeste::api::ordering::CursorValue) is what a type
needs):

```rust
#[derive(Resource)]
#[resource(model = Parcel, path = "parcels", out = ParcelOut, pagination = cursor)]
#[rule(anyone)]
#[ordering(by(id, tags), default("id"))]   // tags: Vec<String>
pub struct ParcelResource;
```

```text
error: a cursor cannot hold this ordering name's value: its column is of a type a cursor has no kind for
  |
  | #[ordering(by(id, tags), default("id"))]
  |                   ^^^^ `Vec<std::string::String>`: a type a cursor cannot hold
  = note: a cursor holds integers, numbers, numerics, booleans, texts, choices, PostgreSQL enums, dates, timestamps, uuids and keys of those: not an array, a geometry, JSON or a type of your own
  = note: order this resource by another column, or paginate it by pages or by limit and offset (`pagination = pages` or `pagination = limit_offset`)
```

What the derive cannot see is said by `zeste check`: a resource that takes
the cursor from the application's default (its ordering names' types are
known to the derive, which tells `zeste check`), and an ordering name
written as an `OrderItem` by hand (`Station::name().desc()`; its
column's SQL type is read in the schema, a type name zeste does not know
taken for an enum's):

```text
/places: the ordering name `events` orders by an aggregate, and the list is paginated by a cursor, which follows columns: order it by columns, or paginate it by pages or by limit and offset
/tagged: the ordering name `tags` orders by `tags`, of type `Vec<String>`, and the list is paginated by a cursor, which cannot hold it (it holds integers, numbers, numerics, booleans, texts, choices, enums, dates, timestamps, uuids): order it by another column, or paginate it by pages or by limit and offset
/tagged: the ordering name `data` orders by `data`, of type `jsonb`, and the list is paginated by a cursor, which cannot hold it (it holds integers, numbers, numerics, booleans, texts, choices, enums, dates, timestamps, uuids): order it by another column, or paginate it by pages or by limit and offset
```

A query an action paginates by a cursor ([`ctx.paginate`](#paginate))
is built when the action runs: neither the compiler nor `zeste check`
sees its ordering, and a term computed or of a type the cursor cannot
hold is a 500 at the first page that has a next one. Its tests find it.

### An index for the ordering {#index}

A cursor is fast only when an index reads the rows in the ordering's
order; without one, each page sorts every row the filters keep, as an
`OFFSET` would. `zeste check` warns when a cursor resource's default
ordering has no index of its model starting with its columns (the
primary key serves `-id`, the sample's reservations' default):

```text
warning: /events: a cursor follows `-day,name`, and no index of `paging_event` starts with (day, name): each page reads and sorts every row the filters keep. Add `#[index(on(day, name, id))]` to its model
```

The index is declared on the model ([Indexes](models/constraints.md)).
An ordering whose terms go both ways needs an index in those directions,
which `#[index(on(..))]` does not write: `zeste check` says so, and an
index written as SQL (`#[index(name = "…", sql = "…")]`) is taken as
the developer's answer. An ordering through a key (a column of another
table) cannot be served by an index of the model: `zeste check` says
that too.

## A filter that keeps few rows {#walk}

Every page, in every mode, is read by a query of this shape:

```sql
SELECT … WHERE kind = 7 ORDER BY id LIMIT 20
```

PostgreSQL has two ways to answer it. It can find the rows of kind 7 by
their index and sort them. Or it can **walk** the index of `id`, the
order asked, and stop at the twentieth row of kind 7. It believes the rows
found are spread evenly over the table, so it often walks. When they are
few, or all at the end (the newest kind, asked from the oldest row), the
walk reads the whole table. On three million rows, zeste's trials measured
1.1 s for a page that takes 0.2 ms the other way. Fresh statistics do not
cure it: how many rows match is well estimated, where they are is not.

A list says how long the walk may last:

```rust,ignore
#[derive(Resource)]
#[resource(model = Company, path = "companies", out = CompanyOut,
           filters = CompanyFilters, pagination = cursor, walk = "300ms")]
#[rule(anyone)]
pub struct CompanyResource;
```

1. The page is read as it would be without `walk`, for 300 ms at most (a
   [limit of time](limits.md#a-limit-for-some-statements) held by
   PostgreSQL).
2. Past it, the page is read again, its rows found first, then sorted,
   without a limit of its own.

The answer is the same either way: the same rows, in the same order. In
SQL, the second reading is
[`Query::found_first`](api:zeste::query::Query::found_first), which a query
of your own can call too:

```rust,ignore
{{#include ../queries-project/src/pagination.rs:found-first}}
```

```sql
{{#include ../queries-project/out/pagination-found-first.sql}}
```

What it costs, and what it does not:

- Two round trips to the database more for each page that has a filter (a
  search and a rule's own rows are filters too); none for a list read
  without any, whose first rows are the page.
- The time given is lost for a page that falls in the trap. A log line
  (`zeste::pagination`, at `debug`) says each one.
- The second reading sorts every row found. For a filter that keeps
  millions of rows, the walk is the good way, and ends in time; unless
  those rows are all far from the start. On three million rows read over
  HTTP, `walk = "50ms"` turned 708 ms into 54 ms for a filter that keeps
  1% of them, at the end, and 358 ms into 599 ms for one that keeps the
  last half.
- The exact count of a list by pages or offsets reads every row found, and
  has no limit: a large table wants `count = estimate`, `none`, or a
  cursor.

`walk` is said list by list, for the tables that are large: by default a
list reads its page once. A time that does not read (`"300"`, `"0ms"`)
does not compile, nor does `walk` with `pagination = none`. A page set
[`like`](pages/page-sets.md) the resource takes its `walk`;
`PageConfig::DEFAULT.walking(limit)` gives one to
[`ctx.paginate`](#paginate).

## No pagination {#none}

Some lists are short, and a front reads them whole: a tree of regions, the
providers of a form's drop-down, the users of a team. DRF serves them
with `pagination_class = None`, a bare array. zeste does too, with
`pagination = none`, and one thing more: the list says how many rows at
most it answers, `max_rows`. The sample's regions:

```rust
{{#include ../../sample/crates/network/network-api/src/regions.rs:unpaged}}
```

```text
GET /regions?fields=id,name
```

```json
[
  { "id": 1, "name": "France" },
  { "id": 2, "name": "Bretagne" },
  { "id": 3, "name": "Finistère" },
  { "id": 4, "name": "Occitanie" },
  { "id": 5, "name": "Italia" }
]
```

Filters, search, ordering, `fields`, the modes and the rules work as on
any list. `page`, `page_size`, `limit`, `offset` and `cursor` are not
its parameters: sent, they are ignored as any unknown one.

**The guard.** The rows are read in one query, `max_rows + 1` at most.
More than `max_rows` is never cut silently (a client reading an array
would not see it): it is a 400 that says how many and asks to filter,

```json
{ "detail": "5 rows: more than this list answers (2). Filter it." }
```

(the number counted when the application counts exactly, "More than 2
rows" otherwise), and a warning in the log (`zeste::pagination`) naming
the list, so a list outgrowing its guard is seen before a client meets
it. `max_rows` has no default: the developer says the size the list is
meant for.

- `pagination = none` without `max_rows` does not compile, nor does
  `max_rows` with another pagination, nor `count` (nothing is counted).
- The application's default can be none
  (`Application::pagination(Pagination::None)`): each resource that does
  not say its own pagination then needs `max_rows`. The derive cannot
  see the application, so `zeste check` says which one lacks it (and a
  `max_rows` the application's pages never read).
- `zeste dbcheck` warns of a list whose table PostgreSQL estimates larger
  than its `max_rows` (`pg_class.reltuples`): its unfiltered list is
  refused. An estimate, so a warning, never a failure.
- An [export](#exports) of such a list in xlsx reads the same rows,
  capped by `max_rows`; in CSV it is [streamed](exports.md#streamed),
  every row. A page asked of it is no page.
- In the OpenAPI document, its answer is an array of its output, and it
  has no pagination parameter.

It is not for lists that grow with use (orders, logs, the rows of a
year): those are paged, whatever the front does with them.

## Counting the rows {#count}

A list of pages or of offsets says how many rows the filters keep, and
counting them costs: `SELECT COUNT(*)` reads every one of them. On a
table of millions of rows, the count costs more than the page.
`#[resource(count = …)]` says how a resource counts, and
`Application::count(..)` the application's default:

| `count =` | What `nav` says | What it costs |
| --- | --- | --- |
| `exact` (the default) | `count`, `pages` | a `COUNT(*)` of the filtered rows, each request |
| `estimate` | `count`, `pages` as PostgreSQL estimates them, and `"estimate": true` | an `EXPLAIN` of the filtered query: no row read |
| `none` | `"count": null`, `"pages": null` | nothing |

The estimate is PostgreSQL's: the rows the planner expects of the filtered
query (`EXPLAIN (FORMAT JSON)`'s `Plan Rows`), from the table's
statistics (`ANALYZE`, which autovacuum runs). On a whole table it is
close (1,000,000 rows: an estimate of 1,000,000, under a millisecond); on
a plain filter, near (142,857 rows estimated 143,267); on joins and
expressions it is a guess. `nav` says it is one:

```json
{ "limit": 5, "offset": 20, "next": null, "prev": 15, "count": 23, "estimate": true }
```

Without an exact count, zeste does not know the last page: it reads one
row more than the page, so `next` is right, and `?page=last` is refused
when there is no count at all:

```json
{ "detail": "`page=last`: this list does not count its rows, so it has no last page; follow `next` from the first." }
```

With an estimate, `?page=last` is the estimated last page, and a page
past the end is empty (not the first page). A cursor never counts:
`count` on a cursor resource does not compile.

## What it costs, measured {#measured}

On a table of a million rows generated by zeste's tests (an index on
`(day, id)`, a page of 100 by `day`, through the test client; best of
three, PostgreSQL 18 on a laptop):

| Depth | Offset, exact count | Offset, estimated count | Cursor |
| --- | --- | --- | --- |
| 10 | 39.0 ms | 4.8 ms | 4.4 ms |
| 100,000 | 52.3 ms | 17.8 ms | 4.3 ms |
| 999,800 | 166.6 ms | 130.0 ms | 4.2 ms |

| Count | Exact | Estimate |
| --- | --- | --- |
| the whole table (1,000,000) | 37.4 ms | 0.95 ms (1,000,000) |
| `rank = 3` (142,857) | 42.2 ms | 1.1 ms (143,267) |

The offset grows with the depth, as PostgreSQL reads and drops every row
before the page; the cursor's page costs the same at any depth. The
exact count is most of the first page's cost.

On a real Django application's bills (5.2 million rows, 1.5 GB) and
their lines (56 million rows, 42 GB), ported to zeste for the trial and
paginated by a cursor, a page of 100 by the primary key, newest first:
the `OFFSET` as SQL alone (what Django's pages run, before their count),
the cursor through the whole API (the token checked, the rows
serialized, which is most of its 6 to 9 ms):

| Depth | Bills: `OFFSET` | Bills: cursor | Lines: `OFFSET` | Lines: cursor |
| --- | --- | --- | --- | --- |
| first page | 0.6 ms | 6.4 ms | 0.6 ms | 9.2 ms |
| 100,000 / 1,000,000 | 33.7 ms | 6.5 ms | 287 ms | 9.0 ms |
| 1,000,000 / 10,000,000 | 306 ms | 6.3 ms | 1.9 s | 9.6 ms |
| 2,500,000 / 28,000,000 | 1.0 s | 6.4 ms | 5.1 s | 8.9 ms |
| 5,000,000 / 55,000,000 | 1.7 s | 6.3 ms | 10.1 s | 9.0 ms |

By date, newest first (an index on the date alone; the rows of a day
sorted by key): 1.6 ms, 692 ms and 2.4 s by `OFFSET` at 0, 1 and 4
million rows; 8 to 10 ms by cursor at each.

And the count each page of Django's runs, against PostgreSQL's estimate:

| Count | Exact | Estimate |
| --- | --- | --- |
| the bills (5,155,161) | 258 ms | 0.47 ms (5,153,469) |
| the bills since 2025 (1,805,315) | 344 ms | 0.58 ms (1,790,553) |
| the lines (56,190,923) | 1.0 s | 0.66 ms (56,190,924) |

## Exports {#exports}

An [export](exports.md) in xlsx (`?format=xlsx`) reads every row of the
list, up to the resource's largest page (its `max_rows` [without
pagination](#none)), whatever its mode: one query from the start, in the
list's ordering, without an `OFFSET` and without a cursor to follow. A
list longer than that is a 400, which says how many rows when the list
counts them exactly. In CSV the list is [streamed](exports.md#streamed):
every row, by a cursor, not capped by the largest page. A request that
names a page (`page`, `page_size`, `limit`, `offset` or `cursor`)
exports that page, unless the list has none.

## A view's or an action's own list {#paginate}

An action or a view that answers a list of its own paginates it with
[`ctx.paginate`](api:zeste::api::Ctx::paginate): the page the request asks
for (its `ctx.params`), in the mode a [`PageConfig`](api:zeste::api::PageConfig)
says, in the same envelope. Its answer is a [`Page<T>`](api:zeste::api::Page),
which the OpenAPI document describes (its `nav` any mode's), and
`Page::map` turns its models into what the action sends:

```rust
{{#include ../../crates/zeste/tests/pagination.rs:paginate}}
```

The query's ordering is the page's, and the model's key closes it. With
`PageConfig::DEFAULT`, the mode and the count are the application's (a
`Page` is in the envelope: where the mode is none, it is one of pages). A
cursor carries the ordering's name, its terms as a list writes them
(`-rank` above, `place__name` through a key), and a cursor of another
ordering is the same 400 as a resource's. What the cursor can follow is
the same as a resource's, checked only when the action runs ([What a
cursor can follow](#what-a-cursor-can-follow)).

## In the OpenAPI document

Each list says its mode's parameters (`page` and `page_size`, `limit`
and `offset`, or `cursor` and `page_size`) and its `nav`: a component
per mode and count (`Nav`, `NavEstimated`, `NavUncounted`, `OffsetNav`,
`OffsetNavEstimated`, `OffsetNavUncounted`, `CursorNav`), and a page per
output and mode (`Page_of_StationOut`, `OffsetNav_page_of_TrainOut`,
`CursorNav_page_of_ReservationOut`). A list without pagination has no
pagination parameter, and answers an array of its output. The test
client holds each answer to it ([Testing](testing.md)).

## In tests

The test client's [`list::<R>()`](api:zeste::testing::Client::list) gives
a [`Page`](api:zeste::testing::Page), and `next()` and `prev()` ask for the
pages beside it, in the list's mode (the page number, the offset or the
cursor its `nav` gives), with the same filters and parameters:

```rust
{{#include ../../sample/tests/pagination.rs:client}}
```

## Coming from Django

| DRF | zeste |
| --- | --- |
| `PageNumberPagination`, `page_size_query_param`, `max_page_size` | `pagination = pages` (the default), `page_size`, `max_page_size` |
| `LimitOffsetPagination` | `pagination = limit_offset` |
| `CursorPagination`, `ordering = "-created"` | `pagination = cursor`, `#[ordering(.., default("-created"))]` |
| `pagination_class` on a view | `#[resource(pagination = …)]` |
| `pagination_class = None` | `pagination = none, max_rows = N`: a bare array, refused beyond `N` rows |
| `DEFAULT_PAGINATION_CLASS` | `Application::pagination(..)` |
| a paginator's `count` | `count = exact`; or `estimate`, `none`, which DRF does not have |
| `self.paginate_queryset(qs)` in a view | `ctx.paginate(query, config)` |

- DRF's `CursorPagination` orders by one field fixed by the view; zeste's
  cursor follows any of the resource's ordering names, mixed directions
  and nulls included, and refuses a cursor sent with another one.
- DRF's cursor holds an offset among equal values, which it reads again;
  zeste's ordering ends with the primary key, so its position names one
  row.
- DRF answers URLs; zeste answers the values to send back.

## Reference

### `#[resource(..)]` keys {#ref-resource}

| Key | Meaning |
| --- | --- |
| `pagination = pages` / `limit_offset` / `cursor` / `none` | The list's mode. The application's when not said ([`Application::pagination`](api:zeste::Application::pagination)), pages when neither says. |
| `max_rows = N` | Without pagination, the most rows the list answers: more is a 400. Required with `none` (and, for the application's default none, by `zeste check`); not with another pagination. |
| `count = exact` / `estimate` / `none` | How a list of pages or offsets counts its rows. The application's when not said ([`Application::count`](api:zeste::Application::count)), exact when neither says. Not with `cursor` nor `none`. |
| `page_size = N` | The default size of a page (100), in every mode. |
| `walk = "300ms"` | How long a page may be looked for along the index of its order; past it, its rows are found first, then sorted ([a filter that keeps few rows](#walk)). In milliseconds (`ms`) or seconds (`s`). No limit when not said. Not with `none`. |
| `max_page_size = N` | The largest page (50,000), in every mode. It also limits an [export](exports.md). |

### Query parameters {#ref-pages}

| Mode | Parameter | Meaning |
| --- | --- | --- |
| pages | `?page=N`, `?page=last` | The page; out of range or unreadable gives page 1; `last` refused without a count. |
| pages, cursor | `?page_size=N` | Rows a page, up to the maximum; unreadable gives the default. |
| limit/offset | `?limit=N` | Rows a page, from 1, up to the maximum; unreadable is a 400. |
| limit/offset | `?offset=N` | Rows skipped, from 0; unreadable is a 400. |
| cursor | `?cursor=…` | A page's `next` or `prev`; without it the first page; another ordering's, or unreadable, is a 400. |

### `nav` {#ref-nav}

| Mode | Keys |
| --- | --- |
| pages | `size`, `page`, `next`, `prev` (page numbers or null), `count`, `pages` (null without a count), `estimate` (true, only for an estimate) |
| limit/offset | `limit`, `offset`, `next`, `prev` (offsets or null), `count` (null without a count), `estimate` |
| cursor | `size`, `next`, `prev` (cursors or null) |
| none | no `nav`: the answer is an array |

### The 400s

| The answer says | Why |
| --- | --- |
| `` `page=last`: this list does not count its rows, so it has no last page; follow `next` from the first. `` | `count = none` |
| `` `limit` is how many rows a page holds, from 1 to 50000: `x` is not. `` | a limit that is not a number from 1 |
| `` `offset` is how many rows to skip, from 0: `x` is not. `` | an offset that is not a number |
| `` `cursor` is not one this list gave: send back a page's `next` or `prev` as it is, or start again without `cursor`. `` | a cursor that does not read, or whose values do not fit the ordering's columns |
| ``This cursor was given for the ordering `day`; the request asks for `-day`. Keep the ordering while following the cursors, or start again without `cursor`.`` | another ordering |
| `` 5 rows: more than this list answers (2). Filter it. `` | a list without pagination beyond its `max_rows`, or an export beyond its largest page ("More than 2 rows" when the list does not count exactly) |

### Types and functions

| Item | What it is |
| --- | --- |
| [`Pagination`](api:zeste::api::Pagination), [`Count`](api:zeste::api::Count) | The modes and the counts. |
| [`PageConfig`](api:zeste::api::PageConfig) | A resource's sizes, mode, count, `max_rows` and `walk` ([`Resource::PAGE`](api:zeste::api::Resource::PAGE)); `PageConfig::DEFAULT`, `.by(..)`, `.counted(..)`, `.walking(..)`. |
| [`Paging`](api:zeste::api::Paging) | The application's defaults, a service of each request. |
| [`Page`](api:zeste::api::Page), [`Nav`](api:zeste::api::Nav) | The answer, and its `nav`: [`PageNav`](api:zeste::api::PageNav), [`OffsetNav`](api:zeste::api::OffsetNav), [`CursorNav`](api:zeste::api::CursorNav). |
| [`Ctx::paginate`](api:zeste::api::Ctx::paginate) | A page of a query of your own. |
| [`zeste::api::pagination::beyond`] | The condition of the rows past a position, by keyset. |
| [`CursorValue`](api:zeste::api::ordering::CursorValue) | A column type a cursor holds: what an ordering name of a cursor resource is checked for. |
| [`Db::estimate`](api:zeste::prelude::Db::estimate) | PostgreSQL's estimate of a query's rows. |
| [`Application::pagination_problems`](api:zeste::Application::pagination_problems) | What `zeste check` says of the paginations. |
| [`Application::unpaged_lists`](api:zeste::Application::unpaged_lists) | The lists without pagination, their tables and `max_rows`: what `zeste dbcheck` compares. |
