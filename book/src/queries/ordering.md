# Ordering and pages

A list is read in an order, and often one page at a time. Django says the
order with `order_by("city", "-name")`, a default with `Meta.ordering`,
and a page with a slice, `qs[20:40]`. zeste has `order_by`, `limit` and
`offset`, and no default: a query has the order you give it. The
examples run on the sample's six stations.

## `order_by`

```rust
{{#include ../../queries-project/src/ordering.rs:order-by}}
```

```sql
{{#include ../../queries-project/out/ordering-order-by.sql}}
```

gives the stations `{{#include ../../queries-project/out/ordering-order-by.txt}}`.

`order_by` takes a list of *order items*: a path (or an expression)
followed by `.asc()` or `.desc()`. This is Django's
`order_by("city", "-name")`.

There is **no default order**. A model has no `Meta.ordering`, so a query
without `order_by` comes back in whatever order PostgreSQL finds
convenient, which can change from one run to the next. Order every query
whose order matters.

> **Coming from Django:** a [resource](../resources.md) says its default
> order with `#[ordering(.., default("name"))]`, and always ends it with
> the primary key ([Filters](../filters.md)). In your own queries, the
> order is yours to give.

## Adding to the order, or replacing it

`order_by` **adds** to the order the query already has. `reorder`
**replaces** it:

```rust
{{#include ../../queries-project/src/ordering.rs:reorder}}
```

```sql
{{#include ../../queries-project/out/ordering-reorder.sql}}
```

gives the stations `{{#include ../../queries-project/out/ordering-reorder.txt}}`.

Django's `order_by` replaces; zeste's `order_by` adds, so that a scope can
give an order and a caller can refine it (`order_by([…id().asc()])` to
break ties). Use `reorder` when a caller must impose its own.

## What can order

Any path or expression:

```rust
{{#include ../../queries-project/src/ordering.rs:relation}}
```

```sql
{{#include ../../queries-project/out/ordering-relation.sql}}
```

gives the stations `{{#include ../../queries-project/out/ordering-relation.txt}}`.

```rust
{{#include ../../queries-project/src/ordering.rs:expression}}
```

```sql
{{#include ../../queries-project/out/ordering-expression.sql}}
```

gives the stations `{{#include ../../queries-project/out/ordering-expression.txt}}`.

```rust
{{#include ../../queries-project/src/ordering.rs:aggregate}}
```

```sql
{{#include ../../queries-project/out/ordering-aggregate.sql}}
```

gives the stations `{{#include ../../queries-project/out/ordering-aggregate.txt}}`.

Ordering by an aggregate is what Django does with
`annotate(n=Count("departures")).order_by("-n")`. On a large table, add
`.grouped()` to the relation ([Aggregates](aggregates.md#per-row-or-for-every-row-at-once-grouped)).

## NULLs in the order

PostgreSQL puts `NULL`s **last** in an ascending order, and first in a
descending one:

```rust
{{#include ../../queries-project/src/ordering.rs:nulls}}
```

```sql
{{#include ../../queries-project/out/ordering-nulls.sql}}
```

gives the stations `{{#include ../../queries-project/out/ordering-nulls.txt}}`.

Paris (1840), Rennes (1857) and Milano (1931) come first, then the three
stations without a date.

To choose, say it on the order item: `.nulls_last()` or `.nulls_first()`
writes `NULLS LAST` or `NULLS FIRST`, Django's `asc(nulls_last=True)`:

```rust
.order_by([Station::opened().desc().nulls_last()])   // "opened" DESC NULLS LAST
```

Or order by an expression:
`func::coalesce((Station::opened(), some_date))` puts the stations without
a date where that date would be ([Expressions](expressions.md)).

## Ties

Rows that have the same values for every item of the order come in any
order. When the order decides what a page holds, end it with something
unique, usually the key:

```rust
.order_by([Station::city().asc(), Station::id().asc()])
```

Without it, two pages of the same list may show the same row, and another
row on neither.

## One row per key: `distinct_on` {#distinct-on}

```rust
{{#include ../../queries-project/src/ordering.rs:distinct-on}}
```

```sql
SELECT DISTINCT ON ("t0"."region_id") "t0"."id", …
FROM "network_station" AS "t0"
{{#include ../../queries-project/out/ordering-distinct-on.sql}}
```

```text
{{#include ../../queries-project/out/ordering-distinct-on.txt}}
```

[`distinct_on(keys)`](api:zeste::query::Query::distinct_on) keeps one
row per value of the keys: the first in the query's order (PostgreSQL's
`DISTINCT ON`, Django's `.distinct("region")`). Brest and Quimper share a
region: Brest, with more platforms, is kept. Several keys are a tuple,
`.distinct_on((Station::region_id(), Station::city()))`.

**The order starts with the keys**, in any order and direction, then
says which row of each is the first. PostgreSQL refuses another order;
zeste says it before the query is sent:

```rust
{{#include ../../queries-project/src/ordering.rs:distinct-on-refused}}
```

```text
{{#include ../../queries-project/out/ordering-distinct-on-refused.txt}}
```

A query that has no order is ordered by the keys (one row per key, which
one unsaid).

## Pages: `limit` and `offset`

```rust
{{#include ../../queries-project/src/ordering.rs:page}}
```

```sql
{{#include ../../queries-project/out/ordering-page.sql}}
```

gives the stations `{{#include ../../queries-project/out/ordering-page.txt}}`.

The third and fourth, by city. This is Django's
`qs[2:4]`. `limit` and `offset` take a `u64`.

`db.count(&q)` leaves out the order, the limit and the offset: it counts
what the filters keep, which is what a page of results needs beside it.

```rust
let page = 3;
let size = 20;
let q = Query::<Station>::new().filter(…).order_by([Station::name().asc(), Station::id().asc()]);
let total = db.count(&q).await?;
let rows = db.all(&q.offset((page - 1) * size).limit(size)).await?;
```

A [resource](../resources.md) does all this for its lists, with `?page=`
and `?page_size=`.

`OFFSET` reads and skips the rows before the page. Deep pages of a large
table are slow; to walk a whole table, filter on the key instead
(`Station::id().gt(last_seen)`) and order by it.

Next: [Choosing the columns](selecting.md).
