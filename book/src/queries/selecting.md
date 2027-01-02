# Choosing the columns

A query reads models: every column of the table, into the struct. Often
you need less, or something else: two columns for a list, a value of a
related row, a computed value. This page shows how to choose what is read.

## `select` and `rows`

```rust
{{#include ../../queries-project/src/selecting.rs:values-list}}
```

```sql
{{#include ../../queries-project/out/selecting-values-list.sql}}
```

```text
{{#include ../../queries-project/out/selecting-values-list.txt}}
```

This is Django's `values_list("code", "origin__city",
"destination__region__name")`. Two steps:

1. **`select(…)`** says what to read: one path or expression, or a tuple
   of them. The joins the paths need are added, as for a filter.
2. **`db.rows(&query)`** reads each row as a tuple, one element per
   column, each of the type its column gives: here a
   `Vec<(String, String, String)>`, which you do not write (below, [What
   a row is read as](#reading-the-values)).

The query keeps its filters, its order and its page: `select` only
changes what is read.

### A tuple, or a struct of your own {#rows-with-names}

A row is read in one of two forms, and you choose:

- **a tuple**, as above: nothing to declare, the columns written where
  the query is, as Django's `values_list`. Up to **twelve** columns.
- **a struct that derives [`Row`](api:zeste::Row)** ([Rows of your own](rows.md)): its
  fields say where their columns come from, and
  `.select(StationSheet::columns())` reads each row as a `StationSheet`.
  Its fields have names (`sheet.opened` rather than `row.7`), it has no
  limit of columns, it can be passed around and returned, and it can be
  an [action's answer](../actions.md#what-it-answers).

Both are checked the same way when the code compiles: the type of each
element or field, and what may be null.

## What a query that selects is {#what-select-makes-of-a-query}

A query that selects columns says what its rows are, in its type. After
`.select((Station::name(), Station::platforms()))`, a [`Query<Station>`](api:zeste::query::Query)
is a `Query<Station, (String, i32)>`:

```rust
{{#include ../../queries-project/src/selecting.rs:typed}}
```

The second parameter changes at `select`, and nowhere else: the query is
filtered, ordered and counted after it as before. `Query<Station>` is
still the whole type of a query that selects nothing, and you rarely
write the second parameter yourself.

## What a row is read as {#reading-the-values}

A row is a tuple, one element per column: `db.rows(&query)` gives a
`Vec<(String, i32)>` without it being written. To write it all the same,
to say it in the code or to read a value as an `Option`, turn the query
into a [`Select`](api:zeste::query::Select) with `into_select()` first:

```rust
{{#include ../../queries-project/src/selecting.rs:written}}
```

The tuple written is then **held to the columns when the code
compiles**: as many elements as columns, each the type the column gives.
A path has the width of its column: an `integer` column (an `i32` field) is
read as an `i32`, a `bigint` as an `i64`, a count or a sum of integers as
an `i64`. A wrong type, or an element too many or too few, does not
compile:

```text
error: a `i32` cannot be read as a `i64`
```

```text
error: the rows of this query are `(i64, std::string::String, i32)`, and cannot be read as `(i64, std::string::String)`
```

The SQL types and their Rust types:

| SQL | Read as |
| --- | --- |
| `bigint` | `i64` |
| a typed key's column (`Station::id()`) | its key (`StationId`), or its raw type (`i64`) |
| `integer` | `i32` |
| `smallint` | `i16` |
| `double precision` | `f64` |
| `real` | `f32` |
| `text`, `character varying` | `String` |
| `boolean` | `bool` |
| `date` | `Date` |
| `timestamp with time zone` | `Timestamp` |
| `jsonb` | `Json<T>`, `Json` for any JSON |
| an array | `Vec<…>` |
| a column of choices | its enum |

**Whether a value may be `NULL` comes from the model.** A nullable
column, a value read through a nullable key, an aggregate over no row,
a sub-query: each gives an `Option<T>`, and reading it as a `T` does not
compile. A value that is never null is a `T`, and may be read as an
`Option<T>` all the same. Through a nullable key, even a `NOT NULL`
column may be missing:

```rust
{{#include ../../queries-project/src/selecting.rs:nullable}}
```

```text
{{#include ../../queries-project/out/selecting-nullable.txt}}
```

```text
error: a `std::option::Option<std::string::String>` cannot be read as a `std::string::String`
```

A filter does not change this: after `.filter(Journey::driver_id().is_not_null())`
the driver's name is still an `Option`, since a query's type does not
depend on its filters.

A path knows it in its type: `Journey::driver().name()` is a
[`Path<String, Null>`](api:zeste::query::Path). A helper that takes such a column says so,
`fn initials(name: Path<String, Null>) -> …`, written for the model's
paths; `.nullable()` gives one to it from a column that is never null.

### One column

A single column is still read as a tuple, of one element:

```rust
{{#include ../../queries-project/src/selecting.rs:one}}
```

```text
{{#include ../../queries-project/out/selecting-one.txt}}
```

(`Vec<String>` does not compile: `String` is not a row.)

### More than twelve columns

`select` takes a tuple of up to **twelve** items, and `rows` reads tuples
of up to twelve. More is a compile error: read such rows as a struct
that derives `Row` ([Rows of your own](rows.md)), which has no limit.

### Rows of your own type: `unchecked()`

A row may be read as a type of your own that implements [`FromRow`](api:zeste::db::FromRow), or a
query's rows as another tuple than its columns. `unchecked()` turns the
typed select into a plain `Select`, whose rows are read as the code says:

```rust
{{#include ../../queries-project/src/selecting.rs:unchecked}}
```

The name says what it is: a mistake in the tuple is then an error when
the rows are read. A `Vec<SelectItem>` (each column turned into an item
with `.into()`) and a CTE named by text (`Cte::new`) are unchecked too;
a union of selected columns, a CTE of a row and a tree walk's CTE are
read typed ([CTEs and unions](ctes-and-unions.md)). For the rows of a raw
query, a struct that implements `FromRow` by hand reads them ([Raw
SQL](raw-sql.md)).

## Naming a value: `as_`

```rust
{{#include ../../queries-project/src/selecting.rs:as}}
```

```sql
{{#include ../../queries-project/out/selecting-as.sql}}
```

`as_` gives a selected value a name. You rarely need it for `rows`, which
reads by position; the SQL needs it in a [union](ctes-and-unions.md), a
[CTE](ctes-and-unions.md) or a [scalar sub-query](subqueries.md) that
another query reads by name.

## Values computed by the database

Anything that is an expression can be selected: arithmetic, SQL
functions, [aggregates](aggregates.md), [sub-queries](subqueries.md).

```rust
{{#include ../../queries-project/src/selecting.rs:computed}}
```

```sql
{{#include ../../queries-project/out/selecting-computed.sql}}
```

```text
{{#include ../../queries-project/out/selecting-computed.txt}}
```

This is Django's `annotate(n=Count("wagons")).values_list("id", "n")`.
The count is a `bigint`: read as an `i32`, it does not compile ("a `i64`
cannot be read as a `i32`"). The next pages show what can be computed.

## Reading models with some columns only: `all_partial`

`all_partial` reads models, but only the columns you name, and answers
[`Partial<M>`](api:zeste::db::Partial), a type of its own:

```rust
let light = db.all_partial(&query, (Station::id(), Station::name())).await?;
```

This is Django's `only("id", "name")`, without its trap: Django loads a
deferred field silently, with one query per object, when you touch it.
zeste never does, and a partial model cannot be saved whole, since its
other fields hold defaults. [Running a
query](running.md#models-with-some-columns-only-all_partial) shows it in
full. [Serializers](../serializers.md) read partial models, the columns
of the fields the client asked for.

## A model, and values beside it: `also` {#also}

`also` reads the whole model, and other values in the same query:

```rust
{{#include ../../queries-project/src/selecting.rs:also}}
```

```sql
{{#include ../../queries-project/out/selecting-also.sql}}
```

```text
{{#include ../../queries-project/out/selecting-also.txt}}
```

(The text shows the station's name in place of the whole station.)

It takes what `select` takes. The rows are pairs: the model, and what is
beside it, alone for one value (`Vec<(Station, i64)>`), a tuple for a
tuple. They are held to the columns' types when the code compiles, a
value that may be null being an `Option`. The query is filtered, ordered,
cut and counted afterwards as before; its rows are read by `db.rows` or
`db.stream_rows`.

> **Coming from Django:** this is `annotate(n=Count("departures"))` on the
> objects. Django sets `station.n`, which no type knows; here the value
> is beside the station.

## A value under a name: `Extra` {#extra}

An *extra* is a named value that a query computes beside the model's own
columns. It is declared once, as a constant, with its name and its type;
the same constant sets it and reads it:

```rust
{{#include ../../queries-project/src/selecting.rs:extra}}
```

```sql
{{#include ../../queries-project/out/selecting-extra.sql}}
```

```text
{{#include ../../queries-project/out/selecting-extra.txt}}
```

A name misspelt, or a value of another type, does not compile. Reading an
extra in a query that does not set it is an error when the query first
runs. Extras are mostly for [unions](ctes-and-unions.md#telling-the-branches-apart-extra),
where each branch gives the same extra a different value: the union is
then made by the extra itself, `SCORE.union([...])`.

Next: [Rows of your own: `#[derive(Row)]`](rows.md).
