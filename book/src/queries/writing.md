# Writing rows {#writing}

[`Insert`](api:zeste::query::Insert), [`Update`](api:zeste::query::Update) and [`Delete`](api:zeste::query::Delete) are statements on rows, built like a
query and run by a [`Db`](api:zeste::db::Db). They are Django's `Model.objects.create()`,
`QuerySet.update()` and `QuerySet.delete()`.

They are writes of **rows**, not of objects: they run none of the model's
[behaviours or hooks](../models/behaviours-and-hooks.md). To write one
object with them, use its own methods instead (`train.insert(&db)`,
`train.save(&db)`, see [Writing objects](../models/writing.md)).

The examples run on the sample's data, in a transaction that is rolled
back at the end.

## Inserting: `Insert`

```rust
{{#include ../../queries-project/src/writing.rs:insert}}
```

```sql
{{#include ../../queries-project/out/writing-insert.sql}}
```

```text
{{#include ../../queries-project/out/writing-insert.txt}}
```

- Each `value(path, value)` gives a column. The value has the column's
  type, checked when the code compiles.
- **The columns you do not give take their SQL default**: `status` is
  `'active'` here, and the key comes from the identity.
- `insert` answers **the row as the database stored it**, with its key
  and its defaults (`RETURNING`).
- A column without a default that you do not give is a database error
  (`null value in column … violates not-null constraint`).

`insert_keyed` answers the new key beside the row, for a model whose key
is not `id`, or when you only need the key. The key is the model's,
`TrainId` here (a `NoteId` holding a uuid, a text key as given):

```rust
{{#include ../../queries-project/src/writing.rs:insert-keyed}}
```

A value can be `None` for a nullable column (`NULL`). It must be a
literal: an expression (a function, a column) is refused when the SQL is
built, since an insert has no row to compute it from:

```rust
{{#include ../../queries-project/src/writing.rs:insert-expression}}
```

```text
{{#include ../../queries-project/out/writing-insert-expression.txt}}
```

To insert many rows in few statements, see
[Writing many rows](#writing-many-rows).

## Updating: `Update`

```rust
{{#include ../../queries-project/src/writing.rs:update}}
```

```sql
{{#include ../../queries-project/out/writing-update.sql}}
```

changes 1 row.

`set(path, value)` gives a column its new value; several `set` calls set
several columns. `filter` chooses the rows, with the same
[conditions](conditions.md) as a query. `execute` answers the number of
rows changed.

A `None` writes `NULL`:

```rust
{{#include ../../queries-project/src/writing.rs:set-null}}
```

```sql
{{#include ../../queries-project/out/writing-set-null.sql}}
```

### Values computed by the database

The new value can be computed from the row, with an
[expression](expressions.md). This is Django's `update(platforms=F("platforms") + 1)`:

```rust
{{#include ../../queries-project/src/writing.rs:computed}}
```

```sql
{{#include ../../queries-project/out/writing-computed.sql}}
```

The database reads and writes the value in one step. Two such updates at
the same moment are both counted, where reading the value, adding one in
Rust and writing it back would lose one of them.

A value that depends on the row is a [`case`](expressions.md#conditional-values-case),
Django's `update(x=Case(When(…), default=F("x")))`:

```rust
{{#include ../../queries-project/src/writing.rs:case}}
```

```sql
{{#include ../../queries-project/out/writing-case.sql}}
```

### Through a relation {#through-a-relation}

A filter of an update or a delete may follow a relation, as a query's
does. An `UPDATE` has no joins, so zeste writes the filter on the key,
`id IN (SELECT id … JOIN … WHERE …)`:

```rust
{{#include ../../queries-project/src/writing.rs:through}}
```

```sql
{{#include ../../queries-project/out/writing-through.sql}}
```

changes the 2 stations of Finistère. A delete is written the same way:

```rust
{{#include ../../queries-project/src/writing.rs:delete-through}}
```

```sql
{{#include ../../queries-project/out/writing-delete-through.sql}}
```

### An update of every row must say so

An update without a filter is refused before anything is sent, so that
a forgotten `filter` does not change a whole table:

```rust
{{#include ../../queries-project/src/writing.rs:no-filter}}
```

```text
{{#include ../../queries-project/out/writing-no-filter.txt}}
```

When you mean it, say it:

```rust
{{#include ../../queries-project/src/writing.rs:every-row}}
```

```sql
{{#include ../../queries-project/out/writing-every-row.sql}}
```

## Deleting: `Delete`

```rust
{{#include ../../queries-project/src/writing.rs:delete}}
```

```sql
{{#include ../../queries-project/out/writing-delete.sql}}
```

deletes the 2 trains inserted above.

`delete` answers the number of rows deleted. As for an update, a delete
without a filter is refused, and `Cond::Const(true)` says "every row".

The database's foreign keys decide what goes with the rows: a `cascade`
key deletes the rows that point to them, a `restrict` key refuses:

```rust
{{#include ../../queries-project/src/writing.rs:restrict}}
```

```text
{{#include ../../queries-project/out/writing-restrict.txt}}
```

> **Coming from Django:** unlike Django's `QuerySet.delete()`, a `Delete`
> does not collect and delete the related rows itself, and sends no
> signal: the database does, by its rules. For a
database whose keys have no rules (made by Django), use an object's
[`delete_cascade`](../models/writing.md#deleting-what-depends-on-an-object).

## Errors of the database

A write the database refuses is an `Error::Database`, with PostgreSQL's
message:

```rust
{{#include ../../queries-project/src/writing.rs:unique}}
```

```text
{{#include ../../queries-project/out/writing-unique.txt}}
```

`error.constraint()` says which kind of constraint refused, and its name:
`Unique`, `ForeignKey`, `NotNull` or `Check`. `error.sql_state()` gives
PostgreSQL's code and message, for the others.

In a resource's write, zeste turns these into a 400 for the client. In
your own code, they are errors to handle.

To write a row only when it is not there, or update it when it is, see
the next section: it is one statement, without a race.

## Creating or updating one object

`get_or_create` and `update_or_create` are Django's. They take an
object, as `train.insert(&db)` does, and what its row is found by: one
of the model's uniques, a variant of `<Model>Unique`
([Indexes and constraints](../models/constraints.md#model-uniques)).
The values are the object's. Unlike the statements above, they write an
object: the model's [behaviours and hooks](../models/behaviours-and-hooks.md)
run, as for `insert` and `save`.

```rust
{{#include ../../queries-project/src/many.rs:get-or-create}}
```

```sql
{{#include ../../queries-project/out/writing-get-or-create.sql}}
```

```text
{{#include ../../queries-project/out/writing-get-or-create.txt}}
```

The `bool` is `true` when the row was created. By a unique, zeste reads
the row first; when there is none, it inserts with `ON CONFLICT DO
NOTHING`, and reads again when another request inserted the row in
between. Two requests at the same moment make one row, and both get it.

`update_or_create` also takes the columns it writes when the row is
there, a slice of the model's `<Model>Column`. The others keep their
values; the behaviours' own columns (`updated`) are written too. This
one is a single statement, `INSERT … ON CONFLICT … DO UPDATE`;
`(xmax = 0)` is how PostgreSQL tells a row inserted from a row that was
there:

```rust
{{#include ../../queries-project/src/many.rs:update-or-create}}
```

```sql
{{#include ../../queries-project/out/writing-update-or-create.sql}}
```

```text
{{#include ../../queries-project/out/writing-update-or-create.txt}}
```

The row can also be found by columns that are not unique, Django's
`get_or_create(name=…)`: give a slice of columns instead of a unique.

```rust
{{#include ../../queries-project/src/many.rs:by-columns}}
```

```text
{{#include ../../queries-project/out/writing-by-columns.txt}}
```

zeste then does what Django does, in a transaction: it reads the row,
then inserts it when there is none. Two rows found are an error
(`Error::Multiple`, Django's `MultipleObjectsReturned`), and two
requests at the same moment may both insert: prefer a unique.

A unique whose value is `NULL` in the object matches no row (PostgreSQL
counts each `NULL` as different), so zeste falls back to the columns,
where `None` is `IS NULL`; a unique declared `nulls_not_distinct` stays
a unique. A partial unique index is a target too: its condition is
written in the `ON CONFLICT`.

What is checked when the code compiles: the unique is one of the
model's, and the columns are the model's.

```text
error[E0277]: `CountryUnique` is not a unique of `Commune`
error[E0277]: `CountryColumn` is not a column of `Commune`
```

A unique the model does not declare has no variant, and the compiler
says so in its own words: ``no variant, associated function, or
constant named `Label` found for enum `ItemUnique` ``.

> **Coming from Django:** there is no `defaults=` nor `create_defaults=`:
> the object carries every value, and the unique (or the columns) says
> which of them find the row. The `bool` is Django's `created`.

## Writing many rows

`bulk_create` inserts many objects, and answers them as stored, keys and
defaults included, in the order given: Django's `bulk_create`. Each
column is sent as one parameter, an array of its values, which
`unnest` turns back into rows. A statement has the same few parameters
whatever the number of rows:

```rust
{{#include ../../queries-project/src/many.rs:bulk-create}}
```

```sql
{{#include ../../queries-project/out/writing-bulk-create.sql}}
```

```text
{{#include ../../queries-project/out/writing-bulk-create.txt}}
```

`WITH ORDINALITY` and `ORDER BY` keep the order of the objects, so the
keys come back in that order. The model's behaviours run for each object
(`Tracking` stamps them); its hooks do not, as they are about one
object.

> `insert` and `bulk_create` never send the key of a model whose keys the
> database gives (an identity): the row gets a new one, whatever the
> object holds. To bring rows over **with their keys**, write them with
> [`bulk_restore`](#rows-as-they-are).

The rows are cut into batches of 10,000 rows or 32 MB, and objects
that give different columns go to different statements. When there is
more than one statement, they run in one transaction: all the rows are
written, or none. A row that breaks a unique fails the whole.

`bulk_create_with` says what to do with such a row instead, with
[`Conflicts`](api:zeste::query::Conflicts): `Conflicts::ignore()` leaves
it out (Django's `ignore_conflicts=True`; it is not answered), and
`Conflicts::update(unique, &columns)` writes these columns of the row it
meets (Django's `update_conflicts=True`; every row is answered):

```rust
{{#include ../../queries-project/src/many.rs:bulk-conflicts}}
```

```sql
{{#include ../../queries-project/out/writing-bulk-conflicts.sql}}
```

```text
{{#include ../../queries-project/out/writing-bulk-conflicts.txt}}
```

Two objects with the same values of the unique are refused before
anything is sent: PostgreSQL would refuse to update one row twice in a
statement. The target is a variant of `<Model>Unique`; columns are not
a target here, and do not compile:

```text
error[E0271]: type mismatch resolving `<Commune as Object>::Unique == &[CommuneColumn; 1]`
```

`bulk_update` writes some columns of many objects, each row found by
its key, and answers the number of rows changed: Django's
`bulk_update(objs, fields)`.

```rust
{{#include ../../queries-project/src/many.rs:bulk-update}}
```

```sql
{{#include ../../queries-project/out/writing-bulk-update.sql}}
```

changes 3 rows. Two objects with the same key are refused.

### Rows as they are: `bulk_restore` {#rows-as-they-are}

An import from another database, or a copy put back, wants the rows as
they were: their keys, that other rows point to, and their dates, that
`Tracking` would set to now. `bulk_restore` writes every column as the
object holds it, the key included, and answers the number of rows
written:

```rust
{{#include ../../queries-project/src/many.rs:bulk-restore}}
```

```sql
{{#include ../../queries-project/out/writing-bulk-restore.sql}}
```

- **No behaviour and no hook runs.** A column a behaviour computes
  (`content_html`) is the object's too.
- **A row whose key is there is updated**, every column: an import run
  again replaces in place. It deletes nothing.
- **Every column is written**, those the import knows nothing of too: a
  date the application has set since the last import goes back to what the
  object holds. Read the rows first and carry it over, or write only the
  columns you have, with `bulk_update`.
- **The next key** is past the largest written: the second statement moves
  the identity, never back.
- All in one transaction, in batches as `bulk_create`. Two objects of one
  key are refused.
- A key to another table asks for its row to be there: restore that table
  first. A tree's children may come before their parents within a batch of
  10,000 rows; past that, the parents come first.

For rows that are JSON already, there is
[`fixtures::load`](../migrations.md#fixtures). For a large table replaced
whole, see [Replacing a table while it is read](replacing.md).

An array column is sent as the text of each row's array, cast back by
the database. A type zeste cannot write as text (a geometry, a
PostgreSQL enum) in an array column makes the bulk writes of its model
not compile; `insert` and `save` still work:

```text
error[E0277]: a bulk write sends an array column's elements as text, and `zeste::zeste_db::geo::Point` cannot be written as one
```

## Links of a many-to-many relation {#links-of-a-many-to-many-relation}

```rust
{{#include ../../queries-project/src/writing.rs:link}}
```

`link(&link, from, to)` adds a row to the link table (Django's
`user.groups.add(group)`), and does nothing when the link is there.
`unlink` removes it (Django's `.remove(group)`). Both answer whether they
changed something. `USER_GROUPS` is the relation's link, a
[`Link<User, Group>`](api:zeste::query::Link) ([Loading related rows](loading.md#through-a-link-table-load_m2m)).
Neither runs a [hook](../models/behaviours-and-hooks.md) of the two models.
The two keys are a user's and a group's: raw ones, as here, or the
models' typed keys, a [`UserId`](api:zeste_auth::models::UserId) and a [`GroupId`](api:zeste_auth::models::GroupId) ([Primary
keys](../models/primary-keys.md#typed-keys)). Typed keys given the wrong
way round do not compile, one error at each:

```text
error[E0277]: `Id<TableKey<8842442815451591705, i64>>` is not a `Id<TableKey<10122216736221134105, i64>>`, nor the raw key one holds
error[E0277]: `Id<TableKey<10122216736221134105, i64>>` is not a `Id<TableKey<8842442815451591705, i64>>`, nor the raw key one holds
```

for `db.link(&USER_GROUPS, group.id, user.id)`: the group's key
(`accounts_group`, `8842442815451591705`) where a user's is expected.
Raw keys given the wrong way round are not caught: they are any
table's.

## Summary

| Statement | Run with | Answers |
| --- | --- | --- |
| `Insert::<M>::new().value(p, v)…` | `db.insert(&i)` | `M`, as stored |
| | `db.insert_keyed(&i)` | `(KeyOf<M>, M)` |
| `Update::<M>::new().set(p, v)….filter(c)` | `db.execute(&u)` | `u64`, rows changed |
| `Delete::<M>::new().filter(c)` | `db.delete(&d)` | `u64`, rows deleted |
| a link | `db.link(&link, from, to)`, `db.unlink(…)` | `bool` |
| an object, by a unique or columns | `db.get_or_create(&o, by)`, `db.update_or_create(&o, by, &columns)` | `(M, bool)`, `true` when created |
| many objects | `db.bulk_create(&objects)`, `db.bulk_create_with(&objects, conflicts)` | `Vec<M>`, as stored |
| | `db.bulk_update(&objects, &columns)` | `u64`, rows changed |
| | `db.bulk_restore(&objects)`, keys and dates kept | `u64`, rows written |

Each also has `to_sql()`, to see its SQL without running it.

The [hooks](../models/behaviours-and-hooks.md) `creating` and `updating`
receive these statements, and may add to them: `insert.value(..)`,
`update.set(..)`. On both, `sets("status")` says whether a column is set,
by its name, and `literal("status")` gives its value when it is a
literal; on an update, `without("status")` takes a column out, and
`is_empty()` says whether anything is left to write.

Next: [Replacing a table while it is read](replacing.md).
