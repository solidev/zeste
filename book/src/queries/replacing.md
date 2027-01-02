# Replacing a table while it is read

Some tables are not written by their users: a register published each
month, a catalogue computed at night. Every row is replaced at once, and
the API goes on answering meanwhile. Deleting the rows and writing the
new ones in one transaction works for some thousands. For millions, the
indexes are kept up to date row by row, and the table doubles in size.

The other way: build a new table beside the one served, then swap them.
zeste has no command for it, since what may stop, wait or be lost is the
application's to say. This page is the recipe, in three steps. Its code
is a test of zeste's, whose requests go on reading during the swap.

> **Coming from Django:** nothing more there either; it is written as SQL
> in a management command.

## 1. A table beside the one served

The new table is in a schema of its own, under the same name, and so are
its indexes: once swapped, nothing tells it from the old one, and the next
migration finds the names it knows.

```rust
{{#include ../../../crates/zeste/tests/replaced_table.rs:prepare}}
```

Only the key's index is there: `bulk_restore`, below, finds the rows by
it. `LIKE` copies neither foreign keys nor rights: write the
`ALTER TABLE .. ADD FOREIGN KEY` and the `GRANT`s your table has, after
its rows.

## 2. Its rows, then its indexes

```rust
{{#include ../../../crates/zeste/tests/replaced_table.rs:load}}
```

[`Db::connect_with_schema`](api:zeste::db::Db::connect_with_schema) opens
a pool where the models' tables are looked for in the new schema first:
queries and bulk writes are written as anywhere else.

- **The indexes after the rows.** An index built at once over a full table
  is much quicker than one kept up to date by each row.
- **The longest first**, when several are built at once, each on a
  connection of its own: a GiST or a GIN index may last longer than all
  the others together.
- **`ANALYZE` before the swap.** Without it, the first requests are
  planned as if the table were empty.
- [`bulk_restore`](writing.md#rows-as-they-are) reads objects: on zeste's
  trials, a million rows of five columns in 7.5 s, against 1.4 s for
  PostgreSQL's `COPY` of the same objects. zeste does not offer `COPY`;
  for tens of millions of rows, open a `tokio-postgres` connection of
  your own for it.
- **Check before serving.** Count the new rows, read some: a file cut
  short is the usual accident, and nothing is served yet.

## 3. The swap

```rust
{{#include ../../../crates/zeste/tests/replaced_table.rs:swap}}
```

A transaction, which lasts some milliseconds once it has its lock. A
statement reads the old table or the new one, never both, never none; a
request that sends two may read one of each, unless it is a transaction
of its own.

- **`lock_timeout`, and another try.** The swap waits for the requests
  that read the old table, and those that arrive wait behind the swap. One
  long export would then stop them all. Past the time given, the swap
  gives up, lets them through, and tries again.
- **Several tables: one transaction, one `LOCK TABLE`**, which names them
  in the order the requests read them (a list, then what it nests).
  Locked in another order, a request that holds the second and the swap
  that holds the first wait for each other: a deadlock, and PostgreSQL
  ends one of the two.
- **What points at the old table** stops `DROP TABLE`: another table's
  foreign key, a view. Drop them in the same transaction, and create them
  again on the new one. A `CASCADE` would drop them without a word.
- **The cache.** zeste's [cache](../cache.md) forgets a table's answers
  when zeste writes in it, and knows nothing of a swap written in SQL:
  call `cache.clear_table("default", "company")` after it, or run
  `cache-clear`.

A swap that fails leaves the old table served, and the schema
`company_new` to look at; the next `prepare` drops it. Two of these at
once would build the same schema: hold a lock of PostgreSQL's, on a
connection of its own, for the whole load (`pg_try_advisory_lock`).

Next: [Trees](trees.md).
