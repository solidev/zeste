# Running a query

A [`Db`](api:zeste::db::Db) runs queries. It is a pool of connections to PostgreSQL, or one
transaction ([Transactions](transactions.md)). In a request, it is
`ctx.db`; in a command, a job or a test, you are given one.

Every method of `Db` is `async`, and answers a `Result`: the error is a
[`zeste::db::Error`], which `?` turns into an [`ApiError`](api:zeste::api::ApiError) inside a resource.

## Reading models: `all`

```rust
{{#include ../../queries-project/src/running.rs:all}}
```

`all` reads every row of the query as models. This is iterating a Django
queryset, `list(Station.objects.all())`. An empty result is an empty
`Vec`, not an error.

## One row: `first`

```rust
{{#include ../../queries-project/src/running.rs:first}}
```

`first` answers the query's first row, if there is one. When the query
has no order, it orders by the model's key, as Django's `first()` does:

```sql
SELECT … -- every column of the model
{{#include ../../queries-project/out/running-first.sql:2:}}
```

When the query has an order, `first` keeps it and only adds `LIMIT 1`.

### The last row, the latest and the earliest

`last` is `first` the other way: the query's order reversed, or the key
descending when there is none.

```rust
{{#include ../../queries-project/src/running.rs:last}}
```

```sql
{{#include ../../queries-project/out/running-last.sql}}
```

```text
{{#include ../../queries-project/out/running-last.txt}}
```

`latest` and `earliest` order by a path of the model instead, Django's
`latest("opened")` and `earliest("opened")`. The closure is given the
model's paths, so the column is checked when the code compiles. A row
whose value is `NULL` is neither the latest nor the earliest: the nulls
come last both ways.

```rust
{{#include ../../queries-project/src/running.rs:latest}}
```

```sql
{{#include ../../queries-project/out/running-latest.sql}}
```

```text
{{#include ../../queries-project/out/running-latest.txt}}
```

A tuple orders by several paths: `|s| (s.region().name(), s.id())`.
The query's own order is replaced. Unlike Django's, they answer an
`Option`: no row is `None`, not an error.

A path through a relation to many has several values for each row, and
does not compile:

```text
error[E0277]: `latest` and `earliest` order by paths of one value per row: `zeste::prelude::Path<std::string::String, Many>` is not one
```

### There is no `get()`

Django's `get()` raises `DoesNotExist` when there is no row and
`MultipleObjectsReturned` when there are several. zeste has no such method:
write what you mean.

```rust
// The station with this code, or a 404 in a resource:
let station = db.first(&q).await?.ok_or(ApiError::NotFound)?;

// The station with this code, or an error of your own:
let station = db.first(&q).await?.ok_or_else(|| MyError::NoStation(code.clone()))?;
```

When the filter is on a unique column (a key, a code), there cannot be
several rows, and `first` is exactly `get`.

## Counting: `count`

```rust
{{#include ../../queries-project/src/running.rs:count}}
```

answers the 5 open stations of the sample.

`count` sends `SELECT COUNT(*)` with the query's filters. It leaves out
the query's **order and its page** (`limit`, `offset`), so it counts every
row the filters keep:

```rust
{{#include ../../queries-project/src/running.rs:count-page}}
```

```sql
{{#include ../../queries-project/out/running-count-page.sql}}
```

This is what a paginated list needs: the total, beside one page. For a
[grouped query](aggregates.md#grouped-queries-group_by-and-having),
`count` answers the number of groups.

## Rows of your own shape: `rows`

A query that chooses its columns with `select` is read with `rows`, as
tuples:

```rust
{{#include ../../queries-project/src/running.rs:rows}}
```

```text
{{#include ../../queries-project/out/running-rows.txt}}
```

The tuple is held to the columns when the code compiles: as many
elements as columns, each the type the column gives (an `Option` when it
may be null), and it need not be written: `db.rows(&query)` infers it. Read
`Journey::origin().city()` as an `i64`, or forget an element, and the
build stops ([Choosing the columns](selecting.md#reading-the-values)).

[Choosing the columns](selecting.md) explains `select` and how each SQL
type is read; [Rows of your own](rows.md) reads rows as structs with
named fields.

## Models with some columns only: `all_partial`

Django's `only()` gives model instances whose other fields are fetched
when you touch them. zeste reads only the columns you name, and answers a
type of its own, [`Partial<M>`](api:zeste::db::Partial), so that a model read partially cannot be
taken for a whole one:

```rust
{{#include ../../queries-project/src/running.rs:partial}}
```

The columns are given by their paths, as everywhere in a query: a column
misspelt does not compile. The key is always read, even when it is not
named, since a partial model is written back by its key.

A `Partial<Station>` reads as a `Station` (`station.name`), and the
fields that were not read hold their type's default (`""`, `0`,
`None`). Since those defaults are not the row's values, a partial model
cannot be saved whole: `station.save(&db)` does not compile.

```text
error: cannot borrow data in dereference of `Partial<Station>` as mutable
```

It is changed with `change`, and written column by column with
`update`, which takes the columns it read:

```rust
{{#include ../../queries-project/src/running.rs:partial-update}}
```

A column it did not read is refused when the update runs, and nothing is
written:

```rust
{{#include ../../queries-project/src/running.rs:partial-refused}}
```

```text
{{#include ../../queries-project/out/running-partial-refused.txt}}
```

`complete` reads the rest of the row, and gives the whole model:

```rust
{{#include ../../queries-project/src/running.rs:partial-complete}}
```

`all_partial_named(&query, &["id", "name"])` takes the columns by name,
for code that knows them only as text: a name that is not a column is
then an error when the query runs.

## Large reads: `chunks` {#large-reads-chunks}

`db.all` reads every row into one `Vec`: on a table that grows (the lines
of every bill), it does not fit. `db.chunks(&query, size)` reads the rows
a chunk at a time, Django's `.iterator(chunk_size=…)`:

```rust
{{#include ../../queries-project/src/running.rs:chunks}}
```

```text
{{#include ../../queries-project/out/running-chunks.txt}}
```

Each chunk is one statement: the query's conditions, the rows after the
last key read, ordered by the key, `size` of them. The second one:

```sql
{{#include ../../queries-project/out/running-chunks.sql}}
```

The key's index serves each chunk, however far the walk is. **Nothing is
held between two chunks**: no transaction, no cursor, no connection. So
the loop may write with the same `db`, load the chunk's relations
(`db.load`), or wait on another service.

- **The rows**: the models for a query of the model's columns; the
  tuples, or the [`Row`](rows.md)s, of a query that selected them. The
  key is read apart, and not given unless selected.
- **The order** is the key's, whatever order the query was given: a
  keyset follows the key. (A walk in another order is not offered.)
- **The query's `limit`** is the total read; **an offset** is refused at
  the first chunk ("an offset skips rows by their position, the chunks
  by their key"), and so is a grouped query.
- **The size** is a `u32`; `0` is read as 1. A chunk shorter than `size`
  is the last: no empty query after it.
- **What a walk sees**: a row is read once at most, since the key only
  grows. A row inserted during the walk with a key above the last one
  read is seen; a row changed is read as it is when its chunk is read; a
  row deleted before its chunk is not read. Inside a transaction (a
  `db` from `db.begin()`), the transaction's isolation decides: a
  repeatable read sees one snapshot.

A few thousand rows a chunk is a good size: each chunk costs one round
trip, and its rows are in memory at once.

## As the rows come: `stream` {#stream}

`db.stream(&query)` reads a query's rows as they come, **in the query's
order**, never holding more than a batch: what sends a large table on (a
[CSV export](../exports.md#streamed) is one). It is a server-side cursor:
the query is declared once (`DECLARE … CURSOR FOR`), then read by
`FETCH FORWARD` 1,000 rows at a time.

```rust
let query = Query::<Reservation>::new().order_by([Reservation::created().desc()]);
let mut batches = db.stream(&query).batches(1_000);
while let Some(reservations) = batches.next().await? {
    // load what the batch needs (one query per relation), write it out
}
```

- **One row at a time**: `rows.next().await?`, an `Option`; **by
  batches**: `rows.batch(n)`, or `.batches(n)` and its `next()`, each a
  `Vec` (shorter at the end). `.fetching(n)` sets the rows of a round
  trip (1,000).
- **The rows**: the models; `db.stream_rows(&query.select(..))` gives the
  tuples or [`Row`](rows.md)s of a query that selected them.
- **One snapshot.** Outside a transaction, the stream opens one, and
  holds a connection of the pool until its last row (or until it is
  dropped: the transaction is then rolled back, and the connection goes
  back). Inside one (a `Tx`, a test's pinned connection), the cursor
  lives in it.
- **Other statements may run between two batches**, on the same `db`:
  each fetch is a statement of its own. A batch's loaders run there.
- **An error** of the query (a division by zero) is the first `next`'s.

**`chunks` or `stream`?** `chunks` holds nothing between two chunks, so
the loop may run for hours and write what it reads; but it walks in the
key's order, one keyed query per chunk. `stream` keeps any order (a
list's, a ranking) in one query and one snapshot, and holds a
connection and a transaction while it runs: for sending rows on, not
for a long job that changes them.

## What can go wrong

| Error | When |
| --- | --- |
| `Error::Database(…)` | PostgreSQL refused the statement (a constraint, a missing extension, a type it cannot compare), or a column could not be read as its Rust type |
| `Error::Query(…)` | zeste refused to build the SQL, before sending anything: an update without a filter, `is_null` through a many relation. The message says what to write instead |
| `Error::NotFound(…)` | an object write (`save`, `refresh`) found no row |
| `Error::Referenced { .. }` | a deletion that follows keys was refused by a `restrict` relation |
| `Error::ReadOnly(…)`, `Error::WrongDatabase { .. }` | a write sent to a replica; a model sent to another database than its own ([Databases](../databases.md)) |
| `Error::Pool(…)`, `Error::Config(…)` | no connection was free in time ([Limits](../limits.md)); a transaction begun inside another |

To tell one refusal of the database from another, `error.constraint()`
answers the kind of constraint and its name, `Some((Constraint::Unique,
"network_station_code_key"))`, among `Unique`, `ForeignKey`, `NotNull`
and `Check`; `error.sql_state()` gives PostgreSQL's code and message;
`error.is_timeout()` tells a statement ended past its limit of time
([`db.within(..)`](../limits.md#a-limit-for-some-statements)).

In a resource, `?` turns them into an `ApiError`: `NotFound` is a 404,
`Referenced` a 409 that names what points to the row, `Pool` a 503 (no
connection was free in time, [Limits](../limits.md)) as a statement
ended past its limit of time, an invalid regular
expression sent by a client a 400, and anything else a 500, whose details
go to the log, not to the client. The writes a resource does itself
(create, update, delete) turn a refused constraint into a 400.

## In a request

Inside a resource's code (a filter method, a hook, an action), the
database is `ctx.db`:

```rust
#[action(GET)]
pub async fn count(ctx: &Ctx) -> Result<i64, ApiError> {
    Ok(ctx.db.count(&Query::<Station>::new()).await?)
}
```

During a write, `ctx.db` is the write's transaction: what you read sees
what the write has done so far, and what you write is kept or dropped
with it. With [replicas](../databases.md), a `GET` may read from a
replica; zeste chooses.

Next: [Conditions](conditions.md).
