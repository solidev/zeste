# Fields and column types

Each field of a model struct is a column of its table. zeste reads the
field's Rust type and chooses the SQL type from it. This page lists every
type zeste knows, with the column it gives, and how its values look in
JSON when a resource sends them.

The SQL on this page is what `zeste schema` prints for a model of the
book's own that has one field per type
(`book/queries-project/src/lab.rs`):

```rust
{{#include ../../queries-project/src/lab.rs:everything}}
```

```sql
{{#include ../../queries-project/out/ddl-everything.txt}}
```

The sections below take the types one by one.

## `NULL` is `Option`

A column is `NOT NULL` unless its field is an `Option`:

```rust
pub body: String,            // "body" text NOT NULL
pub maybe: Option<String>,   // "maybe" text
```

This is Django's `null=True`. There is no separate `blank=True`: what a
client may leave empty is decided by the [input](../inputs.md), not by
the model.

`Option` works with every type on this page, arrays included:
`Option<Vec<i32>>` is a nullable `integer[]`.

## Numbers

```rust
pub big: i64,        // "big" bigint NOT NULL
pub int: i32,        // "int" integer NOT NULL
pub small: i16,      // "small" smallint NOT NULL
pub double: f64,     // "double" double precision NOT NULL
pub single: f32,     // "single" real NOT NULL
```

| Rust | PostgreSQL | Django | JSON |
| --- | --- | --- | --- |
| `i64` | `bigint` | `BigIntegerField` | `42` |
| `i32` | `integer` | `IntegerField` | `42` |
| `i16` | `smallint` | `SmallIntegerField` | `42` |
| `f64` | `double precision` | `FloatField` | `4.2` |
| `f32` | `real` | | `4.2` |

There are no unsigned types (`u32`, `u64`): PostgreSQL has none. Use the
signed type, and a [check constraint](constraints.md#checks) if the value
must be positive (Django's `PositiveIntegerField`).

A path has its column's type: `Wagon::position()`, an `i32` field, is a
[`Path<i32>`](api:zeste::query::Path), and what is read from it is an `i32`. In comparisons, every
integer column compares with an integer of any width, and every float
column with a float of either: `Wagon::position().eq(1)` works, and so
does a comparison with an `i64` variable ([Conditions](../queries/conditions.md#what-a-path-compares-with)).

For exact decimals (prices), see [Decimals](#decimals) below.

## Booleans

```rust
pub flag: bool,      // "flag" boolean NOT NULL
```

Django's `BooleanField`. JSON `true` or `false`.

## Texts

```rust
pub body: String,                    // "body" text NOT NULL
#[column(max_length = 50)]
pub short: String,                   // "short" character varying(50) NOT NULL
```

A `String` is a `text` column, of any length: Django's `TextField`. With
`max_length = n`, it is a `character varying(n)`: Django's `CharField`.

In PostgreSQL the two are stored the same way and are as fast. The
length is a rule about the data, not an optimisation. Use `max_length`
when there is a real limit (a code, a name), and `text` otherwise.

The [input](../inputs.md) does not read the model's `max_length` by
itself: give it there too (`#[input(max_length = 50)]`, which `zeste add
resource` writes for you), so that a client gets a clear error on the
field rather than a database error.

Django's `EmailField`, `SlugField`, `URLField` are all `CharField`s with a
validation. In zeste the column is a `String`; the validation goes in the
input.

## Dates and times

```rust
use jiff::Timestamp;
use jiff::civil::{Date, DateTime};

pub day: Date,            // "day" date NOT NULL
pub moment: Timestamp,    // "moment" timestamp with time zone NOT NULL
pub local: DateTime,      // "local" timestamp without time zone NOT NULL
```

| Rust | PostgreSQL | Django | JSON |
| --- | --- | --- | --- |
| `jiff::civil::Date` | `date` | `DateField` | `"2026-11-27"` |
| `jiff::Timestamp` | `timestamp with time zone` | `DateTimeField` with `USE_TZ = True` | `"2026-11-27T15:48:05Z"` |
| `jiff::civil::DateTime` | `timestamp without time zone` | `DateTimeField` with `USE_TZ = False` | `"2026-11-27T15:48:05"` |

The types come from the [`jiff`](https://docs.rs/jiff) crate. zeste
re-exports it, so a models crate can use it without a dependency of its
own:

```rust
use zeste::db::jiff::{Timestamp, civil::Date};
```

or add it to its `Cargo.toml`, as the sample does, with the `serde`
feature (the serializers need it):

```toml
jiff = { version = "1", features = ["serde"] }
```

A field of a type of `chrono`'s does not compile, and says what to write:

```text
error: `NaiveDate` is chrono's: zeste's dates and times are jiff's, write `Date` (zeste::db::jiff::civil::Date)
```

A `Date`'s `Default` is jiff's `Date::ZERO` (chrono's was 1970-01-01), a
`Timestamp`'s is 1970-01-01T00:00:00Z: a model filled with
`..Default::default()` gets them for the dates it does not name.
chrono's `with_timezone` is jiff's `in_tz` or `to_zoned_datetime`
([Dates and times](../queries/dates.md)).

**Which one to choose.** A moment in time (when a row was created, when a
train leaves) is a `Timestamp`: PostgreSQL stores it as an instant,
and there is no doubt about its time zone. Use `DateTime` only to
describe an existing database whose columns have no time zone.

### The dates a client sends {#client-dates}

What a client sends is read strictly: one format per type, the one zeste
writes, in an [input](../inputs.md) (JSON or a form), a
[filter](../filters.md), a query or path parameter, an action's body, a key
of a [JSON column](#json):

| Rust | Read | Refused |
| --- | --- | --- |
| `Date` | `2026-11-27` | `20261127`, `2026-1-7`, a date and time |
| `Time` | `15:48`, `15:48:05`, `15:48:05.144` (1 to 9 digits) | `15`, `8:00`, `24:00`, an offset |
| `DateTime` | a `Date`, `T` or a space, a `Time` | a day alone, an offset or `Z` |
| `Timestamp` | a `DateTime`, then `Z` or `+01:00` | no offset, `+01`, `+0100`, `[Europe/Paris]` |

Anything else is a 400 that says the format, in the request's language:
"Expected a date as YYYY-MM-DD.", "Expected a date and time without an
offset, as YYYY-MM-DDTHH:MM:SS." (an offset is never dropped in silence);
a segment of a path is a 404, as any that does not read. What the database
holds is read as jiff reads it. In what zeste writes, a fraction of a second
has the digits it needs (`.5`, `.144655`).

jiff itself is more generous, and reads what zeste does not:

- a text your code parses (`text.parse::<Date>()`): read it with
  [`zeste::api::dates`](api:zeste::api::dates)'s `date`, `time`, `date_time`
  or `timestamp`, whose error is the sentence above;
- a type of your own read by your own serde call (another API's answer);
- a date inside `#[serde(flatten)]`, `#[serde(untagged)]` or
  `#[serde(tag = "…")]`, wherever the type is read: serde keeps these
  values aside, out of zeste's sight.

For the last two, the field says it:

```rust
#[derive(Deserialize)]
#[serde(tag = "kind")]
pub enum Change {
    Moved {
        #[serde(with = "zeste::api::dates::strict")]
        day: Date,
    },
}
```

It takes any type that holds dates (`Option<Timestamp>`, a struct); with an
`Option`, add `#[serde(default)]` for a key that may be missing. On a JSON
column's type, it applies to what the database holds too.

### Times and durations

```rust
use jiff::civil::Time;
use zeste::db::types::Interval;

pub opens_at: Option<Time>,       // "opens_at" time without time zone
pub dwell: Option<Interval>,      // "dwell" interval
```

| Rust | PostgreSQL | Django | JSON |
| --- | --- | --- | --- |
| `jiff::civil::Time` | `time without time zone` | `TimeField` | `"14:30:00"`, `"14:30:00.25"`; read with or without its seconds |
| [`zeste::db::types::Interval`](api:zeste::db::types::Interval) | `interval` | `DurationField` | `"PT2H30M"` (ISO 8601); `"02:30:00"`, `"1 02:30:00"` read too |

An [`Interval`](api:zeste::db::types::Interval) is a length of time, a
`jiff::SignedDuration` (`*interval`, `Interval::from(duration)`), negative or
not: `Interval::minutes(5)`, `Interval::days(1)`. PostgreSQL holds an
interval as months, days and microseconds: zeste reads a month as 30
days and a day as 24 hours (as psycopg does for Django), and writes days
and microseconds. An API that must answer as Django did writes it
with [`zeste::django::duration`](api:zeste::django::duration). A time
with its zone (`time with time zone`) has no type: Django has none
either.

Their parts, their arithmetic (`arrives_at - departs_at` is an
`Interval`) and their sums are on [Dates and times](../queries/dates.md).

## JSON

```rust
pub data: Json,                  // "data" jsonb NOT NULL: any JSON
pub stats: Json<MappingStats>,   // "stats" jsonb NOT NULL: a MappingStats
```

A `jsonb` column is a [`Json<T>`](api:zeste::db::types::Json): Django's
`JSONField`, with a type. `T` is what serde reads and writes: a struct
of the application, a `Vec`, a map, an enum. `Json` alone is
`Json<serde_json::Value>`, any JSON, sent to the client as it is.
A table composed by an editor is a type of zeste's
([Tables in a text](tables.md)).
Changing `T` needs no migration: the column stays a `jsonb`
(`#[column(sql = "json")]` for a `json` one).

```rust
#[zeste::json]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MappingStats {
    /// Bill lines of the last six months.
    pub billitems_6m: i64,
    /// The storages that billed it.
    pub storages_6m: Vec<StorageId>,
}

#[derive(Debug, Clone, Model)]
#[model(table = "sales_providermapping")]
pub struct ProviderMapping {
    pub id: ProviderMappingId,
    #[column(default = Json::default(), db_default = "'{}'::jsonb")]
    pub stats: Json<MappingStats>,
}
```

`#[zeste::json]`, above the item's derives, writes serde's `Serialize` and
`Deserialize` (through zeste's serde: the crate needs none of its own),
[`JsonSchema`](../openapi.md) (the field's schema, its doc comments as
descriptions) and [`JsonPaths`](api:trait@zeste::JsonPaths), the keys a query
reaches ([JSON lookups](../queries/lookups.md#json)).
`#[derive(zeste::JsonPaths)]` alone is for a type that writes its derives
itself.

- `row.stats.billitems_6m` reads through `Deref`; `Json(stats)` or
  `stats.into()` builds one, `row.stats.0` takes it out.
- A row whose JSON is not a `T` cannot be read: [`zeste
  dbcheck`](../cli.md) reads every row of every `Json<T>` column first.
- `Option<Json<T>>` is SQL's `NULL`, never JSON's `null`. `Json<Option<U>>`
  would read a stored `null`: better not.
- A column of `serde_json::Value` is refused, "write `Json`": any JSON is
  spelt one way, and its function gives a JSON node.

serde's attributes are followed, and the paths are named as serde writes
the keys:

| serde | The paths |
| --- | --- |
| `rename`, `rename_all` | the key written (`billItems6m`) |
| `skip`, `skip_serializing` | no path: the key is never stored |
| `Option<U>` | a path that may be missing |
| `default` on a number, a boolean, a text, a list, a map | read as Rust reads it: `COALESCE(…, 0)`, never missing |
| `default = "f"`, `default` on the struct | a path that may be missing (SQL does not know `f`) |
| `flatten` | the inner struct's keys at the same level, by a method of the field's name |
| `alias` | ignored: read, never written |
| an enum, a tuple struct | a node without keys: `is_null`, `value`, `contains_json`, `eq` |
| `with`, `serialize_with`, `deserialize_with`, `getter`, `into` | refused: the stored JSON cannot be known |

A key holding another type of the application gives that type's node,
so the type must have paths too (`#[zeste::json]` on it). A type of
another crate goes in a newtype of yours (`#[serde(transparent)]`) that
derives `JsonPaths`: a node without keys.

(The prelude's [`SqlValue`](api:zeste::prelude::SqlValue) is something else: the value of a query's
parameter, for [raw SQL](../queries/raw-sql.md).)

## Arrays

```rust
pub tags: Vec<String>,                 // "tags" text[] NOT NULL
#[column(max_length = 20)]
pub codes: Vec<String>,                // "codes" character varying(20)[] NOT NULL
pub numbers: Vec<i64>,                 // "numbers" bigint[] NOT NULL
pub maybe_list: Option<Vec<i32>>,      // "maybe_list" integer[]
```

A `Vec<T>` is a PostgreSQL array of the SQL type of `T`: Django's
`ArrayField` (from `django.contrib.postgres`). `max_length` applies to
each element. Arrays of arrays are not supported.

A `Vec` of an enum of choices (`Vec<NoteLabel>`, `NoteLabel` a
[`TextChoices`](api:trait@zeste::TextChoices)) is an array of their values, each element read as its
choice: Django's `ArrayField(CharField(choices=…))`
([A list of choices](custom-types.md#a-list-of-choices)).

In JSON an array is a list: `["rail", "night"]`.

Arrays are useful for short lists that belong to the row (tags, flags,
the services of a station) and that you filter with "contains" or
"overlaps". When the elements have attributes of their own, or are
shared between rows, use another model and a relation instead.

## Bytes

```rust
pub raw: zeste::db::types::Bytes,       // "raw" bytea NOT NULL
```

Django's `BinaryField`. [`Bytes`](api:zeste::db::types::Bytes) holds the
bytes (it derefs to `[u8]`, and is made from a `Vec<u8>` or a `&[u8]`
with `.into()`); its type says `bytea`, so no `sql = …` is needed. In
JSON it is a text in base64, as DRF sends a `BinaryField`:
`"AAH/"` for `[0, 1, 255]`; its schema is `{"type": "string", "format":
"byte"}`. Its path compares (`eq`, `in_`, `is_null`) and measures:
`.length()` is `octet_length`.

A `Vec<u8>` field does not compile, whatever its `sql`: a `Vec<T>` is an
array of `T`, and a binary column is spelt one way:

```text
error: a binary column is `Bytes` (zeste::db::types::Bytes), not `Vec<u8>`, which is an array of numbers
```

An [input from the model](../inputs.md) leaves a `Bytes` column out
unless `fields(..)` names it, as Django's `BinaryField` is not editable;
a serializer from the model sends it.

For files (images, documents), do not store the bytes in the table: use
a `File` column, below.

## Types that need their SQL type

For the types below, there is more than one possible SQL type, or the
type comes from an extension. zeste cannot guess, so the field says it
with `#[column(sql = "…")]`:

```rust
#[column(sql = "inet")]
pub address: zeste::db::types::Inet,    // "address" inet NOT NULL
```

If you forget it, the derive stops:

```text
{{#include ../../queries-project/out/fields-no-sql.txt}}
```

Each of these types reads and writes its PostgreSQL type exactly, in the
binary form the server uses, in queries, inputs and updates alike.

| Rust | `sql = …` | Django | JSON |
| --- | --- | --- | --- |
| [`zeste::db::types::Decimal`] (feature `decimal`) | `"numeric(10, 2)"` | `DecimalField` | `"1234.56"` (a string, so no digit is lost) |
| [`zeste::db::types::Inet`] | `"inet"` | `GenericIPAddressField` | `"192.168.1.7"` |
| [`zeste::db::geo::Point`] | `"geography(Point,4326)"` or `"geometry(Point,4326)"` | GeoDjango `PointField` | `{"lng": 2.35, "lat": 48.85}` |
| [`zeste::db::geo::Polygon`], [`MultiPolygon`](api:zeste::db::geo::MultiPolygon), [`Geometry`](api:zeste::db::geo::Geometry) | `"geometry(Polygon,4326)"`… | `PolygonField`… | GeoJSON |
| [`zeste::db::geo::Shape`] | any PostGIS type | `GeometryField` | the EWKB, in hexadecimal |
| [`zeste::db::types::Vector`] | `"vector(3)"`, `"vector"` (pgvector, [Vector search](../vectors.md)) | pgvector's `VectorField` | `[0.5, -1.0, 2.0]` |
| [`zeste::db::types::HalfVec`] | `"halfvec(3)"`, `"halfvec"` | pgvector's `HalfVectorField` | `[0.5, -1.0, 2.0]` |
| [`zeste::db::types::TsVector`] | `"tsvector"` | `SearchVectorField` | `[{"word": "gare", "positions": [1]}]` |
| [`zeste::db::types::EnumValue`] | the name of an enumerated type | | `"ok"` (the label) |

### Decimals

[`Decimal`](api:zeste::db::types::Decimal) needs the Cargo feature `decimal` of `zeste`:

```toml
zeste = { workspace = true, features = ["decimal"] }
```

```rust
#[column(sql = "numeric(10, 2)")]
pub price: zeste::db::types::Decimal,
```

`numeric(10, 2)` is Django's `max_digits=10, decimal_places=2`. Never
store money in an `f64`.

### Geography

[`Point`](api:zeste::db::geo::Point) and the shapes need the PostGIS extension, which the domain
declares so that its first migration creates it:

```rust
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("network", schema()).extension("postgis")
}
```

[Geography](../geography.md) has the rest: the shapes, distances, and how
a client sends a point.

### Enumerated types

A PostgreSQL enumerated type (`CREATE TYPE mood AS ENUM ('sad', 'ok',
'happy')`) is a Rust enum with `#[derive(EnumType)]`: the column needs no
attribute, the migrations create and change the type. See [Types of your
own](custom-types.md#enum-types).

[`EnumValue`](api:zeste::db::types::EnumValue) holds any label of such a
type, untyped (`#[column(sql = "mood")]`): for a type no enum describes.

## Files

```rust
#[column(max_length = 200)]
pub photo: Option<zeste::db::types::File>,  // "photo" character varying(200)
```

A `File` column holds the *key* of a file in the storage (a folder or an
S3 bucket), as Django's `FileField` holds a path. The bytes are in the
storage, not in the table. In JSON it is `{"url": …, "name": …, "size":
…}`, or `null`. See [Files](../files.md).

## Names of columns

The column has the name of the field. A field whose name is a Rust
keyword is written with `r#`:

```rust
pub r#type: String,          // the column "type"
```

Its path is then `Model::type_()`, with a trailing underscore, since
`type()` is not a valid function name.

To give a column another name than its field, there is no option: the
field has the column's name. (Models [written from a
database](../inspect.md) keep the database's names.)

## Doc comments

A doc comment on a field is kept by the derive. The serializers and
inputs that send or read the field use it as the field's description in
the [OpenAPI](../openapi.md) document, as Django's `help_text`:

```rust
/// `active`, `maintenance` or `retired`.
#[column(max_length = 12, db_default = "'active'", index)]
pub status: String,
```

(For a set of values like this one, an enum of choices says them in its
type, and its labels go into the document: [Types of your
own](custom-types.md).)

## What is not supported

| Django | zeste |
| --- | --- |
| `UUIDField` | [`zeste::db::types::Uuid`]: a `uuid` column, a string in JSON; a [primary key](primary-keys.md#a-key-that-is-a-uuid) too |
| `PositiveIntegerField` | a signed integer and a [check](constraints.md#checks) |
| `choices=` | an enum with [`#[derive(TextChoices)]`](api:derive@zeste::TextChoices) ([Types of your own](custom-types.md)) |
| `db_column=` | none: the field has the column's name |

Next: [Column options](column-options.md).
