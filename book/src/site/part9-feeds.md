# Part 9: Feeds and sitemaps

An API describes itself to other programs with its OpenAPI document. A
site tells other sites what it has with a **feed** (RSS, the new books)
and a **sitemap** (every page a search engine should know). Both want
absolute URLs: the site says its address.

```rust
// app/src/lib.rs
{{#include ../../site-project/steps/part9/app/src/lib.rs:site}}
```

```rust
// crates/catalog/catalog-pages/src/feeds.rs
{{#include ../../site-project/steps/part9/crates/catalog/catalog-pages/src/feeds.rs:feed}}
```

```rust
// crates/catalog/catalog-pages/src/lib.rs
{{#include ../../site-project/steps/part9/crates/catalog/catalog-pages/src/lib.rs:feeds}}
```

```text
{{#include ../../site-project/out/p9-feed.txt}}
```

```text
{{#include ../../site-project/out/p9-sitemap.txt}}
```

zeste writes the escaping, the dates (RFC 2822 in a feed, W3C in a
sitemap) and the content types. A site of more than 50,000 pages splits
its sitemap (`SitemapIndex`); a site in several languages lists each
page's other languages ([Feeds, sitemaps](../pages/assets.md#xml)).

Next: [the tests](part10-tests.md).
