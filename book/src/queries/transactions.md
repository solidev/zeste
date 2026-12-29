# Transactions and locks

A *transaction* groups statements so that they all happen, or none does.
A *lock* keeps other transactions from changing the rows you read until
yours ends. Together they are what makes "check, then write" safe when
two requests do it at the same moment.

## A transaction

```rust
{{#include ../../queries-project/src/transactions.rs:transaction}}
```

- **`db.begin()`** opens a transaction, on a connection of its own taken
  from the pool.
- **`tx.db()`** is a [`Db`](api:zeste::db::Db) whose every statement runs in the transaction.
  Pass it to any function that takes a `&Db`: the function does not need
  to know it runs in a transaction.
- **`tx.commit()`** keeps what was done; **`tx.rollback()`** drops it.
- **A transaction dropped without `commit`** is rolled back: an early `?`,
  a `return`, a panic. You cannot forget to roll back.

```rust
{{#include ../../queries-project/src/transactions.rs:drop}}
```

```text
{{#include ../../queries-project/out/transactions-drop.txt}}
```

Reservation 1 is still booked.

`db.in_transaction()` tells which kind of `Db` you have:

```rust
{{#include ../../queries-project/src/transactions.rs:in-transaction}}
```

```text
{{#include ../../queries-project/out/transactions-in-transaction.txt}}
```

> **Coming from Django:** a transaction is a value you hold, not a
> decorator. Django runs each statement in its own transaction by default
> (autocommit); so does zeste, outside `begin()`. A `begin()` inside a
> transaction is a nested `atomic()`, below.

## A transaction inside another: a savepoint {#savepoints}

`begin()` on a transaction's `Db` opens a **savepoint** in it, as
Django's nested `atomic()` does:

```rust
{{#include ../../queries-project/src/transactions.rs:nested}}
```

```text
{{#include ../../queries-project/out/transactions-nested.txt}}
```

- `inner.commit()` releases the savepoint: what it did stays, and is kept
  or dropped with the outer transaction.
- `inner.rollback()`, or `inner` dropped without a commit, goes back to
  the savepoint: what it did is undone, the outer transaction goes on.
- **A statement that fails inside** (a unique index, a check) is undone
  with its savepoint: `inner.commit()` then fails with that error, and
  the outer transaction goes on. Without a savepoint, a failed statement
  aborts the whole transaction, as PostgreSQL does.
- Savepoints nest as deep as needed; the observers (the cache) are told
  what was written when the outermost transaction commits.

So a function that begins its own transaction can be called from code
that is already in one: it joins it, and its failure is its own.

`zeste::db::hooks::atomic(db, true, body)` is the lighter form: `body` in
a transaction of its own when `db` is a pool's, in the caller's (no
savepoint) when it is a transaction's.

```rust
{{#include ../../queries-project/src/transactions.rs:atomic}}
```

Called on a pool's `Db`, it commits by itself. Called inside a
transaction, it joins it, and is dropped with it:

```rust
{{#include ../../queries-project/src/transactions.rs:atomic-joined}}
```

```text
{{#include ../../queries-project/out/transactions-atomic-joined.txt}}
```

(The second argument says whether a transaction is needed at all: the
model's own writes pass whether they have hooks.)

## In a request

A resource's create, update and delete **already run in a transaction**.
In their [hooks](../inputs.md#hooks), `ctx.db` is that transaction's
`Db`:

```rust
// The tutorial's loans (book/tutorial-project)
{{#include ../../tutorial-project/steps/part5-loans/crates/lending/lending-api/src/loans/views.rs:40:47}}
        // ctx.db is the creation's transaction: what is read here
        // and what is written here is kept or dropped with the creation.
        // …
    }
}
```

Write with `ctx.db`, and do not call `begin()`. If the hook returns an
error, the whole write is rolled back.

An [action](../actions.md) is not a write: its `ctx.db` is the pool's,
and each statement is its own transaction. An action that writes
several rows opens one, `let tx = ctx.db.begin().await?`, and gives
`tx.db()` to what it calls; `ctx.with_db(tx.db().clone())` gives the rest of the
action a context on it.

A [model's object writes](../models/writing.md) with hooks open their own
transaction when given a pool's `Db`, and join yours when given a
transaction's.

## Who writes, told to the database {#who-writes}

An audit trail kept by a trigger writes *what* changed and *when*, but
for PostgreSQL every statement comes from the application's one account:
it does not know which user of the application wrote. The application
tells it, once:

```rust
zeste::Application::new("Lab", env!("CARGO_PKG_VERSION"))
    .locals_user_id()          // `app.user_id`, the user's key
    // or any settings, from the request's identity (`None`: anonymous):
    // .locals(|who| Locals::new()
    //     .set("app.user_id", who.map(|u| u.id))
    //     .set("app.staff", who.is_some_and(|u| u.is_staff)))
```

Every transaction a request opens then starts with `SELECT
set_config('app.user_id', '42', true)`, sent with its `BEGIN` (no round
trip more): a resource's write and its hooks, `ctx.db.begin()` in an
action, zeste-auth's routes, the images. A write made outside a
transaction (`ctx.db.insert(..)`, `execute_sql`) runs in a short one of
its own that sets them first (two round trips more, only then). Reads
are left as they are. The setting is the transaction's (`SET LOCAL`):
nothing reaches another request on the same connection.

The trigger reads it so:

```sql
v_user bigint := nullif(current_setting('app.user_id', true), '')::bigint;
```

`nullif(.., '')`: once a transaction has set it on a connection, the
setting is `''` there afterwards, not NULL; an anonymous request writes
`''` too. The sign-in writes the user's `last_login` as that user.

Outside a request (a command, a job), a `Db` says it itself:
`db.with_locals(Locals::new().set("app.user_id", Some(id)))`; without, a
trigger reads no user. `zeste check` refuses a name without a dot
(`app.user_id`: PostgreSQL's own settings are not set here) and a name
set for a signed-in user and not for an anonymous request.

> **Coming from Django:** django-pghistory's `context` (its middleware
> sets the user for its triggers) is this, for any trigger of yours.

## Locking rows: `for_update` {#locking-rows-for_update}

```rust
{{#include ../../queries-project/src/transactions.rs:for-update}}
```

```sql
{{#include ../../queries-project/out/transactions-for-update.sql}}
```

`for_update()` locks the rows the query reads, until the end of the
transaction: another transaction that wants to change them, or lock them
too, waits. This is Django's `select_for_update()`.

- **Only the query's own table is locked** (`FOR UPDATE OF "t0"`), not the
  tables it joins:


```rust
{{#include ../../queries-project/src/transactions.rs:for-update-join}}
```

```sql
{{#include ../../queries-project/out/transactions-for-update-join.sql}}
```

  The reservations are locked, not the journey.

- **A lock outside a transaction is useless**: the statement is its own
  transaction, and the lock ends with it. Use `for_update` on `tx.db()`,
  or on `ctx.db` in a write.
- **A row another transaction holds** makes the query wait, unless it
  says otherwise:

  | | |
  | --- | --- |
  | [`.skip_locked()`](api:zeste::query::Query::skip_locked) | leaves the row out (`SKIP LOCKED`) |
  | [`.nowait()`](api:zeste::query::Query::nowait) | fails at once (`NOWAIT`, PostgreSQL's `lock_not_available`) |
  | [`.for_share()`](api:zeste::query::Query::for_share) | a lock that keeps writers out, not other readers (`FOR SHARE`) |

  A queue's workers each take the next job no other one holds:

```rust
{{#include ../../queries-project/src/transactions.rs:skip-locked}}
```

```sql
{{#include ../../queries-project/out/transactions-skip-locked.sql}}
```

### The pattern: check, then write

The sample checks that a seat is free before it books it. Without a lock,
two requests could both see the seat free, and both book it. The
reservation's check locks the journey's row first, so the second request
waits until the first has written its reservation, then sees the seat
taken:

```text
request A                          request B
begin                              begin
lock journey 1  ───────────────►   lock journey 1  … waits …
seat 2 is free
insert reservation
commit          ───────────────►   (gets the lock)
                                   seat 2 is taken: refused
                                   rollback
```

The lock is on a row that both requests must read (the journey), not on
the rows that do not exist yet (the reservations). A unique index on the
seat is the second safety: even a request that forgot the lock cannot
book the seat twice ([Indexes](../models/constraints.md#a-unique-index-partial-or-not)).

Next: [Raw SQL](raw-sql.md).
