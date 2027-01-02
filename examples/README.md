# The examples

Five small applications, each cut as zeste recommends (a file per model,
a folder per resource). `make test` builds and tests them (`make
test-examples` for them alone), each with the features it asks for. The
examples of zeste's API documentation are copied from them.

| | What it shows |
| --- | --- |
| [`hello`](hello/src/main.rs) | the least: a model, its migration, its resource, the command line |
| [`api`](api/src/lib.rs) | a railway's REST API: serializers, inputs, filters, ordering, pagination, permissions, actions, nested routes, exports, a server of its own |
| [`queries`](queries/src/lib.rs) | queries without an API: paths, conditions, aggregates, rows, windows, unions, CTEs, upserts, raw statements, full-text and vector search |
| [`site`](site/src/lib.rs) | a library's site in three languages: page sets, function pages, forms, translated fields, a table in a text, fragments, a feed, assets |
| [`services`](services/src/lib.rs) | a lab and zeste's plugins: accounts of its own, jobs, events, mail, storage, images, embeddings, behaviours, a cache, an audit log, metrics, health |

Read `hello` first. A larger application, a workspace of several crates,
is in [`sample/`](../sample).

## Running one

On an empty PostgreSQL database of its own (with the extensions `vector`
for `queries` and `services`, `unaccent` for the searches):

```bash
export DATABASE_URL=postgres://…/hello
cargo run -p hello -- migrate
cargo run -p hello -- serve      # http://127.0.0.1:8080
```

`cargo run -p <example> -- help` lists its commands. `api`, `queries` and
`site` have a `seed.sql`, which their tests load too.

After a change of a model, `cargo run -p <example> -- make` writes the
migration. After a change of `site`'s texts, `cargo run -p site --
messages -p site` updates its translations: without `-p site`, the command
updates those of every crate of this workspace.

The lines between `// ANCHOR: name` and `// ANCHOR_END: name` are copied
into the API documentation: after a change of one, `make docs-write`
([Working on zeste](../book/src/contributing.md)).
