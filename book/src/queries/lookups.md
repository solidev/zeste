# Lookups on texts, arrays and JSON

Besides the comparisons of [Conditions](conditions.md), some column types
have lookups of their own: searching in a text, testing what an array
holds, looking inside JSON. This page lists them all, with the SQL each
one sends and, on the sample's stations, the rows it keeps.

The parts of dates (Django's `__year`, `__month`, `__date`) are on
[Dates and times](dates.md).

## Texts

### Case-insensitive lookups

```rust
{{#include ../../queries-project/src/lookups.rs:iexact}}
```

```rust
{{#include ../../queries-project/src/lookups.rs:icontains}}
```

```rust
{{#include ../../queries-project/src/lookups.rs:istartswith}}
```

```sql
{{#include ../../queries-project/out/lookups-iexact.sql}}
{{#include ../../queries-project/out/lookups-icontains.sql}}
{{#include ../../queries-project/out/lookups-istartswith.sql}}
```

They keep the stations `{{#include ../../queries-project/out/lookups-iexact.txt}}` (Rennes), `{{#include ../../queries-project/out/lookups-icontains.txt}}` (Toulouse Matabiau)
and `{{#include ../../queries-project/out/lookups-istartswith.txt}}` (Paris Montparnasse).

These are Django's `iexact`, `icontains` and `istartswith`, written as
Django writes them for PostgreSQL: with `upper(…)` on both sides, not with
`ILIKE`. The rows are the same (but for a few rare letters), and in a
database whose locale is not `C`, `upper` is faster: `ILIKE` lowercases
both sides on every row.

The text you give is matched **as it is**: a `%` or a `_` in it is a
plain character, not a wildcard. So a search box can pass what the user
typed.

An index that helps these lookups is a trigram index on the same
expression ([Indexes](../models/constraints.md#an-index-written-in-sql)):

```rust
#[index(name = "network_station_name_trgm", sql = "USING gin (upper(name) gin_trgm_ops)")]
```

### Case-sensitive lookups

```rust
{{#include ../../queries-project/src/lookups.rs:sensitive}}
```

```sql
{{#include ../../queries-project/out/lookups-startswith.sql}}
{{#include ../../queries-project/out/lookups-endswith.sql}}
{{#include ../../queries-project/out/lookups-text-contains.sql}}
```

They keep `{{#include ../../queries-project/out/lookups-startswith.txt}}` (Toulouse Matabiau), `{{#include ../../queries-project/out/lookups-endswith.txt}}` (Milano Centrale) and
`{{#include ../../queries-project/out/lookups-text-contains.txt}}` (Paris Montparnasse). These are Django's `contains`,
`startswith` and `endswith`: a `LIKE`, so the case counts ("tou" keeps
none). The term is matched as it is, its `%` and `_` plain, as for the
case-insensitive ones.

`iendswith` is the last of Django's case-insensitive ones:

```rust
{{#include ../../queries-project/src/lookups.rs:iendswith}}
```

```sql
{{#include ../../queries-project/out/lookups-iendswith.sql}}
```

It keeps `{{#include ../../queries-project/out/lookups-iendswith.txt}}` (Paris Montparnasse).

`contains` on a text is not `contains` on an array (below): the path's
type chooses, as a [filter's lookup](../filters.md) does.

### Your own patterns: `like` and `ilike`

```rust
{{#include ../../queries-project/src/lookups.rs:like}}
```

```sql
{{#include ../../queries-project/out/lookups-like.sql}}
{{#include ../../queries-project/out/lookups-ilike.sql}}
```

They keep `{{#include ../../queries-project/out/lookups-like.txt}}` and `{{#include ../../queries-project/out/lookups-ilike.txt}}` (Milano Centrale). Here the
pattern is yours: `%` is any text, `_` is any one character. `like` is
case-sensitive, `ilike` is not.

To put a user's text inside a pattern of your own (two terms, `%a%b%`),
escape it with `like_escape`, so that their `%` stays a `%`:

```rust
{{#include ../../queries-project/src/lookups.rs:escape}}
```

```sql
{{#include ../../queries-project/out/lookups-escape.sql}}
```

### Ignoring accents: `unaccent`

```rust
{{#include ../../queries-project/src/lookups.rs:unaccent}}
```

```sql
{{#include ../../queries-project/out/lookups-unaccent.sql}}
```

`.unaccent()` turns a text path into an expression without accents, on
which the same lookups work: "Finistère" then matches "finistere". It
uses PostgreSQL's `unaccent` extension, which the domain must declare
(`domain!(…).extension("unaccent")`). `zeste check` refuses a resource
whose search needs it when no domain declares it; a query of your own
that uses `.unaccent()` without the extension fails with `function
unaccent(character varying) does not exist`.

### Upper case: `upper`

```rust
{{#include ../../queries-project/src/lookups.rs:upper}}
```

```sql
{{#include ../../queries-project/out/lookups-upper.sql}}
```

`.upper()` is an expression too, for your own comparisons.

### Similar texts: trigram similarity

```rust
{{#include ../../queries-project/src/lookups.rs:similarity}}
```

```sql
{{#include ../../queries-project/out/lookups-similarity.sql}}
```

```text
{{#include ../../queries-project/out/lookups-similarity.txt}}
```

`similarity(other)` says how close two texts are, from 0 (nothing in
common) to 1 (the same), by their trigrams: PostgreSQL's `pg_trgm`,
Django's `TrigramSimilarity`. It is a `real` (`Typed<f32, _>`): compare
it (`.gt(0.3)`), order by it (`.desc()`), select it. `other` is a text or
an expression of text. `word_similarity(other)` is Django's
`TrigramWordSimilarity`: how close `other` is to a part of the text, for
a short term against a long label.

`similar_to(other, threshold)` is the condition, a `Cond`: is the text
that close at least?

```rust
{{#include ../../queries-project/src/lookups.rs:similar-to}}
```

```sql
{{#include ../../queries-project/out/lookups-similar-to.sql}}
```

It says the same as `similarity(other).ge(threshold)`, and an index can
find its rows ([below](#similar-index)).

All three need zeste's feature `trigram`, and the extension:

```toml
zeste = { version = "…", features = ["trigram"] }
```

```rust
zeste::migrations::domain!("network", schema()).extension("pg_trgm")
```

Without the feature, they do not compile, and say so:
"trigram similarity needs zeste's feature `trigram`". With it, `zeste check`
wants a domain that declares the extension: "zeste's feature `trigram`
uses the extension `pg_trgm`, which no domain declares: add
`.extension("pg_trgm")` to a domain". So a query never meets a missing
`similarity` function at run time.

#### On a large table: an index {#similar-index}

`similarity(..).gt(0.3)` reads every row of the table, which is fine for a
few thousand. On three million names, zeste's trials measured 36 s, and
0.9 s for `similar_to`, by a trigram index:

```rust,ignore
#[index(name = "company_name_trgm", sql = "USING gin (name gin_trgm_ops)")]
```

- The index serves the operator `%`, whose threshold PostgreSQL reads from
  a setting, `pg_trgm.similarity_threshold`. The rendered query carries
  the setting (the comment under the SQL above), and `Db` sends it for
  one transaction: the one open, or a short one of its own (`BEGIN`, the
  setting, the query, `COMMIT`). Nothing stays on the connection. Run by
  hand with `query_sql`, the text needs its setting too: `sql.settings`.
- With several `similar_to`s in one query, the lowest threshold is sent,
  and each condition still holds its own.
- A threshold out of 0 to 1 is brought back in it. A low one (0.1) makes
  the index give many rows to read again.
- The index of `lower(name)` serves `Company::name().lower().similar_to(..)`.

The index is not always the quickest. When the **other** filters leave few
rows, `similarity(..).ge(..)` on those rows beats it: 0.35 s against 2.9 s
for the companies of one town, in a real application.
`db.estimate(&query)` on the other filters tells which case it is, in under
a millisecond:

```rust,ignore
let in_town = Query::<Company>::new().filter(Company::town_id().eq(town));
let near = match db.estimate(&in_town).await? < 50_000 {
    true => Company::name().similarity(words).ge(0.6),
    false => Company::name().similar_to(words, 0.6),
};
let found = db.all(&in_town.filter(near)).await?;
```

### Full-text search on a stored vector {#full-text}

A `tsvector` column holds a text's words, normalized in a text search
configuration (`french` makes "gares" and "gare" one word). Kept by the
database as a [generated column](../models/column-options.md#generated-a-column-the-database-computes),
with a GIN index, it is searched without reading every row: Django's
`SearchVectorField`, `SearchQuery`, `SearchRank`.

```rust
// crates/zeste/tests/full_text.rs
#[derive(Debug, Clone, Model)]
#[model(table = "fts_article")]
#[index(gin(search))]
pub struct Article {
    pub id: i64,
    pub label: String,
    /// The label's words, in French: made by the database.
    #[column(sql = "tsvector", generated = "to_tsvector('french', label)")]
    pub search: TsVector,
}
```

```rust
use zeste::query::text_search::TsQuery;

let q = TsQuery::websearch("nuit -bus").config("french");
Query::<Article>::new()
    .filter(Article::search().matches(q.clone()))
    .order_by([Article::search().rank_cd(q).desc()]);
```

| Query | SQL | A text that… |
| --- | --- | --- |
| `TsQuery::websearch(t)` | `websearch_to_tsquery` | a search box sends: words, `"a phrase"`, `or`, `-word`; never an error |
| `TsQuery::plain(t)` | `plainto_tsquery` | has every word |
| `TsQuery::phrase(t)` | `phraseto_tsquery` | has the words next to each other, in order |
| `TsQuery::raw(t)` | `to_tsquery` | PostgreSQL's syntax (`gare & !nord`, `voyag:*`): not for what a user types, a query that does not read is an error |

`.config("french")` gives the configuration, the one the column was made
with (a custom one, `fr_unaccent`, too); without it, the server's default
(`default_text_search_config`).

| Method | SQL | Django |
| --- | --- | --- |
| `.matches(q)` on a `TsVector` | `@@`, served by a GIN index | `search_vector=SearchQuery(..)` |
| `.rank(q)`, `.rank_cd(q)` | `ts_rank`, `ts_rank_cd` (the words' closeness counted): a `real` to order by | `SearchRank`, `cover_density=True` |
| `.headline(q)` on a text | `ts_headline`: the text, its words marked `<b>…</b>` | `SearchHeadline` |

`headline` works on the text, not the vector: select it for the rows of
a page (`Le <b>bus</b> de nuit`), never to filter. A list's search on
such a column is the mode `stored("french")` ([Filters](../filters.md#the-search-modes)).

### Regular expressions

There is no method for a regular expression on a path. Write it with an
[expression template](expressions.md#sql-templates-wrap):

```rust
{{#include ../../queries-project/src/lookups.rs:regex}}
```

```sql
{{#include ../../queries-project/out/lookups-regex.sql}}
```

zeste puts the template in parentheses, so that the comparison that
follows (`= $1`) applies to the whole of it. The template is SQL written
by hand: nothing checks it before it runs.

(A resource's search has a `regex` mode, for a client's search:
[Filters](../filters.md).)

## Arrays

An array column (`Vec<String>`, `Vec<i64>`, `Vec<i32>`, `Vec<i16>`) has
two lookups, those of Django's `ArrayField`. The stations' `services`:
Paris has `{wifi,lift,bikes}`, Rennes `{wifi,lift}`, Brest `{wifi}`,
Quimper `{}`, Toulouse `{wifi,bikes}`, Milano `{lift}`.

```rust
{{#include ../../queries-project/src/lookups.rs:contains}}
```

```sql
{{#include ../../queries-project/out/lookups-contains.sql}}
{{#include ../../queries-project/out/lookups-overlaps.sql}}
```

They keep `{{#include ../../queries-project/out/lookups-contains.txt}}` and `{{#include ../../queries-project/out/lookups-overlaps.txt}}`.

| zeste | SQL | Django | Matches when the column holds |
| --- | --- | --- | --- |
| `contains(values)` | `@>` | `contains` | every one of the values |
| `overlaps(values)` | `&&` | `overlap` | at least one of the values |
| `eq(vec)` | `=` | `exact` | exactly these, in this order |

The values are sent as one array parameter, on an array of numbers too:

```rust
{{#include ../../queries-project/src/lookups.rs:int-array}}
```

```sql
{{#include ../../queries-project/out/lookups-int-array.sql}}
```

On an array of choices, the values are the enum's choices, and a text
does not compile:

```rust
// book/queries-project/src/arrays.rs
{{#include ../../queries-project/src/arrays.rs:lookups}}
```

```sql
{{#include ../../queries-project/out/arrays-overlaps.sql}}
{{#include ../../queries-project/out/arrays-contains.sql}}
```

([A list of choices](../models/custom-types.md#a-list-of-choices).)

An empty array is an array like any other:

```rust
{{#include ../../queries-project/src/lookups.rs:empty-array}}
```

keeps `{{#include ../../queries-project/out/lookups-empty-array.txt}}`, Quimper. To search *inside* the elements (a
service whose name contains "bik"), turn the array into text with
`as_text()`, then use a text lookup:

```rust
{{#include ../../queries-project/src/lookups.rs:as-text}}
```

```sql
{{#include ../../queries-project/out/lookups-as-text.sql}}
```

keeps `{{#include ../../queries-project/out/lookups-as-text.txt}}`. A GIN index serves `contains` and `overlaps`:
`#[index(name = "…", sql = "USING gin (services)")]`.

## JSON

A `jsonb` column is a `Json<T>` ([JSON columns](../models/fields.md#json)):
its function gives `T`'s node, and each key of `T` is a method, of the
key's type. The sample has no such column; this model of the book's own
has one:

```rust
// book/queries-project/src/lab.rs
{{#include ../../queries-project/src/lab.rs:provider}}
```

```rust
{{#include ../../queries-project/src/lookups.rs:json-typed}}
```

```sql
{{#include ../../queries-project/out/lookups-json-number.sql}}
{{#include ../../queries-project/out/lookups-json-list.sql}}
{{#include ../../queries-project/out/lookups-json-overlaps.sql}}
{{#include ../../queries-project/out/lookups-json-map.sql}}
```

**A key holding a scalar** (a number, a text, a boolean, a date, a
moment, a decimal, a uuid, a typed key, a choice) is an expression of its
type: every comparison, ordering, aggregate, filter and selection works
on it. The cast is the type's: `CAST("stats" ->> 'billitems_6m' AS
bigint)`. A key that does not exist, or a storage's key compared with a
family's, does not compile. Deeper keys chain `->` and end with `->>`.

**The keys are literals** in the SQL, not parameters: the same
expression in an index and in a query is the same text, so an expression
index (`CREATE INDEX … ON t ((CAST(stats ->> 'billitems_6m' AS bigint)))`)
serves it. A map's key, given at run time, is a parameter.

| Node | Method | SQL | Django |
| --- | --- | --- | --- |
| any | `is_null()`, `is_not_null()` | `IS NULL` on the column; below it, the key missing or `null` | `isnull` |
| any | `value()` | `"stats" -> 'families'`, selected as a `Json<U>` | `stats__families` |
| any | `contains_json(json!(…))` | `"stats" @> $1`, at the root | `contains={…}` |
| scalar | `eq`, `gt`, `in_`… | `CAST("stats" ->> 'k' AS bigint) > $1` | `stats__k__gt=0` |
| list (`Vec<E>`) | `contains(items)` | `"stats" @> '{"storages_6m": [12]}'` | `stats__storages_6m__contains=[12]` |
| list | `overlaps(items)` | one containment per item, `OR`-ed; no item: false | `Q(…contains=[a]) \| Q(…contains=[b])` |
| list | `len()`, `is_empty()` | `jsonb_array_length(…)`, `= '[]'` | |
| list | `at(i)` | `E`'s node at `-> i` | `stats__storages_6m__0` |
| map (`BTreeMap<K, V>`) | `get(k)` | `V`'s node at `-> $1`, missing when the key is | `gammes__1G` |
| map | `has_key(k)`, `has_any_key(ks)`, `has_all_keys(ks)` | `?`, `?\|`, `?&` | `has_key`, `has_any_keys`, `has_keys` |
| map | `is_empty()`, `len()` | `= '{}'`, a count of `jsonb_object_keys` | |
| any JSON (`Json`) | `has_key`, `has_any_key`, `json_text(k)`, `path([…])`, `text()`, `contains(json!(…))` | as above, the keys parameters | |

**Containment is written at the column's root**: `stats @> {"a": {"b":
[12]}}`, not `stats -> 'a' -> 'b' @> [12]` (which Django writes). Both
mean the same when the keys hold objects (the type says they do), but
only the first is served by a GIN index on the column: `#[index(name =
"…", sql = "USING gin (stats jsonb_path_ops)")]`. The items are `E`s,
written by serde: a choice is its value, a date its ISO text.

**A `#[serde(default)]` key** of a number, a boolean, a text, a list or
a map is read as Rust reads it, `COALESCE(…, 0)`, never missing: a row
written before the key existed is ordered as `0`, not first. An
expression index must then be on the `COALESCE`. An `Option` key, or a
key under one, may be missing (`Typed<U, Null>`).

The whole column is written by `Update::set(Provider::stats(), Json(…))`
and `Insert::value`: they take the column's node as they take a path. A
key inside it is never set alone (`jsonb_set` is not offered yet).

Any JSON (`Json`, `serde_json::Value`) keeps its untyped methods: its
keys are named at run time, a cast of a key's text is the developer's
(`.text().cast::<i64>()`).

```rust
{{#include ../../queries-project/src/lookups.rs:json}}
```

```sql
{{#include ../../queries-project/out/lookups-json-key.sql}}
{{#include ../../queries-project/out/lookups-json-any.sql}}
{{#include ../../queries-project/out/lookups-json-text.sql}}
```

## Geography

The PostGIS columns ([`Point`](api:zeste::db::geo::Point), [`Polygon`](api:zeste::db::geo::Polygon)…) have their own conditions
(within a distance, contains a point, intersects): see
[Geography](../geography.md).

## Summary

| Column | Methods |
| --- | --- |
| text | `contains`, `startswith`, `endswith`, `iexact`, `icontains`, `istartswith`, `iendswith`, `like`, `ilike`, `similarity`, `word_similarity`, `similar_to` (feature `trigram`), `.upper()`, `.unaccent()`, and every comparison |
| array | `contains`, `overlaps`, `as_text()`, `eq` |
| JSON | a method per key (`Json<T>`); `contains`, `overlaps`, `len`, `at` on a list; `get`, `has_key` on a map; `has_key`, `json_text(k)`, `path`, `text` on any JSON |
| geography | see [Geography](../geography.md) |

Next: [Following relations](relations.md).
