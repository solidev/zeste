# Vector search

zeste reads and writes pgvector's columns, orders and filters rows by
their distance to a vector, declares the indexes that make that fast,
and answers "the rows closest to this one" in an API, through the same
rights as the list. This is what pgvector-python's `pgvector.django`
does for a Django application (`VectorField`, `CosineDistance`,
`HnswIndex`), with the indexes checked when the code compiles.

The vectors themselves are made by an embedding model: zeste's feature
`embed` fills a model's vector columns from its texts, and searches a
text by meaning ([Embeddings](#embeddings)).

## Setting up

Turn on zeste's feature `vector`, and declare pgvector's extension in the
domain whose models have vector columns; its migrations create it:

```toml
zeste = { version = "…", features = ["vector"] }
```

```rust
// sample/crates/network/network-models/src/lib.rs
zeste::migrations::domain!("network", schema())
    .extension("postgis")
    .extension("unaccent")
    .extension("pg_trgm")
    .extension("vector")
```

With the feature and without the extension, `zeste check` fails: "zeste's
feature `vector` uses pgvector's extension `vector`, which no domain
declares". Without the feature, the distances, the indexes and the
scans below do not compile, and say which feature to turn on. The types
read and write either way.

## The columns {#the-columns}

| Rust | PostgreSQL | Django |
| --- | --- | --- |
| [`zeste::db::types::Vector`] | `vector(n)`, or `vector` without a dimension | `VectorField` |
| [`zeste::db::types::HalfVec`] | `halfvec(n)`, or `halfvec` | `HalfVectorField` |

Both hold `Vec<f32>`. A `halfvec` takes half the room on disk and in its
indexes (up to 4,000 dimensions indexed, against 2,000), each value
rounded to two bytes when written: the usual choice for embeddings.

```rust
// crates/zeste/tests/vectors.rs
pub struct Chunk {
    pub id: i64,
    pub label: String,
    #[column(sql = "vector(3)")]
    pub embedding: Option<Vector>,
    #[column(sql = "halfvec(3)")]
    pub half: Option<HalfVec>,
    /// A vector of any dimension, and the model that made it.
    #[column(sql = "vector")]
    pub free: Option<Vector>,
    pub model: String,
}
```

The dimension belongs to the column, not to the Rust type: changing the
embedding model is a migration (and embedding every row again), not a
new type through the code. Two forms:

- **a column of one dimension** (`vector(1024)`): the simplest, and the
  default;
- **a column without one** (`vector`), beside the name of the model that
  made each vector, with one index per model: two models live side by
  side while the rows are embedded again ([below](#without-a-dimension)).

## Distances {#distances}

| Method | SQL | Django |
| --- | --- | --- |
| `.cosine_distance(v)` | `<=>`: 0 for the same direction, 2 for the opposite | `CosineDistance` |
| `.l2_distance(v)` | `<->`: Euclidean | `L2Distance` |
| `.max_inner_product(v)` | `<#>`: the inner product, negated | `MaxInnerProduct` |
| `.l1_distance(v)` | `<+>`: the sum of the differences | `L1Distance` |

Each is a typed expression, a `double precision`, to order by, filter
on, or select. `v` is a vector of the column's type (`&q` keeps it for
the next search), or another column:

```rust
// crates/zeste/tests/vectors.rs
let q = Vector(vec![2.0, 0.1, 0.0]);
// The closest first; a row without a vector last.
Query::<Chunk>::new()
    .order_by([Chunk::embedding().cosine_distance(&q).asc()])
    .limit(4);
// Close enough.
Query::<Chunk>::new().filter(Chunk::embedding().cosine_distance(q).lt(0.5));
```

The distance is written as pgvector's operator, not a function, so an
index serves an `order_by` on it with a `limit`. `max_inner_product`
orders the largest product first in `asc()`: for normalized vectors,
the fastest of the four, and the same order as the cosine.

A distance is only an expression: the rows it orders are those of the
query it is put in. A search a user runs starts from the rows that user
may see: a resource's [mode](permissions.md#modes),
`M::granted(user, level)` ([per object](permissions-objects.md)).

## Indexes {#indexes}

Without an index, a search computes the distance to every row. pgvector
has two kinds, declared on the model like the others
([Constraints](models/constraints.md)):

```rust
// crates/zeste/tests/vectors.rs
#[index(hnsw(embedding, cosine), m = 16, ef_construction = 64)]
#[index(ivfflat(half, l2), lists = 2)]
#[index(hnsw(free, cosine), dimensions = 3, where = "model = 'small'", name = "vec_chunk_free_small")]
pub struct Chunk { /* … */ }
```

| | HNSW | IVFFlat |
| --- | --- | --- |
| Declared | `hnsw(column, distance)` | `ivfflat(column, distance)` |
| Distances | `l2`, `cosine`, `inner_product`, `l1` | `l2`, `cosine`, `inner_product` |
| Parameters | `m` (16), `ef_construction` (64) | `lists`: about rows / 1000, or √rows past a million |
| Built | slower, on an empty table as well | from the rows present: build it once the table is filled |
| Django | `HnswIndex` | `IvfflatIndex` |

An index serves one distance: order by the one it is built for. zeste
writes its SQL, its operator class from the column's type
(`halfvec_cosine_ops`), and names it `<table>_<column>_<method>_idx`
unless `name` says otherwise; `zeste make` writes the migration, `zeste
dbcheck` finds it by its name. An index on a column that is not a
vector, an IVFFlat index for `l1`, `lists` on an HNSW index: each is a
compile error.

### A column without a dimension {#without-a-dimension}

An index needs a dimension. On a column without one, it is built on the
column cast to it, `dimensions = n`, and kept to the rows of that size
with `where`: one index per embedding model. A search uses the same
expression, `.with_dimensions(n)`, and the same condition, for the index
to serve it:

```rust
// crates/zeste/tests/vectors.rs
Query::<Chunk>::new()
    .filter(Chunk::model().eq("small"))
    .order_by([Chunk::free().with_dimensions(3).cosine_distance(east()).asc()])
    .limit(2);
```

## Scanning an index {#scan}

An index finds the nearest rows first, and the query's filters run on
what it found. A filter that keeps few rows (a user's rights, a project)
leaves a short answer: the index stopped before reaching them.
`.vector_scan(..)` sets pgvector's settings for one read (`SET LOCAL`,
in its transaction; zeste opens one when the read is in none):

```rust
// crates/zeste/tests/vectors.rs
Query::<Chunk>::new()
    .filter(Chunk::label().eq("west"))
    .order_by([Chunk::embedding().cosine_distance(east()).asc()])
    .limit(1)
    .vector_scan(VectorScan::hnsw().ef_search(1).iterative(Iterative::Strict));
```

| HNSW (`VectorScan::hnsw()`) | IVFFlat (`VectorScan::ivfflat()`) |
| --- | --- |
| `.ef_search(n)`: candidates kept (40); more finds more, slower | `.probes(n)`: lists searched (1); about √lists |
| `.iterative(Iterative::Strict \| Relaxed)`: goes on until the `limit` is reached | `.iterative()`: the same (relaxed order only) |
| `.max_scan_tuples(n)`: an iterative scan's bound (20,000) | `.max_probes(n)` |

In the test above, a scan of one candidate finds nothing (east is the
nearest, and filtered out); the iterative one goes on to west.

## The closest rows, in an API {#similar}

`similar(..)` on a resource adds `GET /<path>/{id}/similar`:

```rust
// crates/zeste/tests/vectors.rs
#[derive(zeste::Resource)]
#[resource(model = Chunk, path = "chunks", out = ChunkOut,
           query = Query::new().filter(Chunk::label().ne("north-east")),
           similar(embedding, cosine, max_rows = 10))]
#[rule(anyone)]
#[search(Chunk::label())]
#[ordering(by(id), default("id"))]
pub struct ChunkResource;
```

```text
GET /chunks/1/similar
```

```json
[{"id": 3, "label": "north", "distance": 1.0}, {"id": 4, "label": "west", "distance": 2.0}]
```

It is never a search of the whole table:

- the object is read as `GET /chunks/1` reads it, in the user's mode: a
  row the user cannot see is a 404, and its vector cannot be probed;
- the candidates are the rows the list shows this user, its filters and
  search applied: `?search=west`, or `/producers/12/similar?department=78`
  for the producers close to this one in that department;
- the object itself and the rows without a vector are left out; the
  scan is iterative, so a narrow filter still fills the answer;
- each row is sent as the list sends it, with its `distance`;
  `?max_distance=0.4` keeps the closer ones; at most `max_rows` (20).

The action is named `similar` in the rules (`#[rule(anyone,
actions(list, retrieve, similar))]`) and described in the OpenAPI
document. A resource that shows every row to whoever may list it (no
`mode`, no `query`) says so, `similar(embedding, cosine, public)`, or
does not compile. Similar rows of another resource (the external
articles close to an article) are an [action](actions.md) of your own,
built on [`list_query`](actions.md#an-action-over-the-list).

## Embeddings {#embeddings}

With zeste's feature `embed` (and `embed-openai` for a server), zeste makes
the vectors: from each row's text, through an embedding model, into the
model's vector columns, and again when the text changes.

```toml
zeste = { version = "…", features = ["embed-openai"] }
```

```rust
zeste::Application::new("Catalog", env!("CARGO_PKG_VERSION"))
    // …
    .with(zeste::embed::Embeddings::from_env()?.filling::<Article>().filling::<External>())
```

| Variable | |
| --- | --- |
| `ZESTE_EMBED_URL` | `openai://api.openai.com/v1?model=text-embedding-3-small&dimensions=1536`, `openai+http://localhost:8080/v1?model=bge-m3&dimensions=1024` (Hugging Face's TEI, Ollama, vLLM, Mistral, Scaleway: any server of OpenAI's `/v1/embeddings`), `fake:?dimensions=8` for tests; `&batch=32` |
| `ZESTE_EMBED_KEY` | the server's key |

The model and its dimension are settings, never defaults: a vector made
by no model is no vector. A model of your own (a local one) is an
[`Embedder`](api:zeste::embed::Embedder): `Embeddings::new(MyModel)`.
[`Fake`](api:zeste::embed::Fake) makes a vector from a text's words,
without a model: texts that share words are close, enough for a test.

### What a vector is made from

The text of a row is a function of a [`Row`](queries/rows.md) of the
model: it reads what the text is made of, a related table's column too,
and [`EmbedText`](api:zeste::embed::EmbedText) says the text:

```rust
// crates/zeste/tests/embed_fill.rs
/// The label and the family's name.
#[derive(Debug, Row)]
#[row(of = Article)]
pub struct RichText {
    pub id: i64,
    pub label: String,
    #[row(from = family.name)]
    pub family: String,
}

impl EmbedText for RichText {
    type Model = Article;
    fn key(&self) -> Value {
        self.id.into()
    }
    fn text(&self) -> String {
        format!("{} {}", self.label, self.family)
    }
}
```

### In the row, or in a table of vectors

A model says where its vectors go with `#[embed(..)]`, one per vector:

```rust
// crates/zeste/tests/embed_fill.rs
#[embed(text = ArticleText, into = embedding, model = embedding_model, stored_text = embedded_text)]
#[embed(into = Embedding, by = article_id, kind = Kind::Rich, text = RichText)]
pub struct Article { /* … */ }

#[embed(into = Embedding, by = external_id, kind = Kind::Libelle, text = ExternalText)]
pub struct External { /* … */ }

/// The vectors of both, by kind.
#[embeddings(kind = kind, vector = embedding, model = embedding_model, text = full_libelle)]
pub struct Embedding {
    pub id: i64,
    #[fk(Article)]
    pub article_id: Option<i64>,
    #[fk(External)]
    pub external_id: Option<i64>,
    #[column(max_length = 10)]
    pub kind: Kind,
    pub full_libelle: String,
    #[column(sql = "vector(32)")]
    pub embedding: Option<Vector>,
    pub embedding_model: Option<String>,
}
```

- **In the row**: `into` is a vector column of the model; `model` and
  `stored_text` name the columns that keep the embedding model's name
  and the text the vector was made from (both optional).
- **In a side table**: `into` is a model of vectors, `by` its column
  holding this row's key, `kind` which of the row's vectors it is. One
  table holds the vectors of several models and several kinds per row:
  an article's label, its label with its family and origin, an external
  article's label, all comparable as long as the kind and the embedding
  model are the same. Its `#[embeddings(..)]` names its columns.

A column that is not a vector, an `#[embed]` without its text, a side
table given `model`: each is a compile error.

### Filling

```text
cargo run -- embed            # every vector missing, made from another text, or by another model
cargo run -- embed --force    # every one
cargo run -- embed emb_article.embedding
```

The rows are read in chunks of their key; a row is embedded again when
its vector is missing, its text is not the one stored (a related name
changed too), or another model made it: after a change of model, one
`embed` makes every vector again. With the feature `jobs`, the job
`zeste.embed` ([`FillVectors`](api:zeste::embed::FillVectors)) does the
same, scheduled or queued after a write. It runs one at a time, and a
fill queued while the same fill waits is absorbed by it
([Jobs](jobs.md#dedupe)): a write repeated queues one fill, and pays
the embeddings once.

### Searching by meaning {#semantic}

`semantic(..)` on a resource adds `GET /<path>/semantic?q=…`: the text
made into a vector by the application's embedder, then the rows the list
shows this user, closest first, each with its `distance`, exactly as
[`similar`](#similar) answers (its rights, filters, `max_distance`,
`max_rows`, `public`):

```rust
// crates/zeste/tests/embed_fill.rs
#[resource(model = Article, path = "articles", out = ArticleOut,
           query = Query::new().filter(Article::id().ne(2)),
           semantic(embedding, cosine, max_rows = 5))]
```

```text
GET /articles/semantic?q=pomme%20gala
```

`zeste check` fails when a resource has `semantic` and the application
no embedder.

### Words and meaning together {#hybrid}

A full-text search finds the exact words (a code, a name), a vector
search the meaning (a synonym, a paraphrase). To answer both, run both,
then fuse their orders with [`zeste::query::rrf::fuse`](api:zeste::query::rrf::fuse):
a row scores `1 / (60 + rank)` in each list it is in, so one near the
top of both comes first, and a text rank is never compared with a
distance.

```rust
let words: Vec<i64> = /* the ids of a full-text search, best first */;
let meaning: Vec<i64> = /* those of a vector search */;
let fused = zeste::query::rrf::fuse([&words[..], &meaning[..]], 60.0);
```

## Not available {#not-available}

- `sparsevec` and binary vectors (`bit`, `hamming_distance`).
- Similar rows of another resource (the external articles close to an
  article): an [action](actions.md) of your own.
- A list's search mode by meaning and hybrid ranking in one SQL
  statement: `semantic` is an action of its own, the fusion done in Rust.
