# A first query

This page shows one complete query, from the code to the SQL to the
result, and the ideas every other page builds on: queries are values,
paths are typed, and the SQL is always visible. Read it first, even if
you know Django well: several habits do not carry over.

## The query

```rust
// book/queries-project/src/first_query.rs, on the sample's models
{{#include ../../queries-project/src/first_query.rs:uses}}

{{#include ../../queries-project/src/first_query.rs:open}}
```

`Query::<Station>::new()` is every station: Django's
`Station.objects.all()`. Each method returns a new query, so `open` can be
kept and run three times, as here. `db.all(&open)` sends:

```sql
{{#include ../../queries-project/out/first-open.sql}}
```

and answers the stations 3, 6, 1, 2 and 5 (Brest, Milano Centrale, Paris
Montparnasse, Rennes, Toulouse Matabiau) of the sample's data. `first`
answers Brest, and `count` answers 5.

Three things to notice:

- **The table is always aliased `t0`.** Joined tables get the name of the
  relation (`origin`, `destination__region`), and sub-queries `t1`, `t2`.
  You never write these names, but you will see them in the SQL.
- **Values are always parameters** (`$1`), never written into the SQL
  text. There is no way to inject SQL through a value. A number compared
  with a column is sent as a `bigint`, `CAST($1 AS bigint)`, whatever the
  column's width: a number too large for the column finds no row, rather
  than an error of the driver.
- **Every column of the model is read**, in the order of the struct.
  [Choosing the columns](selecting.md) shows how to read fewer.

## Queries are values, not lazy objects

A Django `QuerySet` is lazy: it runs when you iterate it, slice it,
`len()` it or print it, sometimes when you do not expect it. A zeste
[`Query`](api:zeste::query::Query) never runs by itself. It is a plain value that describes SQL.
Nothing reaches the database until you give it to a [`Db`](api:zeste::db::Db) and `.await`
the answer:

```rust
{{#include ../../queries-project/src/first_query.rs:lazy}}
```

So you always see, in the code, where the database is read, and there is
no cache on a query: running it twice sends it twice.

A query can be built in one function and completed in another. This is
how [scopes](../models/scopes.md) work: `Reservation::made_by(user)`
returns a query, and the caller adds its own filters.

## Seeing the SQL

`to_sql()` gives the SQL of a query and its parameters, without running
it. It is Django's `print(qs.query)`, but exact:

```rust
{{#include ../../queries-project/src/first_query.rs:to-sql}}
```

To see every statement the application sends, with its duration, set
`RUST_LOG=zeste::sql=debug` ([Logging](../logging.md)).

## Paths

The building blocks of every query are *paths*, functions the
[model derive](../models/index.md) writes for each column and each
relation:

```rust
Station::status()                       // a column of the station
Journey::origin().city()                // a column of a related row
Journey::destination().region().name()  // two relations away
Train::wagons()                         // a "many" relation
```

A path is typed with the type of its column: `Station::status()` is a
[`Path<String>`](api:zeste::query::Path), so `Station::status().eq(3)` does not compile, and
`Station::platforms()`, an `i32` field, is a `Path<i32>`: what is read
from it is an `i32`. A number compared with it may be of any width. A misspelt
column or relation does not compile either. This replaces Django's
strings (`"destination__region__name"`), whose mistakes are only found
when the query runs.

## What is different from Django

A few habits do not carry over. Each is explained where it matters:

- **Nothing is lazy.** A query runs where you `.await` it.
- **There is no `get()`.** `db.first(&q).await?` answers an `Option`;
  say what "none" means for you ([Running](running.md)).
- **There is no default ordering.** A model has no `Meta.ordering`, so a
  query has no order until you give one ([Ordering](ordering.md)). Only
  `first` and `last` order by the key when the query has no order, as
  Django's do ([Running](running.md)).
- **There is no `select_related` nor `distinct`.** The joins follow the
  paths, and filters through many relations are `EXISTS`, which never
  repeat a row ([Relations](relations.md)).
- **`NULL` follows SQL, except for `None`.** `eq(None)` is `IS NULL`, as
  in Django, but `ne(2)` does not match rows where the column is `NULL`.
  Use `distinct_from` for that ([Conditions](conditions.md#null)).
- **There is no cache on a query**, and no hidden query when you touch a
  field: a model holds its columns, never its related rows.

The whole correspondence between Django's `QuerySet` and zeste, line by
line, is in the [Reference](reference.md#django-to-zeste).

Next: [Running a query](running.md).
