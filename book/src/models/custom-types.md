# Types of your own

A column can hold a type of your application: a status among a few
values, a level stored as a number, a code with rules of its own. Django
does the first with `models.TextChoices` and `choices=`, the others with a
custom `Field` subclass.

In zeste the first is a derive, [`TextChoices`](api:derive@zeste::TextChoices), and covers most cases. A
type that is not a text is written by hand, with two traits.

The examples come from a few models of the book's own
(`book/queries-project/src/lab.rs`), run on PostgreSQL.

## A column of choices: `TextChoices`

In Django:

```python
class Order(models.Model):
    class Status(models.TextChoices):
        DRAFT = "draft", "Draft"
        SENT = "sent", "Sent"
        PAID = "paid"

    status = models.CharField(max_length=10, choices=Status, default=Status.DRAFT)
```

In zeste, the values are an `enum` with [`#[derive(TextChoices)]`](api:derive@zeste::TextChoices), each
variant with its value and its label:

```rust
{{#include ../../queries-project/src/lab.rs:order-status}}
```

and the column's type is that enum:

```rust
{{#include ../../queries-project/src/lab.rs:order}}
```

```sql
{{#include ../../queries-project/out/ddl-order.txt}}
```

The column is a text of `max_length`, `character varying(10)`, which
holds the value of a variant. A type of your own with a `max_length` is a
text column: there is no `sql = "…"` to give. `#[default]` is the variant
that `Default` gives; keep it the column's SQL default, as here.

### What the one declaration gives

From the enum alone:

- **the values and the labels**: `value()`, `label()`, and `CHOICES`, the
  list of both. A choice without a label gets the variant's name, spaced:

```rust
{{#include ../../queries-project/src/models.rs:choices}}
```

```text
{{#include ../../queries-project/out/choices-said.txt}}
```

- **the labels in other languages**, with zeste's feature `translate`:
  each label is a text of the crate's catalogue (`locale/<code>.po`),
  `status.label_in(lang)` gives it translated, `label()` stays the
  master's; `#[choice("x", "Cancelled", ctx = "booking")]` gives a label
  its context ([Translations](../translations.md#choices));
- **the column**, read and written as the value;
- **the JSON**, sent as the value, `{{#include ../../queries-project/out/choices-json.txt}}`,
  and read from one. An input refuses a value that is not a choice, with
  DRF's message (`"\"lost\" is not a valid choice."`, in the
  [tutorial](../tutorial/part4-lists.md#a-field-of-choices));
- **a filter's values**, `?status=withdrawn`, refused when they are not
  choices;
- **the OpenAPI document**: an enumeration, with the labels as
  `x-enum-descriptions`, for the field and for the filter;
- **the comparisons in queries**, with a variant:

```rust
{{#include ../../queries-project/src/models.rs:compare}}
```

```sql
{{#include ../../queries-project/out/choices-compare.sql}}
```

A column of choices compared with a string does not compile. From the
tutorial's hook, `Book::status().eq("withdrawn")`:

```text
{{#include ../../tutorial-project/out/p5-mistake-status.txt:10:13}}
```

In Django, `filter(status="withdrawm")` finds nothing, and nothing says
why.

The derive and its trait are in [`zeste::prelude`]: `value()` and `label()`
need no other import.

### Values from before the choices

A table that existed before its choices often holds other values:
written by an older version, by hand, by another program. Read by the
enum, such a value is an error when its row is read, which names it and
says what to do:

```rust
{{#include ../../queries-project/src/models.rs:strict-read}}
```

```text
{{#include ../../queries-project/out/choices-strict-read.txt}}
```

When the table may hold such values, the enum says so, with one more
variant that keeps them:

```rust
{{#include ../../queries-project/src/lab.rs:kept-status}}
```

A value that is not a choice is then read into `Other`, written back as
it was (saving the object loses nothing), sent to a client as it is, and
can be asked for in a filter:

```rust
{{#include ../../queries-project/src/models.rs:kept-read}}
```

```text
{{#include ../../queries-project/out/choices-kept-read.txt}}
```

```rust
{{#include ../../queries-project/src/models.rs:kept-filter}}
```

counts the {{#include ../../queries-project/out/choices-kept-filter.txt}} archived orders. A client can still only *send* a
choice: as Django, zeste validates what it writes, not what it reads. A
`match` on the enum has an arm for `Other`: each place decides what an
old value means.

There is no "unknown" variant that would drop the value: saving the
object would then write something else over it, silently.

In the OpenAPI document, a type that keeps other values is a text whose
known values are told, not an enumeration: an answer may hold another.

### Knowing what a table holds: `zeste dbcheck`

`zeste dbcheck` reads every column whose type is an enum of choices, and
says the values that are not choices, with their number of rows. With the
first enum, then with the one that keeps them:

```text
{{#include ../../queries-project/out/choices-dbcheck.txt}}
```

"cannot be read" makes the command fail: these rows are errors waiting
for a request. It is how you know, enum by enum, whether
`#[choice(other)]` is needed. `dbcheck` reads whole tables: run it by
hand, or in a deployment, against the real data.

> **Coming from Django:** `choices=` checks what a form or a serializer
> writes, but the code compares strings, and the database may hold
> anything. In zeste the column's type is the enum: the code cannot hold a
> status that does not exist, and `dbcheck` says what the table holds.

### A list of choices

A `Vec` of an enum of choices is a PostgreSQL array of their values:
Django's `ArrayField(CharField(choices=…))`. `max_length` applies to
each element:

```rust
{{#include ../../queries-project/src/lab.rs:note-label}}
```

```sql
{{#include ../../queries-project/out/ddl-note.txt}}
```

Each element is read as its choice; an element that is not one is kept by
`#[choice(other)]`, as a single value is:

```rust
{{#include ../../queries-project/src/arrays.rs:read}}
```

```text
{{#include ../../queries-project/out/arrays-read.txt}}
```

and written back as it was. With an enum that keeps nothing else, reading
such a row is an error that names the value:

```text
{{#include ../../queries-project/out/arrays-strict-read.txt}}
```

The lookups of arrays, `overlaps` (at least one, `&&`) and `contains`
(every one, `@>`), take the enum's choices
([Lookups](../queries/lookups.md#arrays)); a text does not compile:

```text
{{#include ../../queries-project/out/arrays-text.txt:1:4}}
```

An input field `Option<Vec<StrictLabel>>` checks each element, and so
does a filter's:

```rust
{{#include ../../queries-project/src/arrays.rs:input}}
```

```json
{{#include ../../queries-project/out/arrays-input.txt}}
```

In the OpenAPI document, the field is an array whose items are the
enumeration:

```json
{{#include ../../queries-project/out/arrays-schema.txt}}
```

`zeste dbcheck` reads each element, and counts each value that is not a
choice with the rows that hold it, once per row: below, row 3 holds `old`
twice. With the strict enum, then with the one that keeps the values:

```text
{{#include ../../queries-project/out/arrays-dbcheck.txt}}
```

## A PostgreSQL enumerated type: `EnumType` {#enum-types}

When the set of values is closed and the database must enforce it,
store them in a PostgreSQL enumerated type (`CREATE TYPE … AS ENUM`)
rather than in a text. The enum is written as one of choices, with
[`#[derive(EnumType)]`](api:derive@zeste::EnumType) in place of
`TextChoices`:

```rust
/// A driver's grade: a PostgreSQL enumerated type (`driver_grade`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, EnumType)]
pub enum DriverGrade {
    #[default]
    #[choice("trainee", "Trainee")]
    Trainee,
    #[choice("driver", "Driver")]
    Driver,
    #[choice("instructor", "Instructor")]
    Instructor,
}

#[column(db_default = "'trainee'")]
pub grade: DriverGrade,      // "grade" driver_grade NOT NULL DEFAULT 'trainee'
```

The column needs no attribute: its type is the enum's, named after it in
snake case (`DriverGrade`: `driver_grade`), or as `#[enum_type(name =
"grade")]` says. A `Vec<DriverGrade>` is an array, `driver_grade[]`.
Everything an enum of choices gives is there: comparisons, filters, the
JSON, the labels in the OpenAPI document. A variant without
`#[choice(..)]` has its name in snake case as value (`InProgress`:
`in_progress`).

What differs from a text:

- **The domain's migrations create the type**, before the tables, and
  change it when its variants change: see [Migrations](../migrations.md#enum-types).
  A type used by the models of two domains is created by the first.
- **The database refuses any other value**: no variant keeps the others
  (`#[choice(other)]` does not compile).
- **The values sort in their order of declaration**, not alphabetically:
  an `ORDER BY`, a cursor, and `gt`/`lt` follow it.
- **`zeste dbcheck`** compares the labels with the database's: one the
  database lacks (writing it fails), one the enum lacks (its rows cannot
  be read), another order (said).

Which to choose: a text with `TextChoices` for a table Django also
writes (Django has no enumerated type), for values from before the
choices (`Other`), or a set that changes often; an `EnumType` for a closed
set the database must hold to, in a table only zeste writes.

## A type that is not a text

For a value stored in another SQL type, write the type and two traits:

| What | Why |
| --- | --- |
| `#[column(sql = "…")]` on the field | zeste cannot guess the SQL type of a type it does not know |
| `Debug`, `Clone` and `Default` | the model derives them, and a model read partially fills the columns it did not read with their default |
| [`zeste::query::ToValue`] | how the value is sent to the database: in an insert, an update, or a comparison |
| [`zeste::db::FromSql`](api:zeste::db::FromSql) | how the value is read from a row; zeste re-exports the driver's trait (and [`Type`](api:zeste::db::Type), the SQL type it is given), so the crate needs no dependency of its own |

A level stored as a `smallint`:

```rust
{{#include ../../queries-project/src/lab.rs:level}}
```

```sql
{{#include ../../queries-project/out/ddl-alarm.txt}}
```

[`ToValue`](api:zeste::query::ToValue) turns the value into a [`zeste::query::Value`], the type of every
query parameter: `Text`, `Int`, `Float`, `Bool`, `Date`, `Timestamp`,
`Json`, arrays, and `Binary` for a type sent in PostgreSQL's binary form.
`FromSql` reads the column with the driver's own implementation (here an
`i16`), then turns it into a `Level`. A value that is not a level is an
error when the row is read.

The column then has a path of type [`Path<Level>`](api:zeste::query::Path), which compares with a
`Level`:

```rust
{{#include ../../queries-project/src/models.rs:level-use}}
```

```text
{{#include ../../queries-project/out/level-use.txt}}
```

To send the field in a [serializer](../serializers.md) or read it in an
[input](../inputs.md), the type also needs `serde`'s `Serialize` and
`Deserialize`, and [`zeste::api::openapi::JsonSchema`] (the
[OpenAPI](../openapi.md) document describes every field). Without
[`JsonSchema`](api:trait@zeste::JsonSchema), the serializer does not compile. `TextChoices` writes all
three; a type written by hand writes them itself.

### A type from another crate

A type of a crate of yours, or of a plugin, is written the same way: the
two traits, and `#[column(sql = "…")]` on **each** field of each model
that holds it. The model derive reads a column's SQL type from its Rust
type's name, and knows only zeste's own; a trait the type would say its
SQL type with, once, is in zeste's TODO. The [plugin of the
book](../plugin-crate.md#a-column-type-of-its-own) has one, `Money`,
cents in a `bigint`.

### Other examples

- **A newtype** (`pub struct Siret(String)`): `ToValue` gives
  `Value::Text(self.0)`, `FromSql` reads a `&str` and checks it.
- **A PostgreSQL enumerated type** (`CREATE TYPE mood AS ENUM …`):
  [`EnumType`](#enum-types); [`zeste::db::types::EnumValue`] holds any
  label, untyped ([Fields](fields.md#enumerated-types)).

## Reference

### `#[derive(TextChoices)]`

| On | Attribute | Means |
| --- | --- | --- |
| a variant without data | `#[choice("value", "Label")]` | its value in the column and the JSON, and its label |
| a variant without data | `#[choice("value")]` | the label is the variant's name, spaced |
| one variant `Other(String)` | `#[choice(other)]` | keeps the values that are not choices |
| a variant | `#[default]` | the variant of `Default`, with `#[derive(Default)]` |

What it implements: [`zeste::query::TextChoices`] ([`value()`](api:zeste::query::TextChoices::value), [`label()`](api:zeste::query::TextChoices::label),
[`CHOICES`](api:zeste::query::TextChoices::CHOICES), [`choice(text)`](api:zeste::query::TextChoices::choice), [`from_value(text)`](api:zeste::query::TextChoices::from_value)), `Display`, `FromStr`
(`"\"old\" is not a valid choice."` for a value that is not one),
[`ToValue`](api:zeste::query::ToValue), `FromSql`, `Serialize`, `Deserialize`, [`JsonSchema`](api:trait@zeste::JsonSchema), and
[`ParamType`](api:zeste::api::ParamType) for filters and parameters.

The derive refuses, at the variant: a variant without its
`#[choice(..)]`, two choices of the same value, and a `#[choice(other)]`
on a variant that does not hold a `String` ([Compile errors](../errors.md#choices)).

### `#[derive(EnumType)]`

As `TextChoices`, and:

| On | Attribute | Means |
| --- | --- | --- |
| the enum | `#[enum_type(name = "…")]` | the type's name in the database; by default the enum's name in snake case |
| a variant without data | nothing | its name in snake case as value, spaced as label |

It also implements [`zeste::query::EnumType`] (`NAME`, `ARRAY`). It
refuses `#[choice(other)]`, a label over 63 bytes, and a name that is
not a lower-case identifier of 63 bytes at most.

Next: [Primary keys](primary-keys.md).
