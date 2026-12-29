# Part 8: A page kept

The home page is the same for every reader: it can be kept. It is a
page of its own, a function, now showing what is new:

```rust
// crates/catalog/catalog-pages/src/home.rs
{{#include ../../site-project/steps/part8/crates/catalog/catalog-pages/src/home.rs:home}}
```

```rust
// crates/catalog/catalog-pages/src/lib.rs
{{#include ../../site-project/steps/part8/crates/catalog/catalog-pages/src/lib.rs:home}}
```

`cached(ttl)` says that a CDN may keep it a minute (`s-maxage`), that a
browser asks again, and gives it an `ETag`:

```text
{{#include ../../site-project/out/p8-home.txt}}
```

A browser that asks again with the `ETag` gets a `304`, no body:

```text
{{#include ../../site-project/out/p8-home-again.txt}}
```

With zeste's [cache plugin](../cache.md), the page is also kept in its
store, and a write to a table it read (`catalog_book`, found by itself)
makes it stale at once. A page of its reader's is never kept
(`personal()`, as `/account`); its heavy common parts can be, as
fragments ([Kept pages and fragments](../pages/cache.md)).

Next: [feeds and sitemaps](part9-feeds.md).
