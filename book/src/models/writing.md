# Writing objects

The [`Model`](api:derive@zeste::Model) derive gives each object its own writes: `insert`, `save`,
`update`, `refresh`, `delete`. They are Django's `obj.save()`,
`obj.save(update_fields=[…])`, `obj.refresh_from_db()` and
`obj.delete()`.

They are for code that runs **outside a request**: an operation of an
`ops` crate, a [job](../jobs.md), a command, a test, an import. Writes
through the API go through a [resource](../resources.md) and its
[input](../inputs.md), which validate and check permissions; these do
neither.

There is a second way to write: statements on rows, [`Insert`](api:zeste::query::Insert), [`Update`](api:zeste::query::Update)
and [`Delete`](api:zeste::query::Delete), run by the database ([Writing rows](../queries/writing.md)).
The difference is explained [at the end of this page](#objects-or-rows).

## A first example

```rust
// sample/tests/model_writes.rs
let mut station = brest.clone();
station.code = "BRE2".into();
let mut station = station.insert(&db).await?;        // the row back, with its new id

station.name = "Brest Saint-Marc".into();
station.save(&db).await?;                             // every column, by the key

station.city = "Plouzané".into();
station.update(&db, &[StationColumn::City]).await?;  // only this column

station.refresh(&db).await?;                          // read it again
station.delete(&db).await?;                           // one DELETE
```

Each method takes a `&Db`: the pool's, or a transaction's.

## `insert`: a new row

```rust
let tag = Tag { id: TagId::new(0), name: "rust".into() }.insert(&db).await?;
// Tag { id: 1, name: "rust" }
```

`insert` writes every column of the object, except:

- an identity key (the usual `id`), which the database gives: the
  `TagId::new(0)` above is a placeholder;
- [generated columns](column-options.md#generated-a-column-the-database-computes)
  and [columns read through SQL](column-options.md#read-a-column-read-through-an-expression).

It answers **the row as the database stored it**: with its new key, and
the values the database computed. The object you called it on is only
borrowed, and is left as it was: use the one `insert` answers, which has
the key.

A key of a [`manual_key`](primary-keys.md#a-key-the-application-gives-manual_key)
model is written: `Country { code: "FR".into(), .. }.insert(&db)`.

Since every column is written, the columns' SQL defaults are not used.
To let the database fill a default, insert with `Insert` and leave the
column out ([column defaults](column-options.md#db_default-the-databases-default)).

## `save`: every column, by the key

```rust
tag.name = "Rust".into();
tag.save(&db).await?;
```

`save` writes every column (except the key, generated and read ones) to
the row that has the object's key, then reads the row again into the
object. A row that is not there is `Error::NotFound`: `save` never
inserts.

> **Coming from Django:** `save()` never inserts. Django's `save()`
> inserts or updates depending on the key; in zeste you say which one you
> mean. To insert or update by a unique, use `update_or_create`
> ([Writing rows](../queries/writing.md#creating-or-updating-one-object)).

`save` writes every column, so it needs the whole row. A model read
partially is a [`Partial<M>`](api:zeste::db::Partial), on which `save` does not compile: it would
write the defaults of the fields that were not read over the real
values. A partial model is written with `update`, column by column
([Running a query](../queries/running.md#models-with-some-columns-only-all_partial)).

## `update`: some columns

```rust
tag.name = "RUST".into();
tag.update(&db, &[TagColumn::Name]).await?;
```

`update` writes only the columns named, then reads the row again. This is
Django's `save(update_fields=["name"])`.

The columns are the variants of an enum the derive writes for each
model, `<Model>Column`, with one variant per column, in CamelCase:
`TagColumn::Name`, `StationColumn::City`. A wrong name does not compile.

Prefer `update` to `save` when two programs may change the same row at
the same time: each writes only what it changed.

## `refresh`: read the row again

```rust
tag.refresh(&db).await?;
```

Reads the row again into the object: Django's `refresh_from_db()`. A row
that is gone is `Error::NotFound`.

## `delete`: remove the row

```rust
let gone: u64 = tag.delete(&db).await?;   // 1, or 0 if it was not there
```

One `DELETE` by the key. The database's foreign keys decide what goes
with it: a `cascade` key deletes the rows that point to it, a `restrict`
key refuses the deletion with an error.

### Deleting what depends on an object

A database that Django made has foreign keys that do nothing (Django
applies `on_delete` in Python). On such a database, `delete` alone fails,
or leaves rows that point nowhere. `delete_cascade` does what Django's
`delete()` does:

```rust
let gone = journey.delete_cascade(&db, &app.schema()).await?;
```

It deletes the object and, table by table, what the models say depends on
it, following each relation's `on_delete` as a
[deletion through the API](../inputs.md#deleting) does. A relation with
`on_delete = restrict` refuses the whole deletion. It answers what went,
table by table.

The second argument is the list of the application's tables, which it
needs to find the keys that point to the object: `app.schema()`, or
`ctx.tables()` inside a request. `delete_cascade` exists for a model
whose key is an integer (`i16`, `i32` or `i64`, raw or typed:
`StationId`).

## In a transaction

Each method runs in what its [`Db`](api:zeste::db::Db) is. Several writes that must succeed
or fail together go in a transaction:

```rust
let tx = db.begin().await?;
let train = train.insert(tx.db()).await?;
for wagon in wagons {
    Wagon { train_id: train.id, ..wagon }.insert(tx.db()).await?;
}
tx.commit().await?;   // without it, nothing is kept
```

A transaction that is dropped without `commit` is rolled back. Inside a
request's write (a resource's [hook](../inputs.md#hooks)), `ctx.db` is
already the write's transaction: write with it, and do not begin another
one (zeste has no nested transactions).

## Writes that skip the model's behaviours

`insert`, `save` and `update` run the model's
[behaviours and hooks](behaviours-and-hooks.md): they set `updated`,
render a text, move a journey's stops. The `_raw` variants do the same
writes without them, and do not read the row again:

| Method | Runs behaviours and hooks | Reads the row again |
| --- | --- | --- |
| `insert(&db)` | yes | yes (it answers it) |
| `insert_raw(&db)` | no | yes (it answers it) |
| `save(&db)` | yes | yes |
| `save_raw(&db)` | no | no |
| `update(&db, &[…])` | yes | yes |
| `update_raw(&db, &[…])` | no | no |

Use them for an import that keeps its own times, or to repair data
without triggering what a normal write does.

## Objects or rows?

The same change can be written on an object, or as a statement on rows:

```rust
// an object
tag.name = "Rust".into();
tag.update(&db, &[TagColumn::Name]).await?;

// rows
db.execute(&Update::<Tag>::new()
    .set(Tag::name(), "Rust".to_owned())
    .filter(Tag::id().eq(tag.id)))
    .await?;
```

| | Object writes | Row statements (`Insert`, `Update`, `Delete`) |
| --- | --- | --- |
| How many rows | one, by its key | any number, by a filter |
| Behaviours and hooks | run | never run |
| Reading back | the object is up to date | `insert` answers the row; `execute` the count |
| A value computed by the database | no | yes: `.set(Station::platforms(), Station::platforms() + 1)` |
| In Django | `obj.save()` | `QuerySet.update()`, `.delete()` |

Use objects for "this train", rows for "every train of this depot". As in
Django, where `QuerySet.update()` sends no signal, a statement on rows
runs none of the model's hooks.

## Every method

| Method | What it does |
| --- | --- |
| `insert(&db)` | every column but an identity key (a `manual_key` one is written), generated columns and columns read through SQL; runs behaviours and hooks; answers the row as the database has it |
| `insert_raw(&db)` | the same, without behaviours or hooks |
| `save(&db)` | every column but the key, generated and read ones; runs behaviours and hooks; reads the row again. A row that is not there is `Error::NotFound` |
| `save_raw(&db)` | the same, without behaviours or hooks, and without reading the row again |
| `update(&db, &[columns])` | these columns, and what the behaviours add (`updated`); runs hooks; reads the row again |
| `update_raw(&db, &[columns])` | the same, without behaviours or hooks, and without reading the row again |
| `refresh(&db)` | reads the row again; `Error::NotFound` when it is gone |
| `delete(&db)` | one `DELETE` by the key; runs the `deleting` hooks before; answers 0 or 1 |
| `delete_cascade(&db, tables)` | the object and what the models say depends on it, table by table; refused by a `restrict` relation; answers what went. Only for a model whose key is an integer |

Next: [Behaviours and hooks](behaviours-and-hooks.md).
