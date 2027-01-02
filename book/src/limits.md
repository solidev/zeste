# Limits

Some mistakes need only more data than a test ever used. A list of
seventy thousand keys, a pool whose connections are all busy, a body of a
few hundred megabytes: the values are valid, there are just many of them.
This page says what zeste does at each of these limits. Each was tried on
volume, in the sample's tests.

The rule is the same as everywhere: a limit is **answered in words**, as
an error, never a crash and never a silent cut.

## A long list of values

A filter such as `id__in` in Django becomes an `IN (…)` with one
parameter per value. PostgreSQL takes at most **65,535 parameters** in a
statement. zeste sends a list of more than 1,000 values as **one** array
parameter instead:

```sql
"t0"."id" = ANY(CAST($1 AS bigint[]))
```

This holds for a list of literals of one kind: numbers, texts, dates,
moments, decimals, a type of the application's own. A list that holds a
null, a column or an expression keeps its `IN`. The loaders that read the
related rows of a page send their keys by 10,000; links and cascades send
them as arrays.

A statement that would still have more than 65,535 parameters is refused
before it is sent, with a message that says why ("the statement has …
parameters and PostgreSQL takes 65535 at most"), rather than with the
protocol's error.

## Many rows written at once

`bulk_create` and `bulk_update` send each column as one array parameter
(`unnest`), so a statement has a few parameters whatever the number of
rows. They cut the rows into statements of at most **10,000 rows** or
**32 MB** of values, run in one transaction: all or nothing. The
sample's tests write 25,000 rows in three statements, and check that a
row refused in the last one leaves nothing written.

## A pool without a free connection

Each database has a pool of connections. Its size is
`ZESTE_DB_POOL_SIZE` (four per CPU by default). A request that finds no
free connection waits for one, at most `ZESTE_DB_POOL_WAIT_MS`
(30,000 milliseconds by default). After that it is answered a `503`:

```json
{"detail": "Service unavailable."}
```

and the log says the state of the pool: "no connection was free in time:
the 1 connections of the pool are in use and … requests wait
(ZESTE_DB_POOL_SIZE and ZESTE_DB_POOL_WAIT_MS set the size and the wait)".
A client may try again. A value of either variable that is not a number
stops the application when it starts ([Settings](settings.md)).

## A statement that never ends

A statement that never ends holds its connection, and, with enough of
them, the whole pool. zeste sets no time limit of its own: an export may
be long. The limit is PostgreSQL's `statement_timeout`, given in the
database's address:

```text
DATABASE_URL=postgres://app:secret@db/app?options=-c%20statement_timeout%3D30000
```

A statement past it is ended by PostgreSQL. The error is answered a
`503`, as a pool without a free connection is, and logged as an error: the
server is not wrong, but it did not answer in time. In code,
[`Error::is_timeout`](api:zeste::db::Error::is_timeout) tells it from the
others. PostgreSQL gives the same error to a statement an administrator
cancels.

### A limit for some statements {#a-limit-for-some-statements}

[`Db::within`](api:zeste::db::Db::within) gives a `Db` on the same
connections, whose statements each have a limit of their own:

```rust,ignore
{{#include ../../examples/queries/src/reading.rs:within}}
```

- The limit is **each statement's**, not that of all of them together.
- Outside a transaction, a statement runs in a short one of its own,
  which carries the limit: `BEGIN` and the limit, the statement, `COMMIT`.
  That is two round trips more, and nothing stays on the connection.
  `VACUUM` and `CREATE INDEX CONCURRENTLY`, which refuse a transaction,
  cannot run so.
- In a transaction, a statement runs in a savepoint. One that fails, past
  its limit or not, is undone alone: the transaction goes on, and its own
  limit is as it was.
- `db.within(limit).begin()` opens a transaction whose every statement has
  the limit.

The settings of the request ([`Db::with_locals`](api:zeste::db::Db::with_locals))
stay. A list may use such a limit to leave a plan that reads a whole table:
see [pagination](pagination.md#walk).

> **Coming from Django:** where you wrote `SET LOCAL statement_timeout` in
> an `atomic()` block, `within` does it, and puts back the limit it found.

## A number that does not fit its column

A number compared with a column (an id in a URL, the value of a filter)
is sent as a `bigint`, whatever the width of the column. `GET
/stations/99999999999` finds no row and answers a `404`; the column's
index is used all the same. A number *written* into a column it does not
fit is refused by the database, as in Django.

## Names longer than 63 bytes

PostgreSQL cuts a name (a table, a column, an index, a constraint) at
63 bytes, without saying it. The database's name is then not the
model's, and two long names that start alike become the same. `zeste
check` refuses both:

```text
the table `…` is … bytes long: PostgreSQL cuts a name at 63, and the database would not have the name the model says. Give it a shorter one
```

and it refuses two indexes, or two constraints of a table, with the same
name. The aliases zeste gives to joins in a query are kept shorter than 63
bytes by a hash at their end.

## A body, a page, a depth

| Limit | What is answered |
| --- | --- |
| a body larger than its route's limit: `ZESTE_BODY_LIMIT` (32 MiB), or the route's own | `413` |
| a `page_size` larger than the resource's largest | the largest |
| a page past the last | the first page |
| an id in the URL that is not a number a key can be | `404` |
| `fields=` deeper than five levels | `400` |
| a JSON body nested deeper than 128 levels | `400` |
| a tree whose data has a cycle | the cycle is left out: a tree is walked from its roots, and a row seen once is not seen again |

### A body larger than most

`ZESTE_BODY_LIMIT` is every route's limit. A route that takes larger
bodies, or wants smaller ones, says its own: an action
`#[action(POST, body_limit = "2 GiB")]`, a resource for its creations
and updates `#[resource(.., body_limit = "64 MiB")]`, a plugin's route
`Route::post(..).body_limit(bytes)`. A size is bytes, or `KiB`, `MiB`,
`GiB`; one that does not read, or `0`, does not compile. The body is
read up to that limit, and a `413` answers it past it, before anything
else runs; `zeste routes` says each route's own limit beside its method
(`POST (body up to 2 GiB)`). A body read as it comes ([uploads
streamed](files.md#uploads-streamed)) is counted as it is read, and
refused at the same limit.

The server in front has a limit of its own: nginx's
`client_max_body_size` (1 MiB by default) answers its own `413` before
zeste sees the request. Raise it for the routes that take large files.

> **Coming from Django:** `DATA_UPLOAD_MAX_MEMORY_SIZE` is one setting
> for the whole site; zeste's is one per route, the setting the default.

A `select` of more than twelve columns in a tuple is a compile error,
which says what to give instead (a `Vec<SelectItem>`, read unchecked).

> **Coming from Django:** Django leaves most of these to the database and
> to the web server: a `IN` of 70,000 ids is a database error, a pool is
> the server's. zeste answers each one itself, in words, so that the log
> says what happened.
