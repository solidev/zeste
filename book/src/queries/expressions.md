# Expressions

An *expression* is a value the database computes: from the columns of the
row, from constants, from SQL functions. It is what Django's `F()`,
`Value()`, `Func()` and `Coalesce()` are for. An expression is used like a
path: it compares in a [condition](conditions.md), orders, is
[selected](selecting.md), and is written by an [update](writing.md).

## Arithmetic

`+`, `-`, `*` and `/` work on number paths and expressions, with a value,
a column or another expression on the right. A `-` before a path negates
it. A typed key (`Station::id()`, a [`Path<StationId>`](api:zeste::query::Path)) is not a number:
`.raw()` gives the `bigint` it holds.

```rust
{{#include ../../queries-project/src/expressions.rs:arithmetic}}
```

```sql
{{#include ../../queries-project/out/expressions-arithmetic.sql}}
```

```text
{{#include ../../queries-project/out/expressions-arithmetic.txt}}
```

A few things to know:

- **Each operation is in parentheses** in the SQL, so the order of the
  operations is the order of your Rust code.
- **Integer division truncates**, as in SQL: `28 / 3` is 9. For a
  fraction, compute on a float column, or cast with a
  [template](#sql-templates-wrap).
- **An expression has the type of its column.** `platforms` is an
  `i32` field, so `platforms + 1` and `-platforms` are `i32` too, and are
  read as `i32` (see [Reading the values](selecting.md#reading-the-values)).
  A `max` keeps that type; a `sum` of integers is a `bigint`, an `i64`:

```rust
{{#include ../../queries-project/src/expressions.rs:sum}}
```

```sql
{{#include ../../queries-project/out/expressions-sum.sql}}
```

  Read as an `i32`, the sum does not compile:

```text
{{#include ../../queries-project/out/expressions-sum-i32.txt}}
```

An expression compares like a path:

```rust
Query::<Station>::new().filter((Station::platforms() * 2).gt(30))
```

keeps the stations 1 and 6 ([Conditions](conditions.md#what-a-path-compares-with)), and two columns of the row combine:

```rust
Query::<Journey>::new().filter(Journey::arrives_at().gt(Journey::departs_at()))
```

The most common use is an update that computes the new value from the
old one, so that two updates at the same time are both counted
([Writing rows](writing.md#values-computed-by-the-database)):

```rust
Update::<Station>::new().set(Station::platforms(), Station::platforms() + 1)
```

## A path as an expression: `.expr()`

Some functions take an expression, not a path (a scalar sub-query, a
template). `.expr()` turns a path into one:

```rust
Stop::station_id().expr()
Region::name().expr()
```

## SQL functions: `zeste::query::func`

```rust
use zeste::query::func;
```

| Function | SQL | Django |
| --- | --- | --- |
| `func::coalesce((a, b, …))` | `COALESCE(a, b, …)` | `Coalesce` |
| `func::greatest((a, b, …))`, `func::least((a, b, …))` | `GREATEST(…)`, `LEAST(…)` | `Greatest`, `Least` |
| `func::null_if(a, b)` | `NULLIF(a, b)` | `NullIf` |
| `func::concat((a, " ", b))` | `COALESCE(a, '') \|\| CAST($1 AS text) \|\| …` | `Concat` |
| `func::case().when(c, v).default(d)` | `CASE WHEN c THEN v ELSE d END` | `Case(When(…), default=…)` |
| `func::now()` | `NOW()`, the time of the transaction | `Now()` |
| `func::value::<T>(v)` | `CAST($1 AS <T>)` | `Value(v)` |
| `func::int(5)`, `func::text("a")` | `CAST($1 AS bigint)`, `CAST($1 AS text)` | `Value(5)`, `Value("a")` |
| `x.cast::<U>()` | `CAST(x AS <U>)` | `Cast` |
| `func::call::<T, _>("name", arg)` | `name(arg)`: any one-argument function | `Func(arg, function="name")` |
| `func::call_with::<T, A>("name", (a, b, …))` | `name(a, b, …)`: any function, its arguments of one type | `Func(a, b, function="name")` |
| `normalize_text(arg)`, declared by `zeste::sql_function!` | `normalize_text(arg)`, typed | a `Func` subclass |
| `func::count()`, `sum`, `avg`, `min`, `max`, `std_dev` | aggregates of a query | `Count`, `Sum`… ([Aggregates](aggregates.md)) |

Several values of one type are a tuple (two to eight), each a path, an
expression or a value. On a text path or expression, `.upper()`,
`.lower()`, `.length()` (an `i32`), `.trim()`, `.substr(from, len)`,
`.replace(a, b)`, `.left(n)`, `.right(n)` and `.unaccent()` are
expressions too ([Lookups](lookups.md)); on a number, `.abs()`,
`.round()`, `.ceil()`, `.floor()` (of the number's type) and, on a
decimal, `.round_to(digits)`; on a key of a `Json<T>`, the key's own type (its cast written); on any JSON, `.json_text(key)`; on a
text array, `.as_text()`. The parts of dates and their truncations are
[Dates and times](dates.md).

### `coalesce`: a value instead of NULL

```rust
{{#include ../../queries-project/src/expressions.rs:coalesce}}
```

```sql
{{#include ../../queries-project/out/expressions-coalesce.sql}}
```

```text
{{#include ../../queries-project/out/expressions-coalesce.txt}}
```

The result is no longer nullable, so it is read without `Option`: it is
null only when every value may be. `coalesce(a, b)` of earlier versions
is `coalesce((a, b))`.

### Several values, texts and numbers

```rust
{{#include ../../queries-project/src/expressions.rs:several}}
```

```sql
{{#include ../../queries-project/out/expressions-several.sql}}
```

```text
{{#include ../../queries-project/out/expressions-several.txt}}
```

`greatest` and `least` leave the nulls aside, as PostgreSQL does: null
only when all are. `null_if` may be null. `concat` is never null: it
writes a nullable text as `COALESCE(x, '')`, Django's form on
PostgreSQL. It takes texts only: a number is converted where you see
it, with `.cast::<String>()`:

```rust
{{#include ../../queries-project/src/expressions.rs:texts-numbers}}
```

```sql
{{#include ../../queries-project/out/expressions-texts-numbers.sql}}
```

```text
{{#include ../../queries-project/out/expressions-texts-numbers.txt}}
```

`.cast::<U>()` converts in the database (`CAST(x AS double precision)`,
Django's `Cast`), its nullity kept: `U` is a type zeste knows the SQL
name of ([`SqlType`](api:zeste::query::SqlType): numbers, texts,
booleans, dates and times, intervals, uuids, decimals, JSON, typed
keys, choices). A value that does not convert (a text that is no
number) is the database's error. `round`, `ceil` and `floor` give the
number's type back (an integer column is rounded as a `numeric` by
PostgreSQL, then cast).

## Conditional values: `case` {#conditional-values-case}

`func::case()` is Django's `Case`, built branch by branch: `.when(cond,
value)` adds `WHEN cond THEN value`, `.default(value)` closes it with an
`ELSE`:

```rust
{{#include ../../queries-project/src/expressions.rs:case}}
```

```sql
{{#include ../../queries-project/out/expressions-case.sql}}
```

```text
{{#include ../../queries-project/out/expressions-case.txt}}
```

- **One type for every branch.** The case's type is its first branch
  that is a path or an expression (`i32` here); each value is checked
  against it as it is added, a number of any width taken. A case of
  values only says its type: `func::case::<String>()`.
- **A value is cast** (`CAST($4 AS integer)`): without it PostgreSQL
  would read a case of parameters as a text.
- **Without a default**, `.end()`: `NULL` where no branch holds, so the
  case is read as an `Option`, whatever its branches.
- **A condition** is any condition: `&`, `|`, `!`, a relation to many
  (an `EXISTS`). It never makes a join `INNER`: a case filters no row.
  A *value* through a relation to many does not compile: its rows each
  have one (aggregate them first).

```rust
{{#include ../../queries-project/src/expressions.rs:case-values}}
```

```sql
{{#include ../../queries-project/out/expressions-case-values.sql}}
```

```text
{{#include ../../queries-project/out/expressions-case-values.txt}}
```

A case is an expression like another: selected, compared in a
`filter`, ordered by, grouped by, in a serializer's
`#[annotated(expr = …)]`, summed ([Aggregates](aggregates.md#a-condition-in-an-aggregate)),
written by an update ([Writing rows](writing.md#values-computed-by-the-database)).

### `now`: the current time

```rust
Query::<Journey>::new().filter(Journey::departs_at().gt(func::now()))
// WHERE "t0"."departs_at" > NOW()
```

`NOW()` is the time the **transaction** began: every statement of a
transaction sees the same `now`. It is a moment (`Timestamp`); a
`DateTime` column compares with `func::now().in_zone(tz)`
([Dates and times](dates.md#time-zones)).

### Constants: `int` and `text`

```rust
{{#include ../../queries-project/src/expressions.rs:constants}}
```

```sql
{{#include ../../queries-project/out/expressions-constants.sql}}
```

A constant with its SQL type, for where a value must be an expression: a
selected value, a [union](ctes-and-unions.md)'s extra value, one side of
`coalesce`.

### Any function of one argument: `call`

```rust
{{#include ../../queries-project/src/expressions.rs:call}}
```

```sql
{{#include ../../queries-project/out/expressions-call.sql}}
```

```text
{{#include ../../queries-project/out/expressions-call.txt}}
```

`call::<T, A>(name, argument)`: `A` is the argument's type, `T` the type
the function answers. `T` must be the real SQL type: `length` answers an
`integer`, so `T` is `i32`. The function is SQL that you name: zeste
cannot know its type, and with `i64` the code compiles and reading the
row fails. Its name (`call`) says it is not checked.

### Several arguments: `call_with`

`call_with::<T, A>(name, (a, b, …))` calls a function of two to eight
arguments of one type `A`, given as a tuple, each a path, an expression
or a value:

```rust
// sample/tests/db/expressions.rs: "Paris Montparnasse" without its leading "Pa"
func::call_with::<String, String>("ltrim", (Station::name(), "Pa"))
```

```sql
ltrim("t0"."name", $1)
```

As for `call`, `T` is yours to get right, and the result is said never
null (`.nullable()` says otherwise). A function the application calls
often, or of arguments of several types, is better declared once.

### A function of your database, declared once: `sql_function!` {#sql-function}

A function the application's database defines (written in SQL by a
migration, Django's `RunSQL`) is declared once, with its types, by
[`zeste::sql_function!`](api:zeste::sql_function!). The railway folds
names, accents and blanks aside:

```rust
// sample/crates/network/network-models/src/lib.rs
zeste::sql_function!(
    /// A name in capitals, without its accents, its blanks single.
    pub folded(Option<String>) -> String
);

pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("network", schema())
        .extension("unaccent")
        .function(folded::FUNCTION, include_str!("../sql/folded.sql"))
}
```

```rust
// sample/tests/db/expressions.rs
let paris = Query::<Station>::new().filter(folded(Station::name()).eq("PARIS MONTPARNASSE"));
```

The macro writes two things of the same name:

- **a typed function**, `folded(value)`, an expression of the query. An
  argument declared `T` takes a value never null; given one that may be
  null, the code does not compile: `a value that may be null is given
  to an argument the SQL function declares never null`. An argument
  `Option<T>` takes any. A result `T` is null when an argument is, as a
  `STRICT` function's (`folded(Station::code().nullable())` is a
  `Typed<String, Null>`); a result `Option<T>` may always be null.
- **a module**, `folded::FUNCTION`: its name and its SQL types
  ([`SqlFunction`](api:zeste::query::func::SqlFunction)), signature
  `folded(text)`, as PostgreSQL names it.

The domain creates it from `FUNCTION` and its SQL
(`.function(..)`, [Migrations](../migrations.md#extensions-types-and-functions-the-tables-need)).
So the checks know it, as they know `unaccent`:

- `zeste make` writes the migration that creates it, and `zeste check`
  says `(no migration)` until it is written;
- `zeste check` refuses SQL that does not create a function of its name;
- the tests' schema has it, built by the migrations;
- `zeste dbcheck` says `FUNCTION folded(text): only in the first` of a
  database that lacks it.

Arguments are declared without names: the SQL writes them unnamed
(`folded(text)`), as the signature does. A function an extension gives
(`pg_trgm`'s `similarity`) is declared the same way and not listed with
`.function(..)`: the domain declares the extension.

> **Coming from Django:** this is a `Func` subclass with its
> `function = "folded"` and `output_field`, and the `RunSQL` that made
> the function, together.

## SQL templates: `wrap` {#sql-templates-wrap}

For anything else, `wrap::<U>(template)` puts an expression inside an SQL
template, `{}` standing for it, and gives an expression of type `U`:

```rust
{{#include ../../queries-project/src/expressions.rs:wrap}}
```

```sql
{{#include ../../queries-project/out/expressions-wrap.sql}}
```

```text
{{#include ../../queries-project/out/expressions-wrap.txt}}
```

Common uses:

| Need | Template |
| --- | --- |
| a regular expression | `"{} ~ '^[A-Z]{3}$'"` (a `bool`) |
| a key of any JSON deeper than one, without a type | `.path(["dimensions", "width"]).text()`, or `"{} #>> '{dimensions,width}'"` (a typed `Json<T>` has a method per key) |
| a function of two arguments, one of them a constant | `"round({}, 2)"` (or `call_with`) |

Rules:

- **The template is SQL that you write**, part of your program. Never put
  in it a value that comes from a request: values go as parameters, in
  the comparison that follows (`.eq(value)`).
- **The template is one term.** zeste puts it in parentheses, so that an
  operator that follows applies to the whole of it, unless it is one term
  already: a call (`lower({})`, `CAST({} AS text)`), an array
  (`ARRAY[{}]`), or a template in parentheses.
- **`U` is the type you read**, and must match what the SQL answers. As
  for `call`, nothing checks it before the query runs: a template is an
  escape hatch.

A cast is `.cast::<U>()`, a part of a date `.year()`… ([Dates and
times](dates.md)), not a template. A template takes one expression. For
a function of two columns, `call_with` (one type) or a function declared
with [`sql_function!`](#sql-function) (any types).

## Not available

These Django expressions have no equivalent yet: window functions
(`Window`, `RowNumber`, `Rank`), `ExpressionWrapper` with an output
field (use `wrap` with the type), `MD5`, `LPad`, `Repeat`, `Reverse`,
`Power`, `Sqrt`, `Mod` and trigonometry (`call`, `call_with`, `sql_function!` or `wrap`). For them,
write the query in [raw SQL](raw-sql.md).

Next: [Dates and times](dates.md).
