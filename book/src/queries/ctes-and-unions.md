# CTEs and unions

Two tools for queries that a chain of filters cannot say:

- a **CTE** (*common table expression*, SQL's `WITH`) names a query, so
  that another query can read it, join it, or call it recursively;
- a **union** puts the rows of two queries together.

Django has `union()`, and CTEs only through the `django-cte` package. The
examples run on the sample's data.

## CTEs

### A CTE whose columns are a row: `Cte::of` {#a-ctes-columns-as-a-row}

A CTE's columns are best described by a struct that derives
[`Row`](rows.md): its fields name the columns and
give their types. Here, the stations journeys leave from:

```rust
{{#include ../../queries-project/src/ctes.rs:row}}
```

```rust
{{#include ../../queries-project/src/ctes.rs:cte-row}}
```

```sql
{{#include ../../queries-project/out/ctes-cte-row.sql}}
```

keeps the stations `{{#include ../../queries-project/out/ctes-cte-row.txt}}`.

- `Cte::of(name, query)` names a query that selected a row's columns
  (`Busy::columns()`). It is a [`Cte<Busy>`](api:zeste::query::Cte), and its columns are named
  after the row's fields.
- `.with(&cte)` adds it to a query's `WITH`.
- `cte.c()` gives its columns, one method per field: `busy.c().station()`
  is the column `station`, an expression of the field's type (a
  `StationId`). A field that is an `Option` gives a column that may be
  null.
- `cte.values(|c| c.station())` is `SELECT station FROM busy`, for
  `in_sub`.
- `cte.rows()` gives the CTE's own rows, read as the row:
  `db.rows(&busy.rows())` is a `Vec<Busy>`.

The columns are checked when the code compiles. A column misspelt is the
compiler's error:

```text
{{#include ../../queries-project/out/ctes-row-misspelt.txt}}
```

A column compared with a column of another type does not compile either
(`Station::name().eq(busy.c().station())`), and a column that may be null
is read as an `Option`, as a model's are. A query whose columns are a
tuple has no names to give its CTE: `Cte::of` refuses it, and
`Cte::new` (below) names them by text.

```text
{{#include ../../queries-project/out/ctes-row-tuple.txt}}
```

### Joining a CTE: `join_cte`

`join_cte(&cte.r(), on)` is an `INNER JOIN` on a condition, and the CTE's
columns can then be read and selected beside the model's:

```rust
{{#include ../../queries-project/src/ctes.rs:cte-join}}
```

```sql
{{#include ../../queries-project/out/ctes-cte-join.sql}}
```

```text
{{#include ../../queries-project/out/ctes-cte-join.txt}}
```

`cte.r().alias("other")` is a second, independent read of the same CTE,
joined under another name; its columns are `other.c()`. The tree walks
are CTEs that you join this way, their columns typed as a row's
(`below.c().key()`): see
[Walks as CTEs](trees.md#walks-as-ctes-descendants-descendants_of-ancestors_of).
A CTE can be joined inside a sub-query too, and filtered on its columns.

### A recursive CTE: `Cte::recursive_of`

The [tree functions](trees.md) cover the usual walks. For a walk of your
own, `Cte::recursive_of` writes `WITH RECURSIVE`: a *base* query, and a
*step* that receives the CTE itself, to join to it.

The step reads the CTE's own columns (`depth + 1`), which no model has:
its row is a **row without a model**, `#[row(cte)]`. Its fields only say
the columns' names and types; each query gives them, in the fields'
order, with `Below::columns((…))`:

```rust
{{#include ../../queries-project/src/ctes.rs:below}}
```

```rust
{{#include ../../queries-project/src/ctes.rs:recursive}}
```

```sql
{{#include ../../queries-project/out/ctes-recursive.sql}}
```

```text
{{#include ../../queries-project/out/ctes-recursive.txt}}
```

Each column given is held to its field when the code compiles: one of
another type, or a column too many or too few, is refused.

```text
{{#include ../../queries-project/out/ctes-row-wrong-type.txt}}
```

Joined, the CTE keeps the stations below France, but not France's own
(`depth` 0):

```rust
{{#include ../../queries-project/src/ctes.rs:recursive-join}}
```

keeps the stations `{{#include ../../queries-project/out/ctes-recursive-join.txt}}`.

A row without a model reads any query's columns, given this way. It has
no `from` nor `expr`, and is not an action's answer: it does not know its
keys' models, nor their prefixes, so it writes no `Serialize`. Derive
serde's beside it to send it.

The step runs again on the rows the previous step found, until it finds
none. Unlike zeste's own walks, this one does not protect itself against
cycles: a row that is its own ancestor makes it run forever. Use it on
data that cannot have cycles, or keep the keys seen, as zeste's walks do.

### Columns named by text: `Cte::new` and `Cte::recursive`

A CTE can also name its columns by text, without a row:

```rust
{{#include ../../queries-project/src/ctes.rs:cte}}
```

```sql
{{#include ../../queries-project/out/ctes-cte.sql}}
```

keeps the stations `{{#include ../../queries-project/out/ctes-cte.txt}}`.

`Cte::new(name, columns, query)` takes the names; the query selects as
many values. `cte.select("col")` is `SELECT col FROM cte`, and
`cte.col::<T>("col")` one of its columns as an expression.
`Cte::recursive(name, columns, base, |cte| step)` is the recursive form.

**These are not checked before the query runs**: the names are text, and
the type `col::<i64>` claims, and that the column is never null, are the
code's word. A name misspelt is PostgreSQL's error, at the first run:

```rust
{{#include ../../queries-project/src/ctes.rs:wrong-column}}
```

```text
{{#include ../../queries-project/out/ctes-wrong-column.txt}}
```

`col::<T>` and `select("…")` are there for what a row cannot say, and
only there: on a CTE built with `Cte::new` or `Cte::recursive`. A CTE
whose columns are typed (`Cte::of`, `Cte::recursive_of`, a tree walk's)
refuses them when the code compiles, on its `r()` and its aliases too,
and points to `c()`. A column named by text would otherwise be checked
by PostgreSQL only, at the first run, and a column renamed in the row
would still be accepted by the compiler:

```text
{{#include ../../queries-project/out/ctes-row-by-text.txt}}
```

## Unions

### `union` and `union_all`

```rust
{{#include ../../queries-project/src/ctes.rs:union}}
```

```sql
{{#include ../../queries-project/out/ctes-union.sql}}
```

keeps the stations `{{#include ../../queries-project/out/ctes-union.txt}}`, and `db.count` of it answers `{{#include ../../queries-project/out/ctes-union-count.txt}}`.
Paris Montparnasse is in both branches, but comes once: `UNION` removes
rows that are the same in every column. `union_all` keeps every row of
both: its count is `{{#include ../../queries-project/out/ctes-union-all-count.txt}}`, Paris twice.

Both branches are queries of the **same model** that read its rows. Each
keeps its own filters, order and limit. A branch that selects its own
columns is refused when the code compiles: unite the model's rows, and
select after the union, or [unite selected columns](#selected-columns-of-several-models).

```text
{{#include ../../queries-project/out/ctes-union-mixed.txt}}
```

### A union is a query

A union is a [`Query<Station>`](api:zeste::query::Query) like any other: it is filtered (through
relations too), ordered, counted, paginated and read as models.

```rust
{{#include ../../queries-project/src/ctes.rs:union-query}}
```

```sql
{{#include ../../queries-project/out/ctes-union-query.sql}}
```

keeps the station `{{#include ../../queries-project/out/ctes-union-query.txt}}`. So a union can be a resource's base query,
or the result of a scope.

When the two branches are on the same table, a filter with `|` is
usually simpler and faster than a union. A union is for branches that
need different joins, orders, limits, or a value of their own.

### Selected columns, of several models {#selected-columns-of-several-models}

Two queries that select the **same columns** are united too, whatever
their models: here the stations' cities and the regions' names, in one
list. The union is a [`Union<(String,)>`](api:zeste::query::Union), read as its rows with nothing
written:

```rust
{{#include ../../queries-project/src/ctes.rs:union-rows}}
```

```sql
{{#include ../../queries-project/out/ctes-union-rows.sql}}
```

```text
{{#include ../../queries-project/out/ctes-union-rows.txt}}
```

As for the model's rows, `UNION` gives a row both branches have once,
`union_all` keeps both. A union of selected columns is chained with `union` and
`union_all`, and limited with `limit` and `offset`. Branches that select
columns of other types, or another number of them, do not compile:

```text
{{#include ../../queries-project/out/ctes-union-other-columns.txt}}
```

A tuple has no names: to filter or order the union by its columns, select
a row's columns in each branch, a [row without a
model](#a-recursive-cte-cterecursive_of) (`#[row(cte)]`) when the models
differ. `union.c()` then gives the columns, typed, as `cte.c()` does, and
the rows are read as the row:

```rust
{{#include ../../queries-project/src/ctes.rs:named}}
```

```rust
{{#include ../../queries-project/src/ctes.rs:union-named}}
```

```sql
{{#include ../../queries-project/out/ctes-union-named.sql}}
```

```text
{{#include ../../queries-project/out/ctes-union-named.txt}}
```

Django's `union()` of two `values_list()` is this, with the columns
checked when the code compiles. A union of selected columns is not a
query of a model: it has no relations to filter through, and it is not a
resource's base query; a union of the model's rows is.

### Telling the branches apart: `Extra` {#telling-the-branches-apart-extra}

To know which branch a row came from, give each branch a value of an
[extra](selecting.md#values-beside-the-models-columns-extra). The extra
makes the union itself: `SCORE.union([...])` takes the branches, each
with its value, so that every branch has the extra by construction.

```rust
{{#include ../../queries-project/src/ctes.rs:extra}}
```

```sql
{{#include ../../queries-project/out/ctes-extra.sql}}
```

```text
{{#include ../../queries-project/out/ctes-extra.txt}}
```

Stations 1 and 2 are in both branches, so they come twice, once per
score: the rows differ in `score`, so `UNION` keeps both. This is how a
search ranks its results: one branch per kind of match, each with its
score, the best first. `SCORE.union_all([...])` is the same with
`UNION ALL`.

The constant holds the name and the type: a value of another type does
not compile,

```text
{{#include ../../queries-project/out/ctes-extra-type.txt}}
```

and a union takes two to sixteen branches:

```text
{{#include ../../queries-project/out/ctes-one-branch.txt}}
```

`SCORE.union` unites the model's rows: a branch that selects its own
columns is refused when the code compiles (select after the union).

Two queries with extras united by hand (`a.extra(..).union(b)`) may not
agree on their extras. That is refused when the query is first built,
loudly; the form above cannot be wrong:

```rust
{{#include ../../queries-project/src/ctes.rs:extra-by-hand}}
```

```text
{{#include ../../queries-project/out/ctes-extra-by-hand.txt}}
```

Reading an extra in a query that does not set it is refused the same way,
at the first run.

Next: [Transactions and locks](transactions.md).
