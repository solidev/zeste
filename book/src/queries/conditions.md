# Conditions

`filter` keeps the rows that match a *condition*. This page shows how
conditions are written: comparisons on a path, `NULL`, lists of values,
and how conditions combine. It is the part of Django's documentation
called "field lookups", and the `Q` objects.

The examples run on the sample's data: six stations (Paris Montparnasse,
Rennes, Brest, Quimper, Toulouse Matabiau, Milano Centrale, ids 1 to 6)
and four journeys (`J100` to `J400`). Each shows the `WHERE` it writes,
and the rows it keeps.

## A comparison

```rust
{{#include ../../queries-project/src/conditions.rs:eq}}
```

```sql
{{#include ../../queries-project/out/conditions-eq.sql}}
```

`Station::status()` is a path to a column, and `.eq("open")` compares it
with a value. The result is a *condition*: a value of type [`Cond`](api:zeste::query::Cond), which
`filter` takes.

The comparisons are:

| Method | SQL | Django lookup |
| --- | --- | --- |
| `eq(v)` | `= v` | `exact` (the default) |
| `ne(v)` | `<> v` | `exclude(field=v)`, but see [`NULL`](#null) |
| `lt(v)`, `le(v)` | `< v`, `<= v` | `lt`, `lte` |
| `gt(v)`, `ge(v)` | `> v`, `>= v` | `gt`, `gte` |
| `in_(values)` | `IN (…)` | `in` |
| `is_null()`, `is_not_null()` | `IS NULL`, `IS NOT NULL` | `isnull=True`, `isnull=False` |
| `distinct_from(v)`, `not_distinct_from(v)` | `IS DISTINCT FROM v`, `IS NOT DISTINCT FROM v` | |

There is no `range` lookup: write `ge(a) & lt(b)`. Lookups on texts,
arrays and JSON (`icontains`, `contains`, `has_key`…) have a page of
their own: [Lookups](lookups.md).

## What a path compares with

A path compares with a value of its type, with another path, or with an
[expression](expressions.md):

```rust
{{#include ../../queries-project/src/conditions.rs:value}}
```

```sql
{{#include ../../queries-project/out/conditions-value.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-value.txt}}`.

```rust
{{#include ../../queries-project/src/conditions.rs:column}}
```

```sql
{{#include ../../queries-project/out/conditions-column.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/conditions-column.txt}}`.

```rust
{{#include ../../queries-project/src/conditions.rs:expression}}
```

```sql
{{#include ../../queries-project/out/conditions-expression.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-expression.txt}}`.

```rust
{{#include ../../queries-project/src/conditions.rs:function}}
```

```sql
{{#include ../../queries-project/out/conditions-function.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/conditions-function.txt}}`.

A number compared with a column is sent as a `bigint`,
`CAST($1 AS bigint)`, whatever the column's width: a number too large
for an `integer` column (an id in a URL) finds no row rather than being
an error of the driver, and the column's index is still used.

The types must agree, or the code does not compile:

```text
{{#include ../../queries-project/out/conditions-wrong-type.txt}}
```

What a column compares with:

| Column | Compares with |
| --- | --- |
| `i16`, `i32`, `i64` | an integer of any width, and a column or an expression of any integer width |
| a typed key (`StationId`) | a key of the same table, as a value or a column; a raw key (`3`, an `i64`, a raw key's column) ([Primary keys](../models/primary-keys.md#typed-keys)) |
| `f32`, `f64` | a float of either width, and a column or an expression of either |
| `String` | `&str`, `String` |
| `bool` | `bool` |
| `Date`, `Timestamp`, `DateTime` | a value of the same `jiff` type |
| `Vec<String>`, `Vec<i64>`… | a `Vec` of the same type |
| `Option<T>` | a `T`, or an `Option<T>` |
| an enum of choices | a variant of the enum: never a string ([Fields](../models/fields.md)) |
| a type of your own | a value of that type ([Types of your own](../models/custom-types.md)) |

A path has the width of its column (`Station::platforms()` is a
[`Path<i32>`](api:zeste::query::Path)), but compares with an `i64` value, or with a `bigint`
column, as SQL does:

```rust
{{#include ../../queries-project/src/conditions.rs:widths}}
```

```sql
{{#include ../../queries-project/out/conditions-widths.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-widths.txt}}`.

`Station::id()` is a typed key, a `Path<StationId>`: it compares with a
station's key, not with a count of platforms. `.raw()` gives its column
as the `bigint` it holds, when a comparison with a number is what you
mean.

### Dates and times

Dates compare like numbers. A day, from midnight to midnight:

```rust
{{#include ../../queries-project/src/conditions.rs:day}}
```

```sql
{{#include ../../queries-project/out/conditions-day.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/conditions-day.txt}}`.

Django's `__year`, `__month` or `__date` are methods of the path, then
compared ([Dates and times](dates.md)); a range of moments as above is
what an index on the column serves:

```rust
{{#include ../../queries-project/src/conditions.rs:month}}
```

```sql
{{#include ../../queries-project/out/conditions-month.sql}}
```

keeps the journeys `{{#include ../../queries-project/out/conditions-month.txt}}`.

A moment has no day by itself: it depends on the time zone. zeste reads
it at UTC unless `.in_zone(tz)` says where. Journey `J200` leaves on 1
May at 22:00 UTC, which is 2 May in Paris:

```rust
{{#include ../../queries-project/src/conditions.rs:zone}}
```

```text
{{#include ../../queries-project/out/conditions-zone.txt}}
```

## Combining conditions: `&`, `|`, `!`

Conditions combine with Rust's operators: `&` (and), `|` (or) and `!`
(not). They are Django's `Q` objects.

```rust
{{#include ../../queries-project/src/conditions.rs:and-or}}
```

```sql
{{#include ../../queries-project/out/conditions-and-or.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-and-or.txt}}`.

The parentheses in Rust are the parentheses in SQL: `&` binds tighter
than `|` in both, but write them when you mix the two.

```rust
{{#include ../../queries-project/src/conditions.rs:not}}
```

```sql
{{#include ../../queries-project/out/conditions-not.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-not.txt}}`.

Calling `filter` several times also combines with *and*:

```rust
{{#include ../../queries-project/src/conditions.rs:twice}}
```

```sql
{{#include ../../queries-project/out/conditions-twice.sql}}
```

This is the usual way to build a query step by step: a [scope](../models/scopes.md)
gives the base, each caller adds its filters.

Conditions are values too. A function can build one, and it can be
reused:

```rust
{{#include ../../queries-project/src/conditions.rs:reusable}}
```

```sql
{{#include ../../queries-project/out/conditions-reusable.sql}}
```

`Cond::Const(true)` and `Cond::Const(false)` are the conditions that
always and never match: a start for a condition built in a loop.

```rust
{{#include ../../queries-project/src/conditions.rs:loop}}
```

```sql
{{#include ../../queries-project/out/conditions-loop.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-loop.txt}}`.

(For this case, `in_` is shorter.)

## Lists of values: `in_`

```rust
{{#include ../../queries-project/src/conditions.rs:in}}
```

```sql
{{#include ../../queries-project/out/conditions-in.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-in.txt}}`.

`in_` takes anything that iterates over values of the path's type: an
array, a `Vec`, a range (`Station::id().in_(1..=10)`), an iterator
(`ids.iter().copied()`).

**An empty list matches nothing.** zeste writes `WHERE FALSE` rather than
`IN ()`, which is not valid SQL:

```rust
{{#include ../../queries-project/src/conditions.rs:in-empty}}
```

```sql
{{#include ../../queries-project/out/conditions-in-empty.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-in-empty.txt}}`.

**A long list is one parameter.** PostgreSQL takes at most 65,535
parameters in one statement, and a real application goes past it (the
ids of 70,000 places on a map). Beyond 1,000 values, zeste sends the list
as **one** array parameter:

```rust
{{#include ../../queries-project/src/conditions.rs:in-long}}
```

```sql
{{#include ../../queries-project/out/conditions-in-long.txt}}
```

This holds for literals of one kind (numbers, texts, dates, moments,
decimals, a type of your own); a list that holds a null or a column keeps
its `IN`. You have nothing to do ([Limits](../limits.md)).

For a list that comes from another query, use a
[sub-query](subqueries.md#a-list-in_sub): `Station::id().in_sub(…)`.

## NULL {#null}

SQL has a third truth value: *unknown*. Any comparison with `NULL` is
unknown, and `WHERE` keeps only the rows where the condition is *true*.
zeste writes the SQL you ask for, so you meet these rules directly. Here
they are, with the sample's stations: Brest, Quimper and Toulouse have no
opening date (`opened` is `NULL`); only Paris and Rennes have a manager
(`manager_id` is 2), the four others have none.

### Testing for NULL: `is_null`

```rust
{{#include ../../queries-project/src/conditions.rs:is-null}}
```

```sql
{{#include ../../queries-project/out/conditions-is-null.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-is-null.txt}}`, and `is_not_null` the
stations `{{#include ../../queries-project/out/conditions-is-not-null.txt}}`. This is Django's
`opened__isnull=True`.

### `eq(None)` is `IS NULL`

```rust
{{#include ../../queries-project/src/conditions.rs:eq-none}}
```

```sql
{{#include ../../queries-project/out/conditions-eq-none.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-eq-none.txt}}`.

As Django turns `filter(opened=None)` into `IS NULL`, zeste turns
`eq(None)` into `IS NULL` and `ne(None)` into `IS NOT NULL`: a variable
that is `None` looks for the empty column. With `Some(value)`, it is the
ordinary comparison. Any other comparison with `None` (`lt(None)`) is
never true in SQL, and is refused when the SQL is built.

### `ne` leaves out the NULLs

```rust
{{#include ../../queries-project/src/conditions.rs:ne}}
```

```sql
{{#include ../../queries-project/out/conditions-ne.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-ne.txt}}`.

No row! The four stations without a manager are not "not managed by 2":
for SQL, `NULL <> 2` is unknown, so they go. Django's
`exclude(manager=2)` keeps them. To keep them in zeste, say that `NULL` is
different from 2:

```rust
{{#include ../../queries-project/src/conditions.rs:distinct-from}}
```

```sql
{{#include ../../queries-project/out/conditions-distinct-from.sql}}
```

keeps the stations `{{#include ../../queries-project/out/conditions-distinct-from.txt}}`.

or use [`exclude`](relations.md#exclude-and-not), which keeps the rows
where the condition is false *or unknown*.

> **Coming from Django:** `exclude(field=v)` and `ne(v)` are not the same
> on a nullable column. `exclude` keeps the rows where the column is
> `NULL`; `ne` does not.

### Comparing with a value that may be None

`distinct_from` and `not_distinct_from` treat `NULL` as an ordinary
value: two `NULL`s are equal, and `NULL` differs from everything else.
They are what you want when the value comes from the program and may be
`None`:

```rust
{{#include ../../queries-project/src/conditions.rs:same-opening}}
```

`same_opening(None)` writes:

```sql
{{#include ../../queries-project/out/conditions-same-opening.sql}}
```

and keeps the stations `{{#include ../../queries-project/out/conditions-same-opening.txt}}`.

### Summary

| You want | Write | Not |
| --- | --- | --- |
| the column is empty | `is_null()`, or `eq(None)` | |
| the column has a value | `is_not_null()`, or `ne(None)` | |
| the column is not 2, empty included | `distinct_from(2)`, or `exclude(eq(2))` | `ne(2)` |
| the column equals a value that may be `None` | `not_distinct_from(value)` | `eq(value)` |

A comparison through a nullable foreign key has the same rules: see
[Relations](relations.md#which-join).

## Conditions are checked against the query's model

A path belongs to a model. A condition on another model than the query's
is refused when the SQL is built (by `to_sql`, or by the [`Db`](api:zeste::db::Db) before it
sends anything):

```rust
{{#include ../../queries-project/src/conditions.rs:other-model}}
```

```text
{{#include ../../queries-project/out/conditions-other-model.txt}}
```

To reach another model, go through a relation
(`Journey::origin().city()`), or use a [sub-query](subqueries.md). This
mistake is found when the query first runs, not when the code compiles: a
path's type says what it holds, not whose column it is.

Next: [Lookups on texts, arrays and JSON](lookups.md).
