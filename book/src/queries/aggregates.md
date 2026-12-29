# Aggregates

An *aggregate* computes one value from several rows: a count, a sum, an
average, a minimum, a maximum. Django has two methods for them,
`annotate()` (a value per row) and `aggregate()` (a value for the whole
queryset), and a third form, `values().annotate()`, for groups. zeste has
the same three, and this page takes each one in turn:

| You want | Django | zeste | Section |
| --- | --- | --- | --- |
| for each train, the number of its wagons | `Train.objects.annotate(n=Count("wagons"))` | `Train::wagons().count()` | [Per row](#per-row-over-a-relation) |
| the number of wagons of all trains | `Wagon.objects.aggregate(n=Count("id"))` | `func::count()` | [Over the whole query](#over-the-whole-query) |
| for each journey, the number of its reservations, from the reservations | `Reservation.objects.values("journey").annotate(n=Count("id"))` | `group_by(…)` | [Grouped queries](#grouped-queries-group_by-and-having) |

The examples run on the sample's data: train 1 (Atlantique) has three wagons of 4, 2 and 2
places (two `seats`, one `sleeper`); train 2 (Armor Fret) two `freight`
wagons of 1000 and 500 kg; train 3 (Cornouaille) one `seats` wagon of 50.

## Per row, over a relation

To compute, for each row of the query, a value over the rows of one of
its *many* relations, start from the relation:

```rust
{{#include ../../queries-project/src/aggregates.rs:per-row}}
```

```sql
{{#include ../../queries-project/out/aggregates-per-row.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-per-row.txt}}
```

Read it piece by piece.

### Which rows: `rows()` and `filter`

`Train::wagons()` is the relation. Two methods say which of its rows the
aggregate is over:

- **`.rows()`**: every related row.
- **`.filter(|w| …)`**: only the related rows that match, as Django's
  `Count("wagons", filter=Q(…))` does. Several `filter` calls combine
  with *and*.

```rust
Train::wagons().rows()                                            // every wagon of the train
Train::wagons().filter(|w| w.kind().ne("freight"))                // its passenger wagons
Train::wagons().filter(|w| w.kind().eq("seats")).filter(|w| w.capacity().ge(4))
```

The aggregates have shortcuts on the relation itself:
`Train::wagons().count()` is `Train::wagons().rows().count()`, and
`Train::wagons().sum(|w| w.capacity())` is `.rows().sum(..)`; `avg`,
`min` and `max` the same. (A shortcut is not written when the target
model has a column or a relation of that name: write `.rows()` then.)
A filter or `grouped()` needs `rows()` or `filter` first.

### Which value: the aggregates

| Method | SQL | Read as | With no rows |
| --- | --- | --- | --- |
| `count()` | `COUNT(*)` | `i64` | `0` |
| `sum(\|w\| w.col())` | `SUM(col)`, cast to `bigint` for integers | `Option<i64>` (integers), `Option<f64>` (floats) | `None` |
| `avg(\|w\| w.col())` | `AVG(col)`, cast to `double precision` | `Option<f64>` | `None` |
| `min(\|w\| w.col())`, `max(…)` | `MIN(col)`, `MAX(col)` | `Option<T>`, `T` the column's type | `None` |
| `std_dev(\|w\| w.col())` | `STDDEV_POP(col)` | `Option<f64>` | `None` |
| `std_dev_sample(\|w\| w.col())` | `STDDEV_SAMP(col)` | `Option<f64>` | `None`, also with one row |

The closure receives a path to the related row and returns the column to
aggregate.

**Every aggregate but `count` is `NULL` when there are no rows**, as in
SQL: train 2 has no passenger wagon, so its `max` is `None`, while its
`count` is `0`. Read them as `Option`, or wrap them in
[`func::coalesce`](expressions.md#coalesce-a-value-instead-of-null).

**The types of the results**: a sum of integers is always a `bigint`
(zeste casts it), so it is read as an `i64` even for an `integer` column. A
minimum and a maximum keep the column's type: `capacity` is an `i32`
field, so `max` is read as an `i32`. An average and a deviation are cast
to `double precision`, read as an `f64`. The tuple is held to these types
when the code compiles: a sum read as an `i32` does not build
([Reading the values](selecting.md#reading-the-values)).

The averages and deviations of the sample's trains:

```rust
{{#include ../../queries-project/src/aggregates.rs:avg}}
```

```sql
{{#include ../../queries-project/out/aggregates-avg.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-avg.txt}}
```

### Aggregates as filters and orders

An aggregate is an expression: it filters and orders like a column.

```rust
{{#include ../../queries-project/src/aggregates.rs:filter-count}}
```

```sql
{{#include ../../queries-project/out/aggregates-filter-count.sql}}
```

keeps the station `{{#include ../../queries-project/out/aggregates-filter-count.txt}}`.

```rust
{{#include ../../queries-project/src/aggregates.rs:filter-none}}
```

keeps the stations `{{#include ../../queries-project/out/aggregates-filter-none.txt}}`.

```rust
{{#include ../../queries-project/src/aggregates.rs:filter-expression}}
```

```sql
{{#include ../../queries-project/out/aggregates-filter-expression.sql}}
```

keeps the train `{{#include ../../queries-project/out/aggregates-filter-expression.txt}}`. A key is not a
number to compute with: `Train::id().raw()` is the `bigint` the train's
key holds. An aggregate orders too ([Ordering](ordering.md#what-can-order)).

In Django, filtering on an aggregate needs `annotate()` then `filter()`
on the annotation's name. In zeste the expression goes straight into the
filter.

### Through other relations

The relation can be reached through foreign keys: the number of wagons of
each journey's train:

```rust
{{#include ../../queries-project/src/aggregates.rs:through}}
```

```sql
{{#include ../../queries-project/out/aggregates-through.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-through.txt}}
```

and a many-to-many relation is aggregated like the others, through its
link table:

```rust
{{#include ../../queries-project/src/aggregates.rs:m2m}}
```

```text
{{#include ../../queries-project/out/aggregates-m2m.txt}}
```

### Several aggregates do not multiply each other

In Django, two aggregates over two different relations of the same
queryset join both relations, and each count is multiplied by the
other's rows (the famous "`Count` with two joins" bug, which
`distinct=True` only partly fixes). In zeste, each aggregate is computed on
its own sub-query: the departures and the stops of each station, side by
side, are both right.

```rust
{{#include ../../queries-project/src/aggregates.rs:two-relations}}
```

```sql
{{#include ../../queries-project/out/aggregates-two-relations.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-two-relations.txt}}
```

### In serializers

The same expressions give the values a [serializer](../serializers.md)
computes for a page:

```rust
#[annotated(expr = Train::wagons().count(), on_request)]
pub wagons_count: Option<i64>,

#[annotated(
    expr = Train::wagons().filter(|w| w.kind().ne("freight")).sum(|w| w.capacity()),
    on_request
)]
pub seats: Option<Option<i64>>,
```

## Per row, or for every row at once: `grouped()` {#per-row-or-for-every-row-at-once-grouped}

By default, each aggregate is a **correlated sub-query**: for each row the
query reads, PostgreSQL runs `SELECT COUNT(*) … WHERE train_id = <this
train>`. This is the right choice when the query reads few rows (a page,
a filtered list) and an index serves each sub-query: the foreign key's
index does.

When the aggregate is needed for **most rows of a large table** (a filter
or an order on it, over the whole table), running a sub-query per row is
slow. Add `.grouped()` to the relation: the aggregate is then computed
once, for every train, by one grouped query joined to the main one:

```rust
{{#include ../../queries-project/src/aggregates.rs:grouped}}
```

```sql
{{#include ../../queries-project/out/aggregates-grouped.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-grouped.txt}}
```

- The result is the same as without `grouped()`.
- The aggregates of one grouped relation (here `count` and `sum`) are
  computed **in the same pass**: one `GROUP BY` for all of them.
- A `count` stays `0` for a train without wagons (`COALESCE(…, 0)`): the
  `LEFT JOIN` keeps it.
- A filter on the relation goes inside the grouped query:

```rust
{{#include ../../queries-project/src/aggregates.rs:grouped-filter}}
```

```sql
{{#include ../../queries-project/out/aggregates-grouped-filter.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-grouped-filter.txt}}
```

`grouped()` works on a many relation reached from the model queried,
directly or through foreign keys, and on many-to-many relations:

```rust
{{#include ../../queries-project/src/aggregates.rs:grouped-m2m}}
```

```sql
{{#include ../../queries-project/out/aggregates-grouped-m2m.sql}}
```

**Which one to choose?** Start without `grouped()`. Add it when a list
filtered or ordered on an aggregate is slow on real data, and check with
`EXPLAIN ANALYZE` that it helps: on a page of 20 rows, the sub-queries are
usually faster; over 100,000 rows, the grouped query is.

## Over the whole query

Without a relation, the functions of [`zeste::query::func`] aggregate the
rows of the query itself. This is Django's `aggregate()`:

```rust
{{#include ../../queries-project/src/aggregates.rs:whole}}
```

```sql
{{#include ../../queries-project/out/aggregates-whole.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-whole.txt}}
```

The answer is always **one row**, even when no row matches:

```rust
{{#include ../../queries-project/src/aggregates.rs:whole-empty}}
```

```text
{{#include ../../queries-project/out/aggregates-whole-empty.txt}}
```

| Function | SQL | Read as |
| --- | --- | --- |
| `func::count()` | `COUNT(*)` | `i64` |
| `func::sum(x)` | `SUM(x)`, cast to `bigint` for integers | `Option<i64>`, `Option<f64>` |
| `func::avg(x)` | `AVG(x)`, cast to `double precision` | `Option<f64>` (an interval's: `Option<Interval>`) |
| `func::min(x)`, `func::max(x)` | `MIN(x)`, `MAX(x)` | `Option<T>` |
| `func::std_dev(x)` | `STDDEV_POP(x)` | `Option<f64>` |

`x` is a path or an expression: `func::sum(Wagon::capacity() * 2)`.
Each gives an [`Aggregate`](api:zeste::query::Aggregate), used as any
expression is (compared in a `having`, ordered by, computed on);
`.expr()` gives it as a `Typed` where one is asked for.

### Some of the rows: `.filter(cond)` {#a-filter-on-the-query-s-aggregates}

An aggregate of the query's rows takes a condition: only the rows that
match are aggregated, Django's `Count("id", filter=Q(…))`, PostgreSQL's
`FILTER (WHERE …)`. Several `filter` calls combine with *and*:

```rust
{{#include ../../queries-project/src/aggregates.rs:query-filter}}
```

```sql
{{#include ../../queries-project/out/aggregates-query-filter.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-query-filter.txt}}
```

Only an aggregate has a filter: `.filter` on another expression does
not compile. A condition through a relation to many is an `EXISTS`.

### A condition in an aggregate {#a-condition-in-an-aggregate}

What an aggregate computes may be a [`case`](expressions.md#conditional-values-case),
and a relation's aggregate takes any expression of the related row, not
only a column: the seats of each train, a sleeper's berths two to a
seat:

```rust
{{#include ../../queries-project/src/aggregates.rs:case-sum}}
```

```sql
{{#include ../../queries-project/out/aggregates-case-sum.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-case-sum.txt}}
```

For a count alone, `db.count(&query)` is shorter.

## Grouped queries: `group_by` and `having`

A grouped query gives one row per group of rows: the reservations of each
journey, the wagons of each kind. It is written as in SQL, with
`group_by` and `having`. This is Django's `values(…).annotate(…)`:

```rust
{{#include ../../queries-project/src/aggregates.rs:group-by}}
```

```sql
{{#include ../../queries-project/out/aggregates-group-by.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-group-by.txt}}
```

The rows, then the number of groups.

- **`filter`** keeps rows *before* they are grouped (SQL's `WHERE`).
- **`group_by`** takes a path, an expression (a [truncated date](dates.md#truncations),
  a `case`), or a tuple of them: one group per combination of values. A
  key that is also selected is written by its position (`GROUP BY 1`),
  so that an expression holding a parameter is the same in both places.
- **`having`** keeps groups *after* they are aggregated, with a condition
  on an aggregate (SQL's `HAVING`). Django writes it as a `filter()` after
  `annotate()`.
- **`select`** says what each group gives: the keys and the aggregates.
  Selecting a column that is not a key nor in an aggregate is refused by
  PostgreSQL.
- **`db.count`** of a grouped query counts the **groups**:

```sql
{{#include ../../queries-project/out/aggregates-group-by-count.sql}}
```

### Grouping by several keys

```rust
{{#include ../../queries-project/src/aggregates.rs:two-keys}}
```

```sql
{{#include ../../queries-project/out/aggregates-two-keys.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-two-keys.txt}}
```

A status of choices is grouped and read as its enum.

### Grouping through a relation

The keys can be columns of related rows, joined as in a filter:

```rust
{{#include ../../queries-project/src/aggregates.rs:through-relation}}
```

```sql
{{#include ../../queries-project/out/aggregates-through-relation.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-through-relation.txt}}
```

An aggregate orders the groups, as here.

### Collecting the values of a group: `array_agg`

On a path to a `bigint` column (an `i64`), to a column of typed keys or
to a text (a column or an expression), `.array_agg()` collects the values
of the group into an array, sorted:

```rust
{{#include ../../queries-project/src/aggregates.rs:array-agg}}
```

```sql
{{#include ../../queries-project/out/aggregates-array-agg.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-array-agg.txt}}
```

It is read as a `Vec` of the column's type: here `Vec<WagonId>`, the
wagons' keys, a `Vec<i64>` for a `bigint` column, a `Vec<String>` for a
text. This is `django.contrib.postgres`' `ArrayAgg`, for those columns
only.

### Joining the texts of a group: `string_agg`

`func::string_agg(value, separator)` joins the texts of the group into
one, sorted by the value, so that an answer is the same each time:

```rust
{{#include ../../queries-project/src/aggregates.rs:string-agg}}
```

```sql
{{#include ../../queries-project/out/aggregates-string-agg.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-string-agg.txt}}
```

It is an aggregate as `func::count()` is: `.filter(cond)` keeps some of
the rows, and it is a sub-query's scalar (`Query::<Product>::new()
.filter(..).scalar(func::string_agg(Product::name(), "\u{1}"))`, the
names of a document's products in one text). Without rows it is null:
an `Option<String>`. This is `django.contrib.postgres`' `StringAgg`,
always ordered by the value.

## Window functions: a value over the other rows {#window}

A grouped query has one row per group. A **window function** keeps every
row, and gives each a value computed over the rows of its *partition*
(the rows of the same keys), in an order: a rank, the previous row's
value, a total, a running sum. Django's `Window(expression,
partition_by, order_by)`.

```rust
{{#include ../../queries-project/src/aggregates.rs:window}}
```

```sql
{{#include ../../queries-project/out/aggregates-window.sql}}
```

```text
{{#include ../../queries-project/out/aggregates-window.txt}}
```

A [`Window`](api:zeste::query::func::Window) says the partition
(`partition_by(keys)`: one key or a tuple; none, every row) and the
order (`order_by([..])`); a function is computed `.over(&window)`:

| Function | Gives | Django |
| --- | --- | --- |
| [`func::row_number()`](api:zeste::query::func::row_number) | the row's number in its partition, from 1 | `RowNumber` |
| [`func::rank()`](api:zeste::query::func::rank), [`dense_rank()`](api:zeste::query::func::dense_rank) | its rank, ties sharing one, with gaps (1, 1, 3) or not (1, 1, 2) | `Rank`, `DenseRank` |
| [`func::percent_rank()`](api:zeste::query::func::percent_rank), [`cume_dist()`](api:zeste::query::func::cume_dist) | its relative rank, from 0 to 1 | `PercentRank`, `CumeDist` |
| [`func::ntile(n)`](api:zeste::query::func::ntile) | which of `n` equal groups it falls in | `Ntile` |
| [`func::lag(value, n)`](api:zeste::query::func::lag), [`lead(value, n)`](api:zeste::query::func::lead) | `value` `n` rows before, after: an `Option` (none on the first, the last rows) | `Lag`, `Lead` |
| [`func::first_value(value)`](api:zeste::query::func::first_value) | `value` on the partition's first row | `FirstValue` |
| any aggregate: `func::sum(x).over(&w)`, `func::count().over(&w)` | the partition's total; a running one when the window is ordered | `Window(Sum(..))` |

```rust
{{#include ../../queries-project/src/aggregates.rs:running}}
```

```text
{{#include ../../queries-project/out/aggregates-running.txt}}
```

Each function's type is its value's (`i64` for a rank, the column's for
`lag`): the row reads it typed. A window function is computed after the
query's `WHERE`: PostgreSQL refuses a condition on it there. Keep the
rows by it in a query over a [CTE](ctes-and-unions.md) that selects it
(the top three of each region).

## Choosing the form

| Question | Form |
| --- | --- |
| "For each train, how many wagons?" (one row per train, trains without wagons included) | per row: `Train::wagons().count()` |
| "Which trains have more than two wagons?" | per row, in a filter: `.filter(Train::wagons().count().gt(2))` |
| "Over every train, sorted by their wagons" on a large table | per row, `grouped()` |
| "How many wagons in total?" | whole query: `func::count()`, or `db.count` |
| "How many reservations per status?" (one row per value) | `group_by` |

The per-row form starts from the model you want rows of, and keeps every
row of it. A grouped query starts from the rows you count, and gives one
row per value found: a journey without reservations has no group at all.

Next: [Sub-queries](subqueries.md).
