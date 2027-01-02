# Sub-queries

A query can be used inside another one: as a condition ("there is a
journey that leaves from this station"), as a value ("the station of this
journey's last stop"), or as a list ("the stations some planned journey
leaves from"). This is Django's `Exists`, `Subquery` and `OuterRef`.

[Many relations](relations.md#many-relations-exists) and
[aggregates](aggregates.md) already write sub-queries for you. Write
your own when the relation you need is not declared, when the condition
is not along a relation, or when you need a value of one particular
related row.

| You want | zeste | SQL | Django |
| --- | --- | --- | --- |
| a condition: some row exists | `query.exists()` | `EXISTS (…)` | `Exists(qs)` |
| a value from one row | `query.limit(1).scalar(value)` | `(SELECT value … LIMIT 1)` | `Subquery(qs.values("x")[:1])` |
| an aggregate as a value | `query.scalar(func::max(…))` | `(SELECT MAX(…) …)` | `Subquery(qs.annotate(…).values(…))` |
| a number of rows as a value | `query.scalar_count()` | `(SELECT COUNT(*) …)` | `Subquery(… Count …)` |
| a list | `path.in_sub(query.select(col))` | `IN (SELECT col …)` | `field__in=qs.values("col")` |
| the row of the query around | `Model::col().outer()` | the outer table's column | `OuterRef("col")` |

## A condition: `exists`

```rust
{{#include ../../queries-project/src/subqueries.rs:exists}}
```

```sql
{{#include ../../queries-project/out/subqueries-exists.sql}}
```

keeps the stations `{{#include ../../queries-project/out/subqueries-exists.txt}}`.

Two new pieces:

- **`.exists()`** turns a query into a condition: `EXISTS (…)`. It is
  true when the query finds at least one row.
- **`.outer()`** on a path means "the column of the query *around* this
  one": here, the station being tested. It is Django's `OuterRef("id")`.
  A station is no column of the journeys, so `Station::id()` alone would
  mean the same here ([below](#without-outer)); `.outer()` says it.

The opposite is `!`:

```rust
{{#include ../../queries-project/src/subqueries.rs:not-exists}}
```

```sql
{{#include ../../queries-project/out/subqueries-not-exists.sql}}
```

keeps the stations `{{#include ../../queries-project/out/subqueries-not-exists.txt}}`.

This example is what `Station::departures().any(|_| Cond::Const(true))`
writes: the sample declares the relation (`reverse = departures` on the
journey's key), and the relation reads better. Use the relation when it
exists; write the sub-query when it does not, or when the condition is
not an equality of keys.

### How `outer()` finds its query

`.outer()` refers to the **nearest enclosing query on that column's
table**, however many queries out. So it works two levels down:

```rust
{{#include ../../queries-project/src/subqueries.rs:two-levels}}
```

```sql
{{#include ../../queries-project/out/subqueries-two-levels.sql}}
```

keeps the stations `{{#include ../../queries-project/out/subqueries-two-levels.txt}}`.

`Journey::id().outer()` is the journey of the middle query, and
`Station::id().outer()` the station of the outermost one.

It works even when both queries are on the **same table**: inside a
sub-query on wagons, `Wagon::train_id().outer()` is the wagon of the
outer query.

```rust
{{#include ../../queries-project/src/subqueries.rs:same-table}}
```

```sql
{{#include ../../queries-project/out/subqueries-same-table.sql}}
```

keeps the wagons `{{#include ../../queries-project/out/subqueries-same-table.txt}}`.

### Without `outer()` {#without-outer}

A column of a table that is not the sub-query's, and is that of a query
around it, is read there, in the nearest one: as in SQL, `.outer()` is
needed only when **both queries are on the same table**, where the column
alone is the sub-query's own.

So a condition written once in a function serves in both places, in a
query on its table and in a sub-query of it:

```rust
/// A station that is open, in a country of ours.
fn in_service() -> Cond {
    Station::is_open().eq(true) & Station::country().code().eq("FR")
}

Query::<Station>::new().filter(in_service());
Query::<Station>::new().filter(
    Query::<Journey>::new()
        .filter(Journey::origin_id().eq(Station::id().outer()))
        .filter(Journey::is_night().eq(true) | in_service())
        .exists(),
);
```

A column of a table that no query around is on is refused when the query
is written, in words: "the path to `name` starts from `author` but the
query is on `book`, and no query around it is on `author`".

## A value: `scalar`

`query.scalar(value)` turns a query into a **value**: the query must give
at most one row, and `value` is what it selects. With no row, the value is
`NULL`.

### A value of the latest related row

The station of each journey's last stop: order the stops, keep one, read
its station.

```rust
{{#include ../../queries-project/src/subqueries.rs:last-stop}}
```

```sql
{{#include ../../queries-project/out/subqueries-last-stop.sql}}
```

```text
{{#include ../../queries-project/out/subqueries-last-stop.txt}}
```

This is the classic Django pattern
`annotate(last=Subquery(Stop.objects.filter(journey=OuterRef("pk")).order_by("-rank").values("station")[:1]))`.

- `scalar` takes an **expression**: `.expr()` turns the path into one.
- **`limit(1)` is needed** when several rows could match: a scalar
  sub-query that returns two rows is an error in PostgreSQL ("more than
  one row returned by a subquery").
- Journey 4 has no stop, so its value is `NULL`: read it as an `Option`.

### An aggregate as a value

```rust
{{#include ../../queries-project/src/subqueries.rs:aggregate}}
```

```text
{{#include ../../queries-project/out/subqueries-aggregate.txt}}
```

An aggregate always gives one row, so no `limit` is needed. (When the
relation is declared, `Train::wagons().rows().max(|w| w.capacity())`
says the same: [Aggregates](aggregates.md).)

### A count as a value: `scalar_count`

```rust
{{#include ../../queries-project/src/subqueries.rs:count}}
```

```sql
{{#include ../../queries-project/out/subqueries-count.sql}}
```

```text
{{#include ../../queries-project/out/subqueries-count.txt}}
```

and `busy` keeps the journey `{{#include ../../queries-project/out/subqueries-count-filter.txt}}`.

### Using a value

A scalar sub-query is an expression like any other: it is selected,
compared, ordered by, and combined with arithmetic. Give it a name with
`as_` when you select it and another query must read it by name.

## A list: `in_sub`

`path.in_sub(query)` is `IN (SELECT …)`. The query must select **one**
column:

```rust
{{#include ../../queries-project/src/subqueries.rs:in-sub}}
```

```sql
{{#include ../../queries-project/out/subqueries-in-sub.sql}}
```

keeps the stations `{{#include ../../queries-project/out/subqueries-in-sub.txt}}`.

This is Django's `filter(id__in=Journey.objects.filter(…).values("origin_id"))`.
The sub-query is not correlated: it does not need `outer()`, and
PostgreSQL runs it once.

`in_sub` takes anything that turns into a [`Select`](api:zeste::query::Select): a query with one
selected column, a [tree walk](trees.md) (`Region::subtree(2)`), a
[CTE](ctes-and-unions.md)'s `select("col")`.

An [update or a delete through a relation](writing.md#through-a-relation)
is written with a plain filter: zeste writes this `IN (SELECT …)` itself.

## `exists`, `in_sub` or a relation?

| Situation | Write |
| --- | --- |
| the relation is declared | the relation: `Station::departures().any(…)`, `.count()` |
| "some row of another table points here" | `exists()` with `outer()` |
| "the key is in this list of keys" | `in_sub` |
| a value of one related row | `scalar` with `order_by` and `limit(1)` |
| a count or sum as a value | the relation's aggregate, or `scalar_count`, `scalar(func::…)` |

`EXISTS` and `IN (SELECT …)` usually give the same plan in PostgreSQL.
Choose the one that reads best.

Next: [Loading related rows](loading.md).
