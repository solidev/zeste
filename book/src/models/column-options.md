# Column options

The Rust type of a field gives the SQL type of its column. Everything
else about the column is said with `#[column(..)]`, written above the
field:

```rust
#[column(max_length = 12, db_default = "'active'", index)]
pub status: String,
```

This page takes each key in turn. There are eight:

| Key | What it does | Django |
| --- | --- | --- |
| [`max_length = n`](#max_length-the-length-of-a-text) | a text of at most `n` characters | `max_length=` |
| [`format = "…"`](#format) | what the text or the number is: `email`, `uri`, `money-cents` | `EmailField`, `URLField` |
| [`db_default = "SQL"`](#db_default-the-databases-default) | the column's default, in SQL | `db_default=` |
| [`default = value`](#default-a-value-for-the-inputs) | a Rust value, what a generated input writes on a creation | `default=` |
| [`unique`](#unique-one-row-per-value) | a unique constraint on the column | `unique=True` |
| [`index`](#index-an-index-on-the-column) | an index on the column | `db_index=True` |
| [`sql = "type"`](#sql-the-sql-type-said-explicitly) | the SQL type, when zeste cannot tell it | a custom field's `db_type()` |
| [`generated = "SQL"`](#generated-a-column-the-database-computes) | a column the database computes | `GeneratedField` |
| [`read = "SQL"`](#read-a-column-read-through-an-expression) | an expression the column is read through | |

A key that does not exist is a compile error that lists the right ones:

```text
error: unknown key: expected `max_length`, `format`, `sql`, `default`, `db_default`, `unique`, `index`, `read`, `generated` or `spatial_index`
   |
   | #[column(max_lenght = 3)]
   |          ^^^^^^^^^^
```

The primary key is not one of them, as `primary_key=True` is in Django: it
is said on the model, `#[model(pk = "siren", manual_key)]`
([Primary keys](primary-keys.md)). `#[column(primary_key)]` says so.

## `max_length`: the length of a text

```rust
#[column(max_length = 50)]
pub short: String,               // "short" character varying(50) NOT NULL

#[column(max_length = 20)]
pub codes: Vec<String>,          // "codes" character varying(20)[] NOT NULL
```

On a `String`, it makes a `character varying(n)` instead of a `text`. On a
`Vec<String>`, it applies to each element. On a [`File`](fields.md#files),
it is the length of the file's key.

The database refuses a longer value. The [input](../inputs.md) checks it
earlier, with a clear message, when it has the same key:
`#[input(max_length = 50)]`.

## `format`: what a text or a number is {#format}

An address, or an amount in cents, is a text or a number to PostgreSQL.
The column says what it is, for the inputs and the screens:

```rust
// crates/zeste/tests/limits.rs
{{#include ../../../crates/zeste/tests/limits.rs:column}}
```

| `format` | The column | An input |
| --- | --- | --- |
| `"email"` | a text | refuses what does not read as an email address |
| `"uri"` | a text | refuses what is not an `http://` or `https://` address |
| `"money-cents"` | a whole number | takes any amount: the word is for the screens, which show `1250` as `12.50` and ask for it so |

The inputs and the outputs written from the model (`fields = all`) take
it, as they take `max_length`, and the [OpenAPI
document](../openapi.md) says it (`"format": "money-cents"`). A field
written by hand says it itself: `#[input(format = "email")]`,
`#[field(format = "email")]`, and `#[computed(.., format =
"money-cents")]` for a total that is no column. The currency is not said:
a column does not know it.

The list is closed: another word, or a format on a column it is not for,
does not compile. The database checks nothing, and there is no migration:
a row written in SQL is not held to it.

## `db_default`: the database's default

```rust
#[column(db_default = "'draft'", max_length = 10)]
pub status: String,              // "status" character varying(10) NOT NULL DEFAULT 'draft'
#[column(db_default = "0")]
pub count: i32,                  // "count" integer NOT NULL DEFAULT 0
#[column(db_default = "false")]
pub archived: bool,              // "archived" boolean NOT NULL DEFAULT false
#[column(db_default = "now()")]
pub created: Timestamp,      // "created" timestamp with time zone NOT NULL DEFAULT now()
#[column(db_default = "CURRENT_DATE")]
pub borrowed_on: Date,      // "borrowed_on" date NOT NULL DEFAULT CURRENT_DATE
#[column(db_default = "'{}'")]
pub labels: Vec<String>,         // "labels" text[] NOT NULL DEFAULT '{}'
#[column(db_default = "'{}'::jsonb")]
pub extra: Json,                 // "extra" jsonb NOT NULL DEFAULT '{}'::jsonb
```

**`db_default` is SQL, not Rust.** The string is copied as it is after
`DEFAULT` in the table's definition. That is why a text default has its
own quotes inside the Rust string: `"'draft'"` is the SQL text `'draft'`,
while `"draft"` would be the name of a column, and the migration would
fail.

| You want | Write |
| --- | --- |
| a text | `db_default = "'draft'"` |
| a number | `db_default = "0"`, `db_default = "1.5"` |
| a boolean | `db_default = "false"` |
| the time of the insert | `db_default = "now()"` |
| the day of the insert | `db_default = "CURRENT_DATE"` |
| an empty array | `db_default = "'{}'"` |
| an array with values | `db_default = "'{rail,night}'"` |
| an empty JSON object | `db_default = "'{}'::jsonb"` |
| a random UUID, as text | `db_default = "gen_random_uuid()::text"` |

**When the default is used.** The database uses it when an `INSERT` does
not name the column. Three cases:

- An insert built with [`Insert`](api:zeste::query::Insert) that does not set the column:

  ```rust
  // no `status` given: the row gets 'draft'
  let order: Order = db.insert(&Insert::<Order>::new()).await?;
  ```

- A creation through a resource whose client did not send the field (when
  the input does not give a default of its own).
- An insert written in SQL.

An object written with [`order.insert(&db)`](writing.md) gives *every*
column, since a Rust struct has no "missing" field, so the column's
default is not used there.

> **Coming from Django:** `db_default` is Django 5's `db_default=`: the
> database's own default, used by every insert, whoever writes it: the
> API, a script, `psql`. Django's `default=`, a Python value, is zeste's
> [`default`](#default-a-value-for-the-inputs). A default that depends on
> the request (the user who creates the row) belongs to the resource's
> [hook](../inputs.md#hooks).

## `default`: a value for the inputs

```rust
#[column(max_length = 4, default = StructureStatus::Active)]
pub status: StructureStatus,
#[column(max_length = 100, default = String::new())]
pub name: String,
```

`default` is a Rust expression of the column's type, as Django's
`default=`. No migration reads it: the table has no default. It is what an
input [generated from the model](../inputs.md#what-the-model-gives) writes
when a creation does not send the field, and the field is then not
required. An expression of another type is a compile error, at the model.

A string literal is refused: it would be SQL, the `db_default` that
`default` was before:

```text
error: `default` is a Rust value; `"'open'"` is SQL: write `db_default = "'open'"`
```

A column may have both: the database's default for the other writers, the
Rust value for the API.


## `unique`: one row per value

```rust
#[column(unique, max_length = 20)]
pub code: String,
// "code" character varying(20) NOT NULL CONSTRAINT "lab_options_code_key" UNIQUE

#[column(unique = "lab_options_slug_uniq", max_length = 20)]
pub slug: String,
// "slug" character varying(20) NOT NULL CONSTRAINT "lab_options_slug_uniq" UNIQUE
```

The constraint is named `<table>_<column>_key`, PostgreSQL's own
convention. Give a name (`unique = "…"`) only to describe a database
whose constraint already has another one.

Several `NULL`s do not break a unique constraint: PostgreSQL counts each
`NULL` as different. For columns that are unique *together*, or to count
`NULL`s as equal, use [`#[unique(..)]`](constraints.md#unique-together)
on the struct.

When a write breaks the constraint, a resource answers 400, not 500.
Declare it on the input too (`#[input(model = Train, unique(number))]`)
and the client gets the message on the field.

## `index`: an index on the column

```rust
#[column(index)]
pub rank: i32,
// CREATE INDEX "lab_options_rank_idx" ON "lab_options" ("rank");

#[column(index = "lab_options_score_idx")]
pub score: i32,
// CREATE INDEX "lab_options_score_idx" ON "lab_options" ("score");
```

The index is named `<table>_<column>_idx`, unless a name is given.

You do not need `index` on:

- a **foreign key**: it gets an index by itself
  ([Foreign keys](foreign-keys.md));
- a **unique** column: the unique constraint is an index already;
- the **primary key**.

Add one on a column that lists often filter or sort on (a status, a
date). For an index on several columns, on an expression, or of another
kind than a B-tree, see [Indexes and constraints](constraints.md).

## `sql`: the SQL type, said explicitly

```rust
#[column(sql = "inet")]
pub address: zeste::db::types::Inet,

#[column(sql = "numeric(10, 2)")]
pub price: zeste::db::types::Decimal,

#[column(sql = "geography(Point,4326)")]
pub position: Option<zeste::db::geo::Point>,
```

`sql` replaces the type zeste would choose. It is required for the types
listed in [Types that need their SQL type](fields.md#types-that-need-their-sql-type)
and for [your own types](custom-types.md). The string is copied as it is
into the table's definition.

It can also replace a type zeste knows, when an existing database has
another one: `#[column(sql = "character varying(254)")] pub email:
String` describes a column whose length is not a rule you want to
repeat in `max_length`.

## `generated`: a column the database computes

```rust
#[column(generated = "md5(body)")]
pub body_hash: String,
// "body_hash" text GENERATED ALWAYS AS (md5(body)) STORED NOT NULL
```

A *generated column* is computed by PostgreSQL from the other columns of
its row, at every insert and update: Django's `GeneratedField`. The
expression is SQL, and can only use columns of the same row.

zeste never writes a generated column: not in an object's `insert` or
`save`, not in an input. It reads it like any other column, filters and
sorts on it. Uses: a hash for a uniqueness, a lower-case copy for a
search, a total of two columns.

## `read`: a column read through an expression

```rust
#[column(sql = "geometry(Point,4326)", read = "ST_AsGeoJSON({})::jsonb")]
pub geom: Json,
```

`read` is SQL that the column is read *through*: `{}` stands for the
column. Here the database stores a PostGIS geometry, and zeste reads it as
GeoJSON, into a `Json` (any JSON).

Filters and orderings still see the stored column, not the expression.
And since zeste could not write the value back in the stored type, it
never writes a column that has `read`: it is read-only for zeste.

`read` is mostly for databases you describe but do not control. For
geography, the [`Point` and shape types](../geography.md) are usually
better: they read and write.

## Combining keys

Keys combine, in any order:

```rust
#[column(max_length = 10, db_default = "'draft'", index)]
pub status: String,
```

Some combinations make no sense, and the derive does not always stop
them: a `db_default` on a `generated` column, an `index` on a `unique` one.
Keep each column to the keys it needs.

Next: [Types of your own](custom-types.md).
