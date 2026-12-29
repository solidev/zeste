# Raw SQL {#when-sql-is-the-right-tool}

The query layer does not try to say everything SQL can say. What it does
not say is written in SQL, with parameters. This is Django's
`Model.objects.raw()` and `connection.cursor().execute()`.

## Reading: `query_sql`

```rust
{{#include ../../queries-project/src/raw.rs:query-sql}}
```

```text
{{#include ../../queries-project/out/raw-query-sql.txt}}
```

`query_sql(sql, &params)` runs the SQL and reads each row as any type
that can be read from a row ([`FromRow`](api:zeste::db::FromRow)): a tuple (up to twelve columns),
a model, or a type of your own. The same [type
rules](selecting.md#reading-the-values) apply: an `integer` is read as an
`i32`. Unlike a `select`, nothing holds the tuple to the SQL when the code
compiles: a wrong type is an error when the rows are read. The name says
so.

A model is read by the order of its columns, so select them all, in the
struct's order (`SELECT *` works on a table whose columns are in that
order, which is the case of a table zeste created):

```rust
{{#include ../../queries-project/src/raw.rs:model}}
```

```text
{{#include ../../queries-project/out/raw-model.txt}}
```

A row of your own shape is read by a struct that implements `FromRow`:
`zeste::db::get(row, index)` reads one column, from `start`, where the
struct's columns begin in the row.

```rust
{{#include ../../queries-project/src/raw.rs:from-row}}
```

```rust
{{#include ../../queries-project/src/raw.rs:report}}
```

```text
{{#include ../../queries-project/out/raw-report.txt}}
```

> **Coming from Django:** `Model.objects.raw()` maps the columns to the
> model by name; zeste reads them by position, in the struct's order.

### Two tables without a relation

A query starts from one model and reaches others through its relations
([Following relations](relations.md)). Two tables that no relation
links, joined on a condition of your own or crossed (every row of one
with every row of the other), are SQL's: Django cannot say it either,
outside `raw()` (or the old `extra(tables=…)`). An example, artificial,
of every pairing of a driver and a train:

```rust
{{#include ../../queries-project/src/raw.rs:cross}}
```

```text
{{#include ../../queries-project/out/raw-cross.txt}}
```

When only one value of the other table is needed per row (a count, the
latest date), a [correlated sub-query](subqueries.md#a-value-scalar) says it without
SQL.

## Writing: `execute_sql`

```rust
{{#include ../../queries-project/src/raw.rs:execute-sql}}
```

changes 2 rows.

`execute_sql` answers the number of rows changed. It is what the sample's
[model hook](../models/behaviours-and-hooks.md) uses to move a journey's
stops.

## Several statements: `batch_execute`

```rust
// The tutorial's test (book/tutorial-project/library/app/tests/api.rs)
{{#include ../../tutorial-project/library/app/tests/api.rs:39:45}}
```

`batch_execute` runs several statements separated by `;`, **without
parameters**: for seed data and test fixtures, never for values that come
from outside.

## Parameters

Parameters are `$1`, `$2`… in the SQL, and [`SqlValue`](api:zeste::prelude::SqlValue)s in the list, in
the same order ([`zeste::prelude::SqlValue`], which is [`zeste::query::Value`]):

| `SqlValue` | PostgreSQL |
| --- | --- |
| `SqlValue::Null` | `NULL` |
| `SqlValue::Bool(b)` | `boolean` |
| `SqlValue::Int(i)` | an integer (an `i64`; a typed key's: `SqlValue::Int(id.into_raw())`) |
| `SqlValue::Float(f)` | `double precision` |
| `SqlValue::Text(s)` | `text` |
| `SqlValue::IntArray(v)`, `SqlValue::TextArray(v)` | an array of integers, of texts |
| `SqlValue::Date(d)` | `date` |
| `SqlValue::Timestamp(t)` | `timestamp with time zone` |
| `SqlValue::LocalTimestamp(t)` | `timestamp without time zone` |
| `SqlValue::Json(j)` | `jsonb` |
| `SqlValue::Binary(b)` | a value in PostgreSQL's binary form (bytes, PostGIS, enums) |
| `SqlValue::Array(v)` | an array of any of these |
| `SqlValue::Decimal(d)` | `numeric` (feature `decimal`) |

**Never build SQL with `format!` from a value.** A value goes in a
parameter; only names you control (a table, a column) may go in the text.

A parameter's SQL type is guessed by PostgreSQL from where it is used.
When it cannot guess, or guesses wrong, cast it: `$1::float8`,
`$2::bigint[]`.

## Checked statements: `Statement` {#checked}

`query_sql` is checked by nothing: a column renamed, a type changed,
and the SQL fails when it runs. A **statement** says its types, and the
checks hold the SQL to them:

```rust
{{#include ../../../sample/crates/booking/booking-ops/src/statements.rs:statement}}
```

`Statement<P, R>`: `P` the parameters' types, `R` the row's, both
tuples (up to eight). It runs with typed parameters, and its rows come
back typed:

```rust
let rows: Vec<(String, i64, i64)> = db.fetch(&BOOKED_BY_JOURNEY, (train,)).await?;
```

The application lists its statements, as its models:

```rust
// sample/src/lib.rs
.statements(booking_ops::statements())
```

- **`zeste check`** (no database) holds the SQL's `$n` to its
  parameters: `the statement `short` uses $1 at most, and says 2
  parameters`.
- **`zeste dbcheck`** prepares each statement against the database
  (PostgreSQL parses it, resolves its tables and columns, types its
  parameters and its columns, without running it) and compares:
  `the statement `wrong`'s column `code`: `i32` is not read from or
  written as a `varchar``; a statement that does not prepare (a table or
  a column that is not there) is said too. sqlx's guarantee, at the
  check rather than at the build: a build needs no database.

What a check cannot see: a column's nullability (PostgreSQL does not say
it for an expression); read an `Option<T>` where a `NULL` may come.

## When to use it

- a statement the query layer cannot say: `CASE … WHEN`, window functions
  (`ROW_NUMBER() OVER (…)`), an `ON CONFLICT` on an expression,
  `SKIP LOCKED`, a function of several columns;
- a report whose SQL is clearer than its translation;
- a table no model describes.

Keep raw SQL in an `ops` crate, as **statements** the application lists
([above](#checked)): `zeste dbcheck` then finds a typo, a renamed column
or a changed type before the code runs. A `query_sql` left as it is
needs a test.

Next: [Reference](reference.md).
