# Rows of your own: `#[derive(Row)]`

A tuple is quick to write where the query is, but its values have no
names (`row.7`), it stops at twelve columns, and the same list of
columns, written again in another function, may drift from the first.
A struct that derives [`Row`](api:zeste::Row) says, for each field, where its column comes
from. From that one list the derive writes the columns to select, in the
fields' order, and the reading of a row: they cannot drift apart. The
struct can be passed around, returned, and sent as an [action's
answer](../actions.md#what-it-answers).

> **Coming from Django:** a `values()` dictionary has its keys, but
> nothing says their types. A `Row` is the struct `values()` would be,
> checked when the code compiles.

To read a whole model and a few values beside it, neither is needed:
[`also`](selecting.md#also).

## A first row {#rows-with-names}

Here, a station's sheet of thirteen columns, one more than a tuple
reads:

```rust
{{#include ../../queries-project/src/selecting.rs:sheet}}
```

```rust
{{#include ../../queries-project/src/selecting.rs:thirteen}}
```

```sql
{{#include ../../queries-project/out/selecting-thirteen.sql}}
```

```text
{{#include ../../queries-project/out/selecting-thirteen.txt}}
```

`#[row(of = Station)]` names the model whose queries the struct reads.
`StationSheet::columns()` is selected as a tuple would be, and makes the
query a [`Query<Station, StationSheet>`](api:zeste::query::Query): `db.rows(&query)` is then a
`Vec<StationSheet>`, nothing written. The query is filtered, ordered,
grouped and counted after its `select` as before.

## Where each field's column comes from

| On the field | Its column |
| --- | --- |
| nothing | the model's column of the field's name: `code` is `Station::code()` |
| `#[row(from = region.name)]` | a path from the model: `Station::region().name()` |
| `#[row(expr = Station::departures().count())]` | any expression: an [aggregate](aggregates.md), an [extra](selecting.md#extra), a [sub-query](subqueries.md), a [tree's](trees.md) depth |
| `#[row(expr = \|s\| s.arrivals().count())]` | the same, as a closure on the model's path (`StationPath`) |
| `#[row(skip)]` | none: the field is not read (below) |
| `#[row(hidden)]` | its column, as without it: read, but not sent nor described ([below](#hidden)) |
| `#[row(nested = region)]` | another row, of the model at the end of the relation ([below](#nested-rows)) |

An `expr` is Rust, written as it would be in a tuple. A relation that
another crate declares is a trait's method, which the module imports, as
any code that uses it: `Station::departures()` needs
`timetable_models::StationDepartures`, and the closure's
`s.arrivals()` needs `StationPathArrivals`, the same relation on a
path. Without the import, the compiler says so, at the attribute, and
names the trait.

## What is checked when the code compiles

A row is held to what a tuple's elements are held to: each field's type is the one its column gives, and a value
that may be null is an `Option`. A count read as an `i32`, a nullable
column read as a `String`, a path misspelt, do not compile:

```text
{{#include ../../queries-project/out/selecting-row-count-i32.txt}}
```

```text
{{#include ../../queries-project/out/selecting-row-misspelt.txt}}
```

A nullable value read as a value says, in the same way, "a
`std::option::Option<i32>` cannot be read as a `i32`". The columns are
those of the model the row names: selected on a query of another model,
they do not compile either:

```text
{{#include ../../queries-project/out/selecting-row-other-model.txt}}
```

No name is looked up when the rows are read: the columns are read by
their positions, which the derive wrote.

## Values computed in Rust: `skip`

A field marked `#[row(skip)]` is not read: it takes its type's `Default`,
and the code sets it after the rows are read (a distance computed from
two positions, a status decided from two lists), as a serializer's
computed field. The sample's wagons, as the `rooms` action answers them,
read their own columns and leave `taken` and `free` to the code, which
counts the journey's reservations after ([Rows as the
answer](../actions.md#rows-as-the-answer)):

```rust
// sample/crates/booking/booking-ops/src/lib.rs
{{#include ../../../sample/crates/booking/booking-ops/src/lib.rs:28:33}}
```

## Read, not sent: `hidden` {#hidden}

A field marked `#[row(hidden)]` is read like any other, and the code
reads it, but the row's JSON leaves it out, and so does its schema in the
OpenAPI document: serde's `skip_serializing`, for a row. It is for a
column the code needs and the client does not: a key the rows are
grouped by, a value an answer is computed from.

```rust
{{#include ../../queries-project/src/selecting.rs:hidden}}
```

```rust
{{#include ../../queries-project/src/selecting.rs:hidden-query}}
```

```sql
{{#include ../../queries-project/out/selecting-hidden.sql}}
```

```json
{{#include ../../queries-project/out/selecting-hidden.txt}}
```

`hidden` and `skip` are opposites (a hidden field is read, a skipped one
is not): both on one field do not compile, nor does `name = "…"` on a
field that is not sent.

## Sent as JSON: a row as an answer {#sent-as-json}

A `Row` serializes itself (it writes `Serialize` and [`JsonSchema`](api:trait@zeste::JsonSchema)), in
its fields' order, under the fields' names, or the name
`#[row(name = "…")]` gives, without its `hidden` fields. A key whose model has a prefix
(`#[model(prefix = "note")]`) is sent with it, as the serializers send
it. So a `Vec` of rows is an [action's
answer](../actions.md#what-it-answers), described in the OpenAPI
document. Choosing fields with `?fields=`, hiding them by rule, answering
in a mode stay a [serializer's](../serializers.md) job: a `Row` is a
fixed answer.

## Rows inside a row: `nested` {#nested-rows}

A field may be another row, of the model at the end of a relation to
one: `#[row(nested = region)]`. It is read in the same query: its columns
are written from the path (`Station::region()`), which joins the table,
and appended to the select list; sent as JSON, it is an object inside
the object.

```rust
{{#include ../../queries-project/src/selecting.rs:nested}}
```

```rust
{{#include ../../queries-project/src/selecting.rs:nested-query}}
```

```sql
{{#include ../../queries-project/out/selecting-nested.sql}}
```

```json
{{#include ../../queries-project/out/selecting-nested.txt}}
```

`RegionPlace` is read here at the end of `Station::region()`, and
`RegionBrief` at the end of `Station::region().parent()`: a row is
written from whatever path it is given, and may nest in its turn. The
same `RegionPlace` read on a query of regions,
`Query::<Region>::new().select(RegionPlace::columns())`, is written from
the region itself.

**Behind a nullable key, an `Option`.** The parent may be missing: the
field is an `Option<RegionBrief>`, and one column more is read, whether
the parent's key is null (`("region__parent"."id" IS NOT NULL)` above).
No parent: `None`; a parent: the row, whose fields are what they are
for any region (its `name` is a `String`, not an `Option`). A plain
`RegionBrief` there does not compile:

```text
{{#include ../../queries-project/out/selecting-nested-not-option.txt}}
```

**A row nests where its columns are written from its path.** Fields
without an attribute, `from` and `nested` are; an `expr` is when it is a
closure, `|r| r.stations().count()`, called with the path the row is
read at. An `expr` written from the model's root,
`Region::children().count()`, counts the children of the query's region,
wherever the row stands: such a row reads the queries of its own model,
and nesting it does not compile, with the field to write as a closure:

```text
{{#include ../../queries-project/out/selecting-nested-root-expr.txt}}
```

The rest is checked the same way: the nested row is a row of the model
the path leads to (`#[row(of = Region)]`), `nested` names a relation
(`region`, not `region_id`), and a relation to many (`stations`) is not
one row: a list is read by a query of its own, or answered by a
[serializer's nested field](../serializers.md). The sentences are in
[Compile errors](../errors.md#rows).

In the OpenAPI document, a nested row is a schema of its own,
`RegionBrief`, referenced (`$ref`) wherever it is nested or answered;
its keys keep their prefixes inside the nested object. A row that nests
another cannot be a [CTE's columns](#a-ctes-columns): a nested row is
several columns under one field, which a CTE cannot name.

## A CTE's columns {#a-ctes-columns}

A row also describes the columns of a CTE: `Cte::of("busy", query)`, on
a query that selected `Busy::columns()`, has its columns named after the
fields and read typed, `busy.c().station()`. A recursive CTE's row has no
model, `#[row(cte)]`. See [A CTE whose columns are a
row](ctes-and-unions.md#a-ctes-columns-as-a-row).

## Reference

Every attribute of the derive is in the queries' reference: [`#[derive(Row)]`](reference.md#derive-row).
Its compile errors are listed in [Compile errors](../errors.md#rows).

Next: [Expressions](expressions.md).
