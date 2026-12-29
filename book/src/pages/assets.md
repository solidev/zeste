# Feeds, sitemaps, redirects, assets

What a site needs beside its pages: an RSS feed and sitemaps for the
search engines, its old addresses kept alive, the front end's files.

## Feeds and sitemaps {#xml}

A page may answer XML: `Html::xml(text)` (`application/xml`). zeste
writes the two a site needs, their escaping and their dates right:

```rust
// crates/zeste/tests/pages.rs
async fn feed(page: PageCall<Lang>) -> Result<Html, PageError> {
    let link = page.absolute(&page.url("home", &[]));
    let item = Item {
        title: "Talc & mica".to_owned(),
        link: page.absolute(&page.url("article", &[("slug", &"talc")])),
        description: "<b>news</b>".to_owned(),
        published: "2026-12-08T21:10:00Z".parse().unwrap(),
    };
    Ok(Feed::new("News", &link, "The news").language(page.lang().code()).item(item).html())
}
```

- [`Feed`](api:zeste::pages::Feed): RSS 2.0, its channel and items
  (`pubDate` in RFC 2822), `application/rss+xml`.
- [`Sitemap`](api:zeste::pages::Sitemap): URLs with their `lastmod` and
  their other languages (`<xhtml:link rel="alternate" hreflang="es"
  href="…"/>`, what `PageCall::alternates` gives).
- [`SitemapIndex`](api:zeste::pages::SitemapIndex): a site of more than
  50,000 URLs (the protocol's limit) lists its sitemaps;
  `SitemapIndex::parts(count)` says how many, a page `sitemap/{n}`
  answers each.

A sitemap's and a feed's URLs are absolute:
`page.absolute(path)` puts the site's origin before a path
(`Pages::origin("https://www.example.org")`, else the request's `Host`).

## Redirects: old addresses {#redirects}

A site that changes keeps its old URLs alive: a section dropped answers
`410 Gone`, a slug changed `301` to the new one. The plugin
[`Redirects`](api:zeste::pages::Redirects) adds a table of zeste's,
`zeste_redirect` (its migration is zeste's, applied with the
application's):

| `id` | `target` | `status` | Answer |
| --- | --- | --- | --- |
| `/forum/topic/1` | `NULL` | | `410 Gone` |
| `/en/a/old` | `/en/a/new` | `301` | `301`, `Location: /en/a/new` |
| `/tmp` | `/a/x` | `302` | `302` |

```rust
zeste::Application::new(..).with(zeste::pages::Redirects::new())
```

The table is read **when a page would answer its 404**: no page serves
the path, or a page did not find what it shows (`PageError::NotFound`:
the old slug). A live page never pays for it. It is kept in memory and
read again after a minute (`Redirects::every(..)`); a row written is
followed within that time, in every process. The rows are the
application's to write (`RedirectRow`, a model).

## Assets: the front end's files {#assets}

[`Assets::folder(path, folder)`](api:zeste::pages::Assets) serves the
files of a folder: a Vite build's `dist/assets`, the islands of
JavaScript a page loads.

```rust
// crates/zeste/tests/pages.rs
.with(Assets::folder("/assets", folder.join("assets")))
.with(Assets::folder("/app", &folder).spa("index.html"))
```

- Each file has its type (by its extension), an `ETag`, and is **kept a
  year** by browsers (`public, max-age=31536000, immutable`): a build
  names its files by their content's hash. `.cache(seconds)` for files
  that are not.
- `If-None-Match` with its tag is a `304`.
- `.spa("index.html")`: a path under it that is no file answers that
  file, `no-cache`: a front-end router's pages (an Angular back-office).
  The bare path (`/app`) answers it too, and so does the file asked by
  its name (`/app/index.html`): it names the build's files, so it is
  never kept.
- At the site's root, `Assets::folder("/", "front/dist").spa("index.html")`
  serves the whole front end: `/`, its files, and its router's pages
  for every path no other route serves (`zeste routes` lists it as
  `/{*rest}`). Under actix-web, the routes an application gives
  `.actix(..)` are the exception: their scope matches every path, so
  the front end hides them; mount it under a path there.
- A `HEAD` is answered as the `GET`, without the body.
- A path that climbs out of the folder (`..`) is a 404.

### Built into the binary {#embedded}

With zeste's feature `embedded-assets`, the files are in the binary: one
file to deploy, nothing to copy beside it.

```rust
// crates/zeste/tests/assets_embedded.rs
{{#include ../../../crates/zeste/tests/assets_embedded.rs:embed}}
```

- `#[zeste::pages::embed("folder")]` reads the folder, from the crate's,
  when the code compiles (rust-embed's derive): a folder that does not
  exist does not compile. A **debug build reads it from the disk** at
  each request instead, so a CSS changed shows without a build; a
  release build holds the files.
- [`Assets::embedded::<Front>(path)`](api:zeste::pages::Assets::embedded)
  serves them as `Assets::folder` does: the same types, keeping, `304`,
  `HEAD` and `.spa(..)`; the `ETag` is the file's SHA-256, computed when
  it was built.
- The folder is the build's: build the front end first (`npm run build`
  before `cargo build --release`), or the binary holds the old files.

Reading Vite's manifest (`asset("islands/header.ts")` → its hashed
name) is the application's, or a small crate's, as django-vite is
Django's.

