# Trees

A [tree model](../models/trees.md) has rows whose parent is a row of the
same table: `#[model(tree = "parent_id")]`. Questions about a tree
("Bretagne and everything inside it", "the regions above Finistère",
"France › Bretagne › Finistère") need to walk the parent column as many
times as the tree is deep. SQL does that with recursive queries (`WITH
RECURSIVE`). The model derive writes them for you, as functions of the
model.

In Django, you would add `django-mptt` or `django-treebeard`, which store
extra columns (`lft`, `rght`, `path`, `depth`) and keep them up to date
at every write. zeste stores nothing more than the parent; each walk reads
the tree when it is asked.

## The sample's tree

```text
level 0   level 1     level 2
1 France
          2 Bretagne
                      3 Finistère
          4 Occitanie
5 Italia
```

The same tree, with two walks of the next sections: `Region::subtree(2)`
keeps Bretagne and what is below it, `Region::ancestry(3)` goes up from
Finistère to the root:

```d2 title="The sample's regions: a forest of two trees; a walk down from Bretagne, a walk up from Finistère"
direction: down
france: "1 France\nlevel 0"
italia: "5 Italia\nlevel 0"
occitanie: "4 Occitanie\nlevel 1"
sub: "Region::subtree(2): 2, 3" {
  style.stroke-dash: 4
  bretagne: "2 Bretagne\nlevel 1"
  finistere: "3 Finistère\nlevel 2"
  bretagne -> finistere
}
france -> sub.bretagne
france -> occitanie
sub.finistere -> sub.bretagne: "Region::ancestry(3): 3, 2, 1" {
  style.stroke-width: 3
}
sub.bretagne -> france: {style.stroke-width: 3}
```

Two roots, France and Italia: a *forest*. Every walk stays inside the
tree it starts in. The stations: Paris (1) is in France, Rennes (2) in
Bretagne, Brest (3) and Quimper (4) in Finistère, Toulouse (5) in
Occitanie, Milano (6) in Italia.

## Walking down: `subtree`

`Region::subtree(start)` is the keys of the starting rows **and of every
row below them**, ready for `in_sub`:

```rust
{{#include ../../queries-project/src/trees.rs:subtree}}
```

```sql
{{#include ../../queries-project/out/trees-subtree.sql}}
```

keeps the stations `{{#include ../../queries-project/out/trees-subtree.txt}}`.

You do not write any of this. Three things are worth knowing about it:

- The walk is **inside the sub-query**. So it can go anywhere a
  condition goes, in an `EXISTS` or an `IN` inside another query, and the
  tree is walked once for the query, however deep.
- It keeps the **`seen`** keys of each branch, and does not enter a row
  twice: a row that is, by mistake, its own ancestor does not make the
  query run forever.
- It counts the **depth** from the start, and can know the **level** from
  the root: the options below use them.

`subtree` takes one key (`2`), several (`vec![1, 5]`), another walk, or a
sub-query of keys.

### Options

Each option narrows the walk. The keys each gives, on the sample's tree
(France and everything below, strictly below, the same written with a
boolean, at most one level below, no deeper than level 1, only the rows
at level 1, at level 2, without entering Bretagne):

| Walk | Keys |
| --- | --- |
{{#include ../../queries-project/out/trees-subtree-options.txt}}

- **`max_down(n)`** counts from the starting rows: `n` levels below them.
- **`down_to_level(n)`** and **`at_level(n)`** count from the root of
  each row's tree, the roots being at level 0. To know the level, the walk
  first goes up from its starting rows; a row with no root above it (in a
  cycle) has no level, and is left out.
- **`stop_at(cond)`** does not enter a row that matches `cond`, nor what
  is below it.
- The bounds are included: `max_down(1)` keeps level 1.

## Walking up: `ancestry`

`Region::ancestry(start)` is the keys of the starting rows **and of every
row above them**:

```rust
Region::id().in_sub(Region::ancestry(3))   // Finistère, Bretagne, France
```

| Walk | Keys |
| --- | --- |
{{#include ../../queries-project/out/trees-ancestry-options.txt}}

(everything above Finistère and itself, strictly above, its parent, no
nearer the root than level 1, its ancestor at level 1, then two walks
composed, and a walk from a condition.)

Walks compose: a walk can start from another one, as
`Region::subtree(Region::ancestry(3).at_level(1))` does in the table:
the level-1 ancestor of Finistère, and everything below it.

## Starting from a condition: `subtree_where`, `ancestry_where`

A walk can start from the rows that match a condition, instead of keys:

```rust
{{#include ../../queries-project/src/trees.rs:subtree-where}}
```

keeps the stations `{{#include ../../queries-project/out/trees-subtree-where.txt}}`. `ancestry_where` is the same upwards (the table above).

Notice how the first question is turned around. "The station's region,
or one of its ancestors, is Bretagne" would walk **up** from every
station's region. "The station's region is in the subtree of the regions
called Bretagne" walks **down** once, from Bretagne. The rows are the
same, and the second is much faster: on some twenty thousand rows of a
real application, 10 ms instead of a second. Write it this way whenever
the condition is "this or an ancestor matches".

## Pairs of start and row: `with_start`

`with_start()` gives `(start, key)` pairs: for each row reached, the row
its walk started from. Both are the model's keys, `RegionId`s, and
`db.rows` reads them with nothing written:

```rust
{{#include ../../queries-project/src/trees.rs:with-start}}
```

```text
{{#include ../../queries-project/out/trees-with-start.txt}}
```

Finistère (3) reaches 3, 2, 1; Occitanie (4) reaches 4, 1.

The pairs are a region's keys: written as raw ones, they do not compile.

```text
{{#include ../../queries-project/out/trees-walk-raw-keys.txt}}
```

It is what you need to give each row a value that one of its ancestors
carries. Started from the rows that carry a value, and stopped at them,
each row is reached from its **nearest** carrier:

```rust
{{#include ../../queries-project/src/trees.rs:carriers}}
```

```text
{{#include ../../queries-project/out/trees-carriers.txt}}
```

Finistère (3) takes Bretagne's value, Occitanie (4) France's.

(A walk does not stop at its own starting rows: `stop_at` applies to the
rows it would enter next.)

## A row's path: `paths`

`Region::paths(&db, ids, column)` reads, for each row, its ancestors from
the root down to itself, with one column of each, in one query:

```rust
{{#include ../../queries-project/src/trees.rs:paths}}
```

```text
{{#include ../../queries-project/out/trees-paths.txt}}
```

A key that is not in the table (99) is not in the map. This is what a
breadcrumb needs, and what a serializer's
[computed field](../serializers.md) calls for a page of rows.

## The whole tree, in order: `tree`

`Region::tree(order)` is every row of the table with its depth and its
path from the root, to list the tree depth-first:

```rust
{{#include ../../queries-project/src/trees.rs:tree}}
```

```text
{{#include ../../queries-project/out/trees-tree.txt}}
```

```sql
{{#include ../../queries-project/out/trees-tree.sql}}
```

- `with_tree(&tree)` adds the walk to the query and joins it.
- `tree.depth()` is the row's depth (0 for a root), `tree.path()` the keys
  from the root down to it (a `Vec<RegionId>`), `tree.key()` the row's own
  key (a `RegionId`). `Region::tree(..)` is a [`Tree<Region>`](api:zeste::query::Tree), and
  `with_tree` takes a tree of the query's model. `tree.ordering::<T>()`,
  the values siblings are ordered by from the root, says its type itself:
  it is not checked (a function may choose the order when it runs).
- `tree.asc()` orders depth-first, each row followed by what is below it,
  siblings in the order of the expression given (here, their names);
  `tree.desc()` is the reverse.
- `tree(order)` orders the siblings by any expression;
  `tree_by_text(order)` casts it to `text` first, which a `character
  varying` column needs (the walk's arrays must have one type).

The tree's columns filter like any other:

```rust
{{#include ../../queries-project/src/trees.rs:tree-filter}}
```

```text
{{#include ../../queries-project/out/trees-tree-filter.txt}}
```

The tree starts from the roots (rows whose parent is `NULL`). Rows caught
in a cycle have no root, and are not in it.

## Walks as CTEs: `descendants`, `descendants_of`, `ancestors_of`

The walks above are sub-queries. The same walks also exist as *CTEs*,
named queries you join to ([CTEs](ctes-and-unions.md)). Their columns are
known, typed: `below.c().key()` is the region reached, a `RegionId`, as
`Cte::of`'s columns are ([A CTE whose columns are a
row](ctes-and-unions.md#a-ctes-columns-as-a-row)):

```rust
{{#include ../../queries-project/src/trees.rs:descendants}}
```

```sql
{{#include ../../queries-project/out/trees-descendants.sql}}
```

keeps the stations `{{#include ../../queries-project/out/trees-descendants.txt}}`.

| Function | Its rows | Columns (`c()`) |
| --- | --- | --- |
| `descendants(id)` | the row and every row below it: a [`Cte<Descent<Region>>`](api:zeste::query::Cte) | `start`, `key`, `depth`, `level` |
| `descendants_of(ids)` | the same, for several starting rows | the same |
| `ancestors_of(ids)` | the rows and every row above them: a `Cte<Ascent<Region>>` | `start`, `key`, `parent`, `height` |

- `start` is the row the walk started from, `key` the row reached: both
  the model's keys (`RegionId`).
- `depth` counts the levels below `start`, `height` the levels above it
  (0 for the starting row itself); `parent` is the reached row's parent,
  `None` for a root.
- `level` is the level from the root when a level option asked for it
  (`Region::subtree(..).at_level(2).ctes(name)`), `None` otherwise.
- `seen` (`c().seen()`) holds the keys of the branch, which keeps a cycle
  in the data from walking for ever; it is not read with the rows.

The walk's own rows are read as its row, with nothing written:

```rust
{{#include ../../queries-project/src/trees.rs:descendants-rows}}
```

```text
{{#include ../../queries-project/out/trees-descendants-rows.txt}}
```

A column misspelt is the compiler's error, and a walk's key compared with
another table's key is refused as a key of another table is
([Primary keys](../models/primary-keys.md)):

```text
{{#include ../../queries-project/out/trees-walk-misspelt.txt}}
```

Its columns are not named by text either: `below.col::<i64>("id")`
is refused when the code compiles, on the walk, its `r()` and its
aliases, as on any CTE whose columns are typed ([Columns named by
text](ctes-and-unions.md#columns-named-by-text-ctenew-and-cterecursive)):

```text
{{#include ../../queries-project/out/trees-walk-by-text.txt}}
```

The `start` column is what makes "for several regions at once" possible,
here the number of stations in each region and below it:

```rust
{{#include ../../queries-project/src/trees.rs:descendants-of}}
```

```text
{{#include ../../queries-project/out/trees-descendants-of.txt}}
```

France has 5 stations below it, Bretagne 3, Italia 1.

Prefer `subtree` and `ancestry` in conditions: they are shorter and go
anywhere. Use the CTEs to join the walk and read its columns.

## Summary

| Function | Gives | Use for |
| --- | --- | --- |
| `subtree(start)` | keys: the rows and below | `in_sub` in a condition |
| `subtree_where(cond)` | keys: the matching rows and below | "this or an ancestor matches" |
| `ancestry(start)` | keys: the rows and above | `in_sub` in a condition |
| `ancestry_where(cond)` | keys: the matching rows and above | "this or a descendant matches" |
| `….with_start()` | `(start, key)` pairs of the model's keys | values carried by ancestors |
| `paths(&db, ids, column)` | each row's ancestors, with a column | breadcrumbs |
| `tree(order)`, `tree_by_text(order)` | every row with depth and path | listing a tree |
| `descendants(id)`, `descendants_of(ids)`, `ancestors_of(ids)` | CTEs of [`Descent`](api:zeste::query::tree::Descent) and [`Ascent`](api:zeste::query::tree::Ascent) rows | joining the walk |

Options of `subtree`: `without_self`, `include_self(bool)`, `max_down(n)`,
`down_to_level(n)`, `at_level(n)`, `stop_at(cond)`, `with_start`.
Options of `ancestry`: `without_self`, `include_self(bool)`, `max_up(n)`,
`up_to_level(n)`, `at_level(n)`, `with_start`.

Next: [CTEs and unions](ctes-and-unions.md).
