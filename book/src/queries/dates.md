# Dates and times

A date, a moment, a time of day and a length of time are columns as
others: they compare, order and group ([Conditions](conditions.md#dates-and-times)).
This page is what zeste computes on them: their parts (Django's
`__year`, `ExtractMonth`), their truncations (`TruncMonth`), the time
zone they are read in, and the arithmetic of moments and intervals.

The types are those of [`jiff`](https://docs.rs/jiff), re-exported as
`zeste::db::jiff`:

| Rust type | Column | Django |
| --- | --- | --- |
| `Date` | `date` | `DateField` |
| `Timestamp` | `timestamp with time zone` | `DateTimeField` (`USE_TZ = True`) |
| `DateTime` | `timestamp without time zone` | `DateTimeField` (`USE_TZ = False`) |
| `Time` | `time without time zone` | `TimeField` |
| [`Interval`](api:zeste::db::types::Interval) | `interval` | `DurationField` |

## Parts: `.year()`, `.month()`… {#parts}

Django writes a lookup on a part of a date in the name of the filter
(`departs_at__year=2030`, `departs_at__month__gte=5`). In zeste the part
is a method of the path, an expression, then compared like any other:

```rust
{{#include ../../queries-project/src/dates.rs:parts}}
```

```sql
{{#include ../../queries-project/out/dates-parts.sql}}
```

```text
{{#include ../../queries-project/out/dates-parts.txt}}
```

| zeste | Django | SQL | On |
| --- | --- | --- | --- |
| `.year()`, `.iso_year()` | `__year`, `__iso_year`, `ExtractYear` | `EXTRACT(YEAR FROM x)` | dates, moments |
| `.quarter()`, `.month()` | `__quarter`, `__month` | `EXTRACT(QUARTER …)`, `EXTRACT(MONTH …)` | dates, moments |
| `.week()` (ISO, 1 to 53), `.day()` | `__week`, `__day` | `EXTRACT(WEEK …)`, `EXTRACT(DAY …)` | dates, moments |
| `.week_day()` (Sunday 1 … Saturday 7) | `__week_day` | `EXTRACT(DOW …) + 1` | dates, moments |
| `.iso_week_day()` (Monday 1 … Sunday 7) | `__iso_week_day` | `EXTRACT(ISODOW …)` | dates, moments |
| `.hour()`, `.minute()`, `.second()` | `__hour`, `__minute`, `__second` | `EXTRACT(HOUR …)`; the second without its fraction | moments, times |
| `.date()`, `.time()` | `__date`, `__time`, `TruncDate`, `TruncTime` | `CAST(x AS date)`, `CAST(x AS time)` | moments |

Each part is an `i32` (`CAST(EXTRACT(…) AS integer)`), null where the
column is. Which type has which part is checked when the code compiles:
`.hour()` on a date, `.year()` on a text do not compile.

```text
error[E0277]: `Date` has no time of day: no hour, minute or second
```

A FilterSet takes a part as its path: `?year=2030`
([Filters](../filters.md#a-filter-on-a-column-path-and-lookup)):

```rust
#[filter(path = Journey::departs_at().year())]
pub year: Option<i32>,
```

An index on the column does not serve a comparison of one of its parts:
on a large table, a range of moments (`ge(start) & lt(end)`) is what
an index serves.

## Time zones: `.in_zone(tz)` {#time-zones}

A moment (`Timestamp`) has no day nor hour by itself: they depend on
where it is read. **zeste reads it at UTC**, unless `.in_zone(tz)` says
where, so that a query gives the same rows on every server (PostgreSQL
alone would use the connection's `TimeZone`, Django its `TIME_ZONE`):

```rust
{{#include ../../queries-project/src/dates.rs:zone}}
```

```sql
{{#include ../../queries-project/out/dates-zone.sql}}
```

```text
{{#include ../../queries-project/out/dates-zone.txt}}
```

`.in_zone(tz)` gives the moment as a clock of that zone reads it, a
`DateTime` (`x AT TIME ZONE 'Europe/Paris'`, Django's `tzinfo=`),
whose parts and truncations are then that zone's. The zone is
jiff's: `jiff::tz::get!("Europe/Paris")`, after `use zeste::query::jiff;`, a
name that does not exist not compiling; or `TimeZone::get(name)?` for a
name known only when the program runs. It is written in the SQL, never sent as a parameter,
so that the same expression selected and grouped by is the same. A
`DateTime` column is in no zone: its parts are read as they are,
and it has no `in_zone`. A `DateTime` column compares with the
time of a zone: `func::now().in_zone(tz)`.

In Rust, a moment is read in a zone by jiff itself:
`timestamp.in_tz("Europe/Paris")?`, or
`timestamp.to_zoned_datetime(jiff::tz::get!("Europe/Paris"))` (chrono's
`with_timezone`). `get!` writes `jiff::…` in your code: it needs that
`use`, or jiff among the crate's dependencies.

## Truncations: `.trunc(Unit::Month)` {#truncations}

Django's `TruncMonth`, `TruncWeek`… are one method, `.trunc(unit)`,
whose result has the column's type: a moment truncated is a moment, a
date a date. Grouped by, it counts the rows of each month:

```rust
{{#include ../../queries-project/src/dates.rs:trunc}}
```

```sql
{{#include ../../queries-project/out/dates-trunc.sql}}
```

```text
{{#include ../../queries-project/out/dates-trunc.txt}}
```

A key of `GROUP BY` that is also selected is written by its position
(`GROUP BY 1`): the expression is written once.

The units are [`Unit`](api:zeste::query::Unit): `Year`, `Quarter`, `Month`,
`Week` (the Monday), `Day`, `Hour`, `Minute`, `Second`. A unit chosen when
the request comes (`?grouper=month`) is read from its name, or a `match` to
a `Unit`:

```rust
{{#include ../../queries-project/src/dates.rs:grouper}}
```

```sql
{{#include ../../queries-project/out/dates-grouper.sql}}
```

A unit is a value of the program, not of the type: on a `date`, a unit
under a day (`Hour`) gives the day, as PostgreSQL does.

On a date, a time of day:

```rust
{{#include ../../queries-project/src/dates.rs:date}}
```

```sql
{{#include ../../queries-project/out/dates-date.sql}}
```

```text
{{#include ../../queries-project/out/dates-date.txt}}
```

## Arithmetic and intervals {#arithmetic}

An [`Interval`](api:zeste::db::types::Interval) is a length of time, a
`jiff::SignedDuration` (`*interval`), negative or not: Django's
`timedelta`. `Interval::minutes(5)`, `Interval::hours(2)`,
`Interval::from(duration)`. Moments and intervals compute as in SQL, each
operation typed:

| Expression | Type |
| --- | --- |
| moment `-` moment | `Interval` |
| moment `+` or `-` interval | the moment's |
| time `-` time; time `+` or `-` interval | `Interval`; `Time` |
| interval `+` `-` interval, `*` `/` an `f64`, `-` interval | `Interval` |
| date `+` or `-` an `i32` (days); date `-` date | `Date`; `i32` (days) |
| `.epoch()` of an interval | `f64`, its seconds |

```rust
{{#include ../../queries-project/src/dates.rs:arithmetic}}
```

```sql
{{#include ../../queries-project/out/dates-arithmetic.sql}}
```

```text
{{#include ../../queries-project/out/dates-arithmetic.txt}}
```

A value is cast to its type (`CAST($1 AS interval)`): PostgreSQL could
not tell otherwise which `-` it is for. What has no meaning does not
compile: an interval plus a number (of what unit?), a moment minus a
date.

An interval column sums, averages (an interval, not a number), and has
a minimum and a maximum:

```rust
{{#include ../../queries-project/src/dates.rs:intervals}}
```

```text
{{#include ../../queries-project/out/dates-intervals.txt}}
```

PostgreSQL holds an interval as months, days and microseconds; zeste
reads a month as 30 days and a day as 24 hours (as psycopg does for
Django) and writes days and microseconds. On the wire an interval is
ISO 8601 (`"PT2M30S"`, JSON Schema's `format: duration`); Django's
`"1 02:30:00"` and PostgreSQL's `"1 day 02:30:00"` are read too. A port
that must answer as Django did writes it with
[`zeste::django::duration`](api:zeste::django::duration)
(`#[field(with = as_django)]`).

## Django's names, side by side

| Django | zeste |
| --- | --- |
| `filter(departs_at__year=2030)` | `.filter(Journey::departs_at().year().eq(2030))` |
| `filter(departs_at__month__in=[5, 6])` | `.filter(Journey::departs_at().month().in_([5, 6]))` |
| `filter(departs_at__date=day)` | `.filter(Journey::departs_at().date().eq(day))` |
| `ExtractWeek("departs_at")` | `Journey::departs_at().week()` |
| `TruncMonth("departs_at")` | `Journey::departs_at().trunc(Unit::Month)` |
| `TruncDay("departs_at", tzinfo=paris)` | `Journey::departs_at().in_zone(jiff::tz::get!("Europe/Paris")).trunc(Unit::Day)` |
| `F("arrives_at") - F("departs_at")` | `Journey::arrives_at() - Journey::departs_at()` |
| `F("departs_at") + timedelta(minutes=10)` | `Journey::departs_at() + Interval::minutes(10)` |
| `Now()` | `func::now()` |

Next: [Aggregates](aggregates.md).
