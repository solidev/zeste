# Indexes and constraints

Indexes and constraints are part of the model, like its columns. The
migrations write them, so nothing about the schema lives only in a
migration file, and `zeste check` notices when the model and the
migrations disagree.

[Column options](column-options.md) showed the simple cases, on one
column (`#[column(unique)]`, `#[column(index)]`). This page shows the
attributes written on the struct, for everything else:

| Attribute | What it is | Django |
| --- | --- | --- |
| [`#[index(on(a, b))]`](#an-index-on-several-columns) | an index on several columns | `Meta.indexes = [Index(fields=[…])]` |
| [`#[index(name, sql)]`](#an-index-written-in-sql) | an index on an expression, partial, GIN… | `Index(expressions…, condition=…)`, `GinIndex` |
| [`#[index(gin(col))]`](../queries/lookups.md#full-text) | a GIN index on a column (a `tsvector`) | `GinIndex(fields=[…])` |
| [`#[index(gist(col))]`](../geography.md#index) | a GiST index on a column; a geographic column has one by default | `spatial_index=True`, `GistIndex` |
| [`#[index(hnsw(col, cosine))]`](../vectors.md#indexes), `ivfflat(..)` | a pgvector index (feature `vector`) | pgvector's `HnswIndex`, `IvfflatIndex` |
| [`#[unique(on(a, b))]`](#unique-together) | columns unique together | `UniqueConstraint(fields=[…])`, `unique_together` |
| [`#[unique(on(a), where = "…", index)]`](#a-unique-index-partial-or-not) | a unique index, partial with `where` | `UniqueConstraint(fields=[…], condition=Q(…))` |
| [`#[check(name, sql)]`](#checks) | a condition every row must meet | `CheckConstraint` |

The examples come from one model:

```rust
// book/queries-project/src/lab.rs
{{#include ../../queries-project/src/lab.rs:article}}
```

`zeste schema` prints, for it:

```sql
{{#include ../../queries-project/out/ddl-article.txt}}
```

The sections below take each attribute in turn.

> **Coming from Django:** `Meta.indexes` and `Meta.constraints` are
> attributes on the struct, beside the fields: there is no inner `Meta`.

## An index on several columns

```rust
#[index(on(author_id, published))]
```

```sql
CREATE INDEX "lab_article_author_id_published_idx" ON "lab_article" ("author_id", "published");
```

An index on `(a, b)` helps the queries that filter on `a`, or on `a` and
`b`. The order of the columns matters: put first the column the queries
always filter on.

The name is `<table>_<columns>_idx`. Give `name = "…"` to describe an
existing database whose index has another name.

## An index written in SQL

An index that a list of columns cannot describe is written in SQL. `sql`
is what follows `ON <table>` in `CREATE INDEX`, and such an index must
have a `name`:

```rust
// an index on an expression: for filters on lower(title)
#[index(name = "lab_article_title_lower_idx", sql = "(lower(title))")]
// CREATE INDEX "lab_article_title_lower_idx" ON "lab_article" (lower(title));

// a GIN index on an array: for "contains" and "overlaps" filters
#[index(name = "lab_article_words_idx", sql = "USING gin (words)")]
// CREATE INDEX "lab_article_words_idx" ON "lab_article" USING gin (words);
```

With `unique`, it is a unique index on what `sql` says. A unique index
on columns is better written `#[unique(on(..), index)]`
([below](#a-unique-index-partial-or-not)): zeste then knows its columns,
and the upserts can target it.

Other common indexes, written the same way:

| Index | `sql = …` |
| --- | --- |
| a trigram index, for searches with `contains` | `"USING gin (upper(name) gin_trgm_ops)"` (extension `pg_trgm`) |
| a spatial index | `"USING gist (position)"` |
| a full-text index | `"USING gin (to_tsvector('french', title))"` |
| a descending index | `"(created DESC)"` |

An index that needs an extension needs the extension declared on the
domain: `zeste::migrations::domain!("network", schema()).extension("pg_trgm")`.

## Unique together

```rust
#[unique(on(author_id, title))]
```

```sql
ALTER TABLE "lab_article" ADD CONSTRAINT "lab_article_author_id_title_key" UNIQUE ("author_id", "title");
```

Two articles of the same author cannot have the same title; two authors
can. This is Django's `UniqueConstraint(fields=["author", "title"])` (or
the older `unique_together`). The sample uses it so that each place of a
train has one wagon:

```rust
// sample/crates/fleet/fleet-models/src/wagon.rs
#[unique(on(train_id, position))]
pub struct Wagon { … }
```

**NULLs.** By default PostgreSQL counts each `NULL` as different: two
rows `(NULL, 1)` do not break the constraint. `nulls_not_distinct`
counts them as equal (PostgreSQL 15 and later):

```rust
#[unique(name = "lab_article_ref_uniq", on(reference, version), nulls_not_distinct)]
// ALTER TABLE "lab_article" ADD CONSTRAINT "lab_article_ref_uniq" UNIQUE NULLS NOT DISTINCT ("reference", "version");
```

The derive checks the names of the columns:

```text
{{#include ../../queries-project/out/constraints-no-column.txt}}
```

### A unique index, partial or not

`index` makes the uniqueness a unique index instead of a constraint.
With `where`, the index is *partial*: the rows that do not meet the
condition are left out. Here an author may have only one draft at a
time, but any number of published articles:

```rust
#[unique(on(author_id), where = "NOT published", index, name = "lab_article_one_draft_idx", variant = OneDraft)]
// CREATE UNIQUE INDEX "lab_article_one_draft_idx" ON "lab_article" ("author_id") WHERE NOT published;
```

This is Django's `UniqueConstraint(fields=[…], condition=Q(…))`. The
sample uses one so that a seat is booked once per journey, the cancelled
reservations left aside:

```rust
// sample/crates/booking/booking-models/src/reservation.rs
#[unique(
    on(journey_id, wagon_id, seat),
    where = "status = 'booked' AND seat IS NOT NULL",
    index,
    name = "booking_reservation_seat_idx"
)]
```

A constraint cannot have a condition, so `where` without `index` does
not compile:

```text
error: a unique with a condition is a partial unique index, which a constraint cannot be: add `index`, #[unique(on(..), where = "…", index)]
```

`zeste check` finds a partial index by its name; it does not compare the
text of its condition with the database's.

### The model's uniques: `<Model>Unique` {#model-uniques}

The derive writes an enum of the model's uniques, one variant each: its
key, each `#[column(unique)]`, then each `#[unique(on(..))]`, in that
order. A variant is named from its columns (`ArticleUnique::Id`,
`ArticleUnique::AuthorIdTitle`), or by `variant = …`
(`ArticleUnique::OneDraft`). The upserts and the bulk writes take one, to
say which row an object meets ([Writing rows](../queries/writing.md#creating-or-updating-one-object)).
Another model's unique does not compile:

```text
error[E0277]: `CountryUnique` is not a unique of `Commune`
```

Two uniques of the same columns would have the same name, and the derive
asks you to name one:

```text
error: two uniques of `Zone` are the variant `ZoneUnique::StorageIdCode`: name one with `variant = …`, #[unique(on(..), variant = …)]
```

A unique index written in SQL (`#[index(unique, sql = …)]`) and a unique
on a column the model does not write (generated, or read through SQL)
have no variant: zeste does not know their columns' values.

When a write through the API breaks the constraint, the answer is a 400.
To have the message on a field, declare the uniqueness on the
[input](../inputs.md) too.

## Checks

```rust
#[check(name = "lab_article_version_check", sql = "version > 0")]
```

```sql
ALTER TABLE "lab_article" ADD CONSTRAINT "lab_article_version_check" CHECK (version > 0);
```

A check constraint is a condition, in SQL, that every row must meet:
Django's `CheckConstraint(condition=Q(version__gt=0))`. The condition can
use every column of the row, not the other rows.

`name` and `sql` are both required. A write that breaks it is refused by
the database:

```rust
{{#include ../../queries-project/src/models.rs:check}}
```

```text
{{#include ../../queries-project/out/constraints-check.txt}}
```

Through the API, it is a 400. Checks are the place for rules that must
hold whoever writes: a positive number (`"capacity > 0"`), an order
between two dates (`"arrives_at > departs_at"`), a value in a list
(`"status IN ('draft', 'sent', 'paid')"`).

## Names an existing database already has

Every constraint and index zeste writes has a name, built from PostgreSQL's
conventions (`_key`, `_idx`, `_fkey`, `_pkey`). To describe a database
made by Django or by hand, give each its existing name, so that the
migrations do not rename it: `name = "…"` on these attributes,
`unique = "…"` and `index = "…"` on columns, `constraint` and `index` on
foreign keys, `key_name` on the model. `zeste constraints` lists those that
differ. See [Migrations](../migrations.md#names).

Next: [Scopes and scoped models](scopes.md).
