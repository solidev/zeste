# Kept pages and fragments

A public page is the same for every reader: zeste keeps it, a CDN keeps
it, a browser asks again and gets a `304`. A page of its reader's keeps
its heavy common parts, **fragments**, on their own. Both find by
themselves what makes them stale: the tables their statements read.

| The page | Say | Sent | Kept by zeste's cache |
| --- | --- | --- | --- |
| public, the same for everyone (a product, an article) | `.cached(ttl)` | `public, max-age=0, s-maxage=ttl`: a CDN keeps it | yes, one copy |
| the same for users of one group, or per user | `.cached(ttl).by(By::Groups)`, `By::User` | `private, no-cache` | yes, a copy per group, per user |
| its reader's (an account, a basket) | `.personal()` | `private, no-store` | no; its common parts as [fragments](#fragments) |
| nothing said | | `no-cache` | no |

Kept or not, a page is written by its handler: the cache is a plugin
([Cache](../cache.md)), and a site works without it (`cached` then only
says what a CDN may keep, and the `ETag`).

## A kept page {#kept}

```rust
// crates/zeste/tests/pages.rs
Page::get("items")
    .every_path("items")
    .cached(Duration::from_secs(600))
    .to(items)
```

- **`cached(ttl)`**: the answer says `Cache-Control: public, max-age=0,
  s-maxage=600, stale-while-revalidate=600` (a CDN keeps it ten minutes,
  a browser asks again) and an `ETag`; a browser that sends it back
  (`If-None-Match`) gets a `304`.
- **With the [cache plugin](../cache.md)**, the HTML is kept in its store
  (memory, or Redis shared by the processes), `x-zeste-cache: hit` or
  `miss`. The key is the path (its language with it), the query's
  parameters but those of tracking (`utm_*`, `fbclid`, `gclid`,
  `msclkid`, `mc_cid`, `mc_eid`), and who shares it. **The tables the
  page read are found by themselves**: the statements its handler runs
  are recorded ([`zeste::db::record`](api:zeste::db::record)) and kept
  with the page, and a committed write to one, through zeste, makes the
  page stale in every process. `.reads(&[..])` adds a table no statement
  names. Only a 200 is kept; requests that miss it at once make it
  once.
- **`by(..)`**: who shares a kept page ([`By`](api:zeste::cache::By),
  as a resource's [`cache_by`](../cache.md#who-shares-an-entry)): everyone
  by default; `By::User` (each user their own, the anonymous one),
  `By::Groups` (the users with the same groups), or a key of your own
  (`By::custom(|ctx| …)`). Such a page is kept in the cache's store only,
  and sent `Cache-Control: private, no-cache`: no CDN keeps it, a browser
  asks again and gets a `304`. `By::Mode` is a resource's: `zeste check`
  refuses it on a page.
- **`personal()`**: the page is its reader's (an account, a basket):
  `Cache-Control: private, no-store`, never kept.

**The cache does not know what your page shows.** The handler of a kept
page sees the user, whatever `by` says. A page kept for everyone that
says "Hello Jean" says it to everyone after Jean. A page that shows its
reader is `by(By::User)`, `personal()`, or keeps its common parts only
([fragments](#fragments)).

```rust
// crates/zeste/tests/pages.rs
Page::get("hello")
    .every_path("hello")
    .cached(Duration::from_secs(600))
    .by(zeste::cache::By::User)
    .to(hello)
```

A CDN's copy lives its `s-maxage`: zeste does not purge it (it does not
know which URLs read a table). `page.query("page")` reads a parameter of
the query; a kept page's key holds it.

## Fragments: a piece kept on its own {#fragments}

A page of its reader's (an account, a basket) often has heavy parts the
same for all: a menu of the categories, a footer of counts. Django keeps
them with `{% cache %}` in the template. An askama template is compiled
and synchronous: it cannot read the database nor the cache. So the piece
is made in the page's handler, before the template, by its own small
template, and given to the page's template as a
[`Fragment`](api:zeste::pages::Fragment):

```rust
// crates/zeste/tests/pages.rs
async fn menu(page: &PageCall<Lang>) -> Result<Fragment, PageError> {
    page.fragment("menu", Duration::from_secs(600))
        .everywhere()
        .html(async || {
            let query = Query::<Item>::new().order_by([Item::id().asc()]);
            let items = page.ctx.db.all(&query).await?;
            let names = items.into_iter().map(|i| i.name).collect();
            Ok(Menu { names })
        })
        .await
}

async fn account(page: PageCall<Lang>) -> Result<Html, PageError> {
    let menu = menu(&page).await?;
    // …
    Html::of(Account { menu, who })
}
```

```html
<nav>{{ menu }}</nav><p>{{ who }}</p>
```

- A `Fragment` is HTML its own template escaped: the page's template
  writes it as it is (askama's `HtmlSafe`), not escaped again.
- **The closure runs only when the piece is not kept**, as Django's
  block: what it loads is loaded on a miss only.
- **What makes it stale is found by itself.** The statements the closure
  runs are recorded ([`zeste::db::record`](api:zeste::db::record)), with
  whatever `Db` it uses: the tables they read are kept with the piece,
  and a committed write to one makes it stale. `.reads(&[..])` adds a
  table no statement names. A statement run by a task the closure
  spawns is not recorded.
- **A tag** for what no table tells (a file, another service, a write zeste
  does not see): `.tag(format!("producer:{id}"))` on the piece, and
  [`cache.touch("producer:12")`](api:zeste::cache::Cache::touch) where it
  changes makes it stale, and the pieces that hold it. (The counterpart of a
  `cache.delete("producers")` written by hand in a Django signal.)
- **A piece inside another** tells the outer one what it read, made or
  kept: a write to the menu's table makes stale the frame that holds the
  menu, though the frame read nothing itself. (Django's outer block keeps
  the old inner one.)
- **Its key**: its name, the page's language, **the page's name and
  segments**, who shares it, and what `.key(..)` adds. A piece is its
  page's by default: an ingredient's "related" block is not another
  ingredient's. `.everywhere()` shares it with every page (a menu, a
  footer).
- **`.by(..)`**: everyone by default; `By::Groups` for a menu by role,
  `By::User` for a piece that names its reader. As for a page, the cache
  does not know what the piece shows: keep what is the reader's (their
  name, a form's token) out of a shared piece, in the page's template
  around it.
- **Made once for requests at once**: when many requests miss the same
  piece together, the first makes it and the others wait, then read it
  ([`Cache::one_at_once`](api:zeste::cache::Cache::one_at_once), in a
  process; each process sharing a Redis makes it once).
- Independent pieces can be made together:
  `let (menu, news) = tokio::join!(menu(&page), news(&page));`.
- Without the [cache plugin](../cache.md), the piece is made each time: a
  site works with or without it.

