# Following relations

Filters rarely stay on one table. "The journeys that leave from Paris",
"the stations managed by sam", "the journeys that stop at Rennes": each
follows a relation. This page shows how, in two parts:

- relations to **one** row (a foreign key): they are joined;
- relations to **many** rows (the other side of a key, a many-to-many
  relation): they are `EXISTS` sub-queries.

The difference is the most important thing to understand about zeste's
queries, so the page takes its time. The examples run on the sample's
data; each shows the `FROM` and the `WHERE` it writes, and what it keeps.

## Relations to one row: a foreign key

A relation is a path, and the columns of the related row are reached
through it:

```rust
{{#include ../../queries-project/src/relations.rs:origin}}
```

```sql
{{#include ../../queries-project/out/relations-origin.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/relations-origin.txt}}`.

This is Django's `filter(origin__city="Paris")`. zeste writes the join
the path needs: you never write a join along a relation, and there is no
`select_related` to add for a filter.

Paths go as far as the relations do (`Journey::destination().region().name()`
is two relations away), and several paths share their joins. This query
filters on the origin twice and on the destination's region:

```rust
{{#include ../../queries-project/src/relations.rs:shared}}
```

```sql
{{#include ../../queries-project/out/relations-shared.sql}}
```

The stations are joined once as `origin`, once as `destination`, and the
region once, named after the path that leads to it
(`destination__region`, as Django would spell the lookup).

```d2 title="Three paths, three joins: the two paths through origin share its join"
direction: right
paths: "the paths" {
  grid-columns: 1
  p1: "Journey::origin().city()"
  p2: "Journey::origin().code()"
  p3: "Journey::destination().region().name()"
}
t0: "t0\ntimetable_journey"
origin: "origin\nnetwork_station"
destination: "destination\nnetwork_station"
region: "destination__region\nnetwork_region"
t0 -> origin: "INNER JOIN: origin_id"
t0 -> destination: "INNER JOIN: destination_id"
destination -> region: "INNER JOIN: region_id"
paths.p1 -> origin: {style.stroke-dash: 3}
paths.p2 -> origin: {style.stroke-dash: 3}
paths.p3 -> region: {style.stroke-dash: 3}
```

### Which join {#which-join}

zeste chooses between an `INNER JOIN` and a `LEFT JOIN` so that no row is
lost by mistake:

- **`INNER JOIN`** when it is safe: the foreign key cannot be `NULL`, or
  a condition in the main `AND` of the query needs the related row anyway.
- **`LEFT JOIN`** otherwise: under an `OR` or a `NOT`, a nullable key keeps
  the rows that have no related row.

A journey's driver is a nullable key (journey 4 has none). In the main
`AND`, an inner join is right, since a journey without a driver cannot
match anyway:

```rust
{{#include ../../queries-project/src/relations.rs:inner}}
```

```sql
{{#include ../../queries-project/out/relations-inner.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/relations-inner.txt}}`.

Under an `OR`, an inner join would lose journey 4, which matches the
other side of the `OR`:

```rust
{{#include ../../queries-project/src/relations.rs:left}}
```

```sql
{{#include ../../queries-project/out/relations-left.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/relations-left.txt}}`.

You do not choose; you only need to know that the result is the one you
would expect from the condition.

### Relations declared in another crate

A relation that another crate declares (`reverse = …` on its foreign key,
or a relation declared apart, [`zeste::relations!`]) comes as a trait of
that crate. Import it, and the relation is followed like any other:

```rust
{{#include ../../queries-project/src/relations.rs:other-crate}}
```

```sql
{{#include ../../queries-project/out/relations-other-crate.sql}}
```

The first keeps the stations `{{#include ../../queries-project/out/relations-other-crate.txt}}`, the second the journeys
`{{#include ../../queries-project/out/relations-other-crate-path.txt}}`. `StationManager` gives `Station::manager()`;
`StationPathManager` gives `.manager()` on a path that ends at a station
(`Journey::origin()`). The compiler names the trait to import when you
forget it ([Reverse relations](../models/relations.md)).

## Relations to many rows: `EXISTS` {#many-relations-exists}

A journey has several stops, a station several departures, a user several
groups. Such a relation is **never joined** in a filter. A filter through
it is an `EXISTS` sub-query:

```rust
{{#include ../../queries-project/src/relations.rs:any}}
```

```sql
{{#include ../../queries-project/out/relations-any.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/relations-any.txt}}`.

`any` takes a closure, which receives a path to the related row (here a
stop) and returns a condition on it.

### Why not a join

In Django, `Journey.objects.filter(stops__station=2)` is a join. A journey
with two stops at Rennes comes back twice, and you add `.distinct()`.
Worse, a second filter on the same relation may join it a second time,
and counts and sums over the result are multiplied.

An `EXISTS` asks "is there at least one such stop?". A journey is listed
once, however many of its stops match. There is no `.distinct()` to add,
and none to forget.

> **Coming from Django:** a zeste query on a model always gives each of
> its rows at most once. Only a [union](ctes-and-unions.md) or a
> [grouped query](aggregates.md#grouped-queries-group_by-and-having) can
> change that, and you write them on purpose.

### Conditions on the same related row

Conditions that must hold on **the same** related row go in one `any`:

```rust
{{#include ../../queries-project/src/relations.rs:same-row}}
```

```sql
{{#include ../../queries-project/out/relations-same-row.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/relations-same-row.txt}}`.

### Conditions on any related rows

A path through a many relation can also be written directly in a
condition, without `any`. Each such condition is then its own `EXISTS`,
on a related row of its own:

```rust
{{#include ../../queries-project/src/relations.rs:any-rows}}
```

```sql
{{#include ../../queries-project/out/relations-any-rows.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/relations-any-rows.txt}}`.

This is what Django does with two chained `filter()` calls on a
multi-valued relation. With the sample's data the two queries give the
same journeys, because each has one stop at Rennes; with more stops they
would differ.

| You mean | Write |
| --- | --- |
| one related row matches all the conditions | `rel().any(\|r\| a & b)` |
| each condition is matched by some related row | `rel().a()…` and `rel().b()…` in separate conditions |

### No related row at all

`!any(..)` is "there is no such related row". The journeys that stop
nowhere:

```rust
{{#include ../../queries-project/src/relations.rs:none}}
```

```sql
{{#include ../../queries-project/out/relations-none.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/relations-none.txt}}`.

(`Journey::stops().count().eq(0)` says the same with a count:
[Aggregates](aggregates.md).)

`is_null` through a many relation is ambiguous: does
`Journey::stops().arrives_at().is_null()` mean "a stop without an arrival
time" or "no stop"? It does not compile: a path through a relation to
many knows it, and the error says what to write instead:

```rust
{{#include ../../queries-project/src/relations.rs:ambiguous}}
```

```text
error[E0277]: `is_null` through a relation to many is ambiguous
   = note: say which: `!rel().any(|r| r.col().is_not_null())` (no row has a value), or `rel().any(|r| r.col().is_null())` (some row has none)
```

### Going further from the related row

Inside `any`, the related row's own relations can be followed: joined
when they lead to one row, nested `EXISTS` when they lead to many.

```rust
{{#include ../../queries-project/src/relations.rs:further}}
```

```sql
{{#include ../../queries-project/out/relations-further.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/relations-further.txt}}`.

```rust
{{#include ../../queries-project/src/relations.rs:nested}}
```

```sql
{{#include ../../queries-project/out/relations-nested.sql}}
```

keeps the stations `{{#include ../../queries-project/out/relations-nested.txt}}`.

### One condition, on the model and through a relation {#one-condition}

A condition that serves the stations and what leads to one is a function
on their path, `StationPath`. Every relation that ends at a station gives
one, and `StationPath::root()` is the station itself:

```rust
{{#include ../../queries-project/src/relations.rs:either}}

{{#include ../../queries-project/src/relations.rs:either-used}}
```

On the station, then on a journey's origin:

```sql
{{#include ../../queries-project/out/relations-either.sql}}
```

```sql
{{#include ../../queries-project/out/relations-either-origin.sql}}
```

`Journey::origin()` is a `StationPath` because a journey always has an
origin. A nullable key gives a `StationPath<Null>`: to take both, the
function is generic,
`fn is_hub<N: zeste::query::Nullity>(station: &StationPath<N>) -> Cond`.

### Many-to-many relations

A many-to-many relation is a many relation like the others. The link
table is joined inside the `EXISTS`:

```rust
{{#include ../../queries-project/src/relations.rs:m2m}}
```

```sql
{{#include ../../queries-project/out/relations-m2m.sql}}
```

keeps the users `{{#include ../../queries-project/out/relations-m2m.txt}}`.

(user 4 is bob, a driver.)

## Excluding rows: `exclude` and `!` {#exclude-and-not}

`exclude(cond)` and `filter(!cond)` look the same. They differ, on
purpose, where a value is unknown (`NULL`, or no related row):

```rust
{{#include ../../queries-project/src/relations.rs:exclude}}
```

```sql
{{#include ../../queries-project/out/relations-exclude.sql}}
```

```sql
{{#include ../../queries-project/out/relations-negated.sql}}
```

`exclude` keeps the stations `{{#include ../../queries-project/out/relations-exclude.txt}}`, and `filter(!…)` keeps
`{{#include ../../queries-project/out/relations-negated.txt}}`: none. Stations 1 and 2 are managed by sam; 3 to 6 have no
manager at all.

- `exclude` is **Django's**: it keeps the rows where the condition is
  false **or unknown**. A station without a manager is "not managed by
  sam", so it stays. It is written `(…) IS NOT TRUE`.
- `filter(!cond)` is **SQL's** `NOT`: for a station without a manager,
  `username = 'sam'` is unknown, and so is its negation, so the row goes.

Use `exclude` when you think "everything but…", which is nearly always.

`exclude` can be called several times; each call adds its condition:

```rust
{{#include ../../queries-project/src/relations.rs:exclude-twice}}
```

```sql
{{#include ../../queries-project/out/relations-exclude-twice.sql}}
```

keeps the stations `{{#include ../../queries-project/out/relations-exclude-twice.txt}}`.

Through a many relation, `exclude` becomes `NOT EXISTS`:

```rust
{{#include ../../queries-project/src/relations.rs:exclude-many}}
```

```sql
{{#include ../../queries-project/out/relations-exclude-many.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/relations-exclude-many.txt}}`.

those that do not stop at Rennes.

## Summary

| Relation | In a filter | Example |
| --- | --- | --- |
| foreign key (to one row) | a join, `INNER` or `LEFT` | `Journey::origin().city().eq("Paris")` |
| reverse of a key, many-to-many (to many rows) | an `EXISTS` | `Journey::stops().any(\|s\| …)` |
| no related row | a `NOT EXISTS` | `!Journey::stops().any(…)`, `exclude(…)` |
| a relation of another crate | import its trait | `use network_shared::relations::StationManager as _;` |

To *count* or *sum* the related rows, see [Aggregates](aggregates.md). To
*read* them, see [Loading related rows](loading.md).

Next: [Ordering and pages](ordering.md).
