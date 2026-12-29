# Cache

Some answers are expensive to build and change rarely: a list of 500
rows with their nested objects, a count over a large table. The `cache`
plugin keeps such answers and sends them again without reading the
database. In a real application, a list of 500 rows (594 KB) took
320 ms to read, and 1 ms to send from the cache.

The plugin has two parts:

- **a store, for your code**: you keep values in it and read them back,
  as with Django's `cache.get` and `cache.set`;
- **the answers of resources**: the lists and retrieves of the resources
  you name are kept, and made stale automatically when a table they read
  is written.

> **Coming from Django:** the store is Django's cache framework
> (`django.core.cache`), with a memory backend and a Redis backend. The
> answers of resources replace `cache_page` and the per-view cache, with
> one big difference: you do not have to invalidate anything by hand.
> zeste knows which tables an answer was read from, and it sees every
> write the application commits.

## Turning it on

Turn on the `cache` feature of `zeste` in your `Cargo.toml`, or
`cache-redis` for a cache in Redis (the plugin is the crate `zeste-cache`,
re-exported as `zeste::cache`):

```toml
zeste = { version = "…", features = ["cache-redis"] }
```

Then install the plugin in `app()`, and name the resources whose answers
it keeps:

```rust
// sample/src/lib.rs
.with(
    zeste::cache::Cache::from_env()
        .expect("ZESTE_CACHE_URL")
        .resource::<network_api::stations::StationResource>(std::time::Duration::from_secs(60)),
)
```

`Cache::from_env()` reads `ZESTE_CACHE_URL`:

- not set, empty, or `memory`: the cache is in the process's memory;
- `redis://host:port/db`: the cache is in Redis, shared by every process
  of the application. This needs the `cache-redis` feature.

Any other value is an error.

With this setting, the railway keeps its stations' answers for a minute:

```text
GET /stations
```

```text
HTTP/1.1 200 OK
etag: "3f2a…"
last-modified: Fri, 27 Nov 2026 10:00:00 GMT
cache-control: no-cache, must-revalidate
vary: Authorization, Cookie, Accept-Language
x-zeste-cache: miss
```

The first request reads the database (`x-zeste-cache: miss`). The next
one, by the same user, within the minute, is sent from the cache
(`x-zeste-cache: hit`) unless a station was written in between.

## Keeping values from your code {#a-store-for-code}

The plugin is a service, so code that runs in a request (an action, a
hook, a loader) finds it with `ctx.service`:

```rust
let cache = ctx.service::<zeste::cache::Cache>().unwrap();
let counts = cache
    .get_or_set("seat-counts", Duration::from_secs(600), async || count_seats(ctx).await)
    .await?;
```

`get_or_set` returns the value kept under `"seat-counts"` if there is
one. Otherwise it runs the function, keeps its result for 10 minutes,
and returns it. If the function fails, nothing is kept and the error is
returned. The value is kept as JSON, so its type must implement
`Serialize` and `Deserialize`.

The other methods are `get`, `set` and `remove` (for bytes), and their
JSON forms `get_json` and `set_json`.

**A cache never fails a request.** When the store fails (Redis is down,
for example), it answers as an empty store: `get` finds nothing, and
`set` keeps nothing. The failure is logged as a warning under the target
`zeste::cache`, and `/ready` reports it (see [Health](health.md)).

The store can be in the process's memory (`Cache::memory()`, up to
10,000 values), or in Redis (`Cache::redis(url)`). A store in memory is
right for one process and for tests. A store in Redis is shared by every
process of the application, so a value kept by one is found by the
others.

**The throttle counts in the same store.** When the application has the
cache plugin, the [throttle](throttling.md)'s counters and zeste-auth's
[limits on attempts](signing-in.md#limits) are kept in its store, under
its prefix: in Redis, every process shares them. They are the one part of
the store whose failure is said rather than read as empty: the throttle
lets the request through and logs a warning. A store of your own
([`Cache::with_store`](api:zeste::cache::Cache::with_store)) implements
[`Store::hit`](api:zeste::cache::Store::hit) and
[`Store::take_back`](api:zeste::cache::Store::take_back) for them.

## Keeping the answers of resources {#the-answers-of-resources}

The cache keeps the lists and the retrieves of the resources it is told
about, and the `cached` actions of those resources. It sends them again
without reading the database.

There are two ways to tell it about a resource. In the application, as
above, with `.resource::<R>(ttl)`. Or on the resource itself, with
`options(..)` (see [Plugins](plugins.md#options-on-a-resource)):

```rust
// sample/crates/fleet/fleet-api/src/trains/views.rs
#[resource(
    model = Train,
    path = "trains",
    // …
    options(cache_ttl = 30, cache_by = "mode")
)]
pub struct TrainResource;
```

`cache_ttl` is the time to live, in seconds. When the application and
the resource both say something, the application wins.

Only answers with status `200` are kept. An export (`?format=xlsx`,
`?format=csv`) is never kept.

### Who shares an entry

By default, **an entry is for the user who asked**, and for nobody else.
Two users never share an entry, and anonymous users share one.

The entry is also for the user's rights as they are now: whether they
are staff or superuser, and their groups. When these change (a user is
taken out of a group), the entries kept for the user are not used any
more, at once, though no table the answers read was written. What the
application adds to the identity (`data`) is not part of this: what it
changes shows only through the tables the answer read.

This is safe, but it means each user fills the cache for themselves.
Many answers are the same for many users, and a resource can say who
shares its entries, with `cache_by` on the resource or
`.resource_by::<R>(ttl, by)` in the application:

| `cache_by` | [`By::`](api:zeste::cache::By) | Shared by | For |
| --- | --- | --- | --- |
| `"user"` (the default) | `User` | nobody: the user and their rights | a basket, "my reservations", anything that says "my" |
| `"groups"` | `Groups` | the users with the same groups (and the same staff and superuser flags) | a list each role sees alike |
| `"mode"` | `Mode` | the users the same rule lets in (the *mode*, see [Permissions](permissions.md)) | the trains every signed-in user sees alike |
| `"everyone"` | `Everyone` | everyone, signed in or not | the countries, the units, a list of public pages |
| | `By::custom(\|ctx\| …)` | the users for whom the function gives the same text | the users of one structure, of one subscription |

```rust
// sample/crates/fleet/fleet-api/src/trains/views.rs
options(cache_ttl = 30, cache_by = "mode")
```

```rust
zeste::cache::Cache::memory()
    .resource_by::<CountryResource>(Duration::from_secs(3600), By::Everyone)
    .resource_by::<OfferResource>(Duration::from_secs(60), By::custom(|ctx| structure_of(ctx)))
```

A name `cache_by` does not know (`"group"`) is reported by `zeste check`.
A function is given in the application only: an option is a constant.

**The cache does not know what your code reads.** It cannot tell whether
a list is filtered by the user (each one sees their own reservations,
the objects granted to them). A shared key on an answer that depends on
the user sends one user's rows to another: choose it only when the
answer depends on nothing but what the key holds. When in doubt, keep
the default.

`zeste check` warns, without refusing, of a resource kept by `groups`,
`mode`, `everyone` or a function of yours whose objects have
[grants](permissions-objects.md) (a `grants(..)` model names them): such
a list usually depends on its reader.

```text
warning: /tariffs: its answers are kept by groups, but its objects are granted per user (`grants(..)`): is the answer the same for every user who shares it?
```

When it is (the list is filtered by a group's grants only, and kept by
groups), say so, and the warning goes:

```rust
#[resource(options(cache_ttl = 60, cache_by = "groups", cache_by_checked = true))]
```

or, in the application, `Cache::config::<R>(Config { ttl, by:
By::Groups, checked: true })`.

**The rule is asked first.** Whatever `cache_by` says, a shared entry is
never sent to a user the resource's rule refuses: the anonymous get
their 401 from `/trains`, kept `everyone` or not. With `everyone`, the
answer must be the same in every mode: a rule that gives the staff more
rows than the others wants `mode`.

A [nested form](nested-routes.md) kept by `groups` or `mode` is kept per
user: its parents are read through their own rules, which the
resource's say nothing of. When the parents' rules give every member of
a group (or every user of a mode) the same parents, say so with
`cache_by_checked = true`: the form is then shared as `cache_by` says.

### What makes an entry stale

**A write to a table the answer was read from** makes the entry stale.
The tables an answer reads are the resource's model's table, and those
of the outputs it nests: the [`Serializer`](api:derive@zeste::Serializer) derive lists them
(`Serializer::tables`).

The cache learns of writes through its statement observer (see
[Plugins](plugins.md#beside-every-statement)). So it sees every write
the application commits, whoever wrote it: the resource itself, another
resource, a hook, a job of the process. A write that is rolled back
changes nothing.

The answer to a write is sent only once the entries it made stale are
stale. So the client's next read gets the new rows, never the old ones.

The tables an answer read are the model's, the nested outputs', and those
the selected fields read besides: an annotation's relations
(`Station::departures().count()` reads the journeys), found from its
expression, and what a `#[computed]` field says with `reads(..)`
([Serializers](serializers.md)). An answer that selected a field whose
tables cannot be told (a `#[computed]` without `reads(..)`, an annotation
that uses `ctx` without it) is not kept: it is made again each time,
rather than kept stale.

**How it works.** Each table has a *generation* in the store: a counter,
raised on each write to the table. The key of an entry holds the
generations of the tables it read. When a write raises a generation, the
key that an answer would now have is a new one, so every entry that read
the table becomes unreachable, in every process that shares the store.
The cache does not have to search for the old entries: they simply
expire.

The same generations tell zeste-auth's kept identities, in every process,
that a user's row or groups changed ([Keeping the identity](signing-in.md#keeping-the-identity)).

### What the cache cannot see

The cache does not see a write made by another program, or by SQL that
zeste did not run. The time to live bounds how long such an answer stays
stale. You can also tell the cache yourself:

- `cache.clear_table(database, table)` says that a table changed, as a
  write would;
- `cache.clear()`, or the command `cache-clear`, makes every answer
  stale.

```text
$ cargo run -p sample -- cache-clear
The cache's answers are stale.
```

Code that writes a table with hand-written SQL can also call
`db.wrote("table")`: the observers, the cache among them, are then told
on commit as for any other write.

### Replicas

When the application reads on replicas (see
[Databases](databases.md)), an answer read on a replica just after a
write to one of its tables may be old: the replica may not have the
write yet. If the cache kept that answer, it would put the old rows back
for everyone. So an answer read on a replica within 5 seconds of a write
to one of its tables is sent, but not kept. Change the delay with
`Cache::replica_lag(duration)`.

### The key of an entry

The key of an entry is made of:

- the resource, and the operation (a list and an action of the same path
  have different keys);
- the object, for a retrieve;
- the query parameters, in a fixed order: `?page=1&ordering=name` and
  `?ordering=name&page=1` share one entry;
- who asks, as `cache_by` says: the user and their rights (staff,
  superuser, groups), their groups, their rule, nobody, or the text of
  your function;
- the request's languages (`ctx.langs()`: `?lang=`, the user's,
  `Accept-Language`, once the application says
  [its languages](models/translated-fields.md#api)), which a translated field is
  read along ([`i18n = one`](models/i18n.md)) and an ordering by a
  translated name uses;
- the generations of the tables it read.

A [nested form](nested-routes.md) of a resource (`/stations/{station}/notes`)
is kept as the resource is (a resource given to the cache by its type
gives its forms too), its path and its parents' keys in the key. Its
answers read its parents' tables besides: a write to the resource, or to
a parent, makes every form's answers stale.

### Actions

A GET action that says `cached` (`#[action(GET, cached)]`, see
[Actions](actions.md#kept-by-the-cache)) is kept as a list is, under its
own name: the `get_flags` action of the [`Flags`](behaviours.md)
behaviour, for example. No other action is ever kept. An action that
reads other tables than its resource's names their models,
`cached(Journey, Reservation)`, and a write to one of them makes its
answer stale. A [view's](views.md) `cached` action has no resource's
tables: it names every model it reads, or it does not compile. A view
is given to the cache as a resource is, `.resource::<Dashboard>(ttl)`,
or says it with `#[view(options(cache_ttl = 60))]`.

## Asking for a fresh answer {#a-fresh-answer}

A client sometimes wants an answer read from the database, not the
cache's. A request asks for it in one of two ways:

- the header `Cache-Control: no-cache` (or `Pragma: no-cache`), which a
  browser sends on a hard reload;
- the parameter `no_cache`, or `nocache`, with any value
  (`?no_cache=1`). This is easier to add to a link, or to a client's
  parameters, than a header.

```text
GET /stations?no_cache=1
```

The answer read takes the old one's place in the cache, so the next
request gets it from the cache: the first answer says
`x-zeste-cache: refresh`, and the next one `hit`.

The parameter is not part of the key. No filter may use the name
`no_cache` or `nocache`: the [`FilterSet`](api:derive@zeste::FilterSet) derive refuses it with a
compile error. Asking for a fresh answer needs no permission: without a
cache, every request reads the database anyway.

The OpenAPI document lists `no_cache` on every read the cache may keep.

## Sending a 304 when nothing changed {#etag-and-304}

A kept answer carries these headers:

- `ETag`: a hash of the body;
- `Last-Modified`: when the answer was read;
- `Cache-Control: no-cache, must-revalidate`: the client must ask again
  each time, but may send what it has;
- `Vary: Authorization, Cookie, Accept-Language`: the answer depends on
  who asks (a token or a session's cookie) and in which language
  (`Accept-Language` with the feature `i18n` only);
- `x-zeste-cache`: `hit`, `miss` or `refresh`.

A client that sends the `ETag` back, in `If-None-Match`, gets a `304 Not
Modified` with no body when the answer has not changed:

```text
GET /stations
If-None-Match: "3f2a…"
```

```text
HTTP/1.1 304 Not Modified
```

So a front end can ask every time, and is answered at once when nothing
changed. Browsers do this by themselves.

### `ETag` without a cache

[`zeste::cache::ETags`] is a second, smaller plugin. It gives every list,
every retrieve and every `cached` action an `ETag`, `Cache-Control` and
`Vary`, and answers `304` to a client that sends the `ETag` back. It
keeps nothing: the transfer is spared, not the work, since the answer is
still built to compute its hash. It sends no `Last-Modified` and no
`x-zeste-cache`.

```rust
.with(zeste::cache::ETags)
```

## Pages {#pages}

A [page](pages/cache.md) that says `cached(ttl)` is kept in the same
store, by its path and its parameters, stale on a write to the tables it
`reads(..)`: the same generations as the resources' answers.
[`Cache::stamp(tables)`](api:zeste::cache::Cache::stamp) gives a key's
part that changes with them, for anything else kept from those tables.

## Where to put the cache among the plugins

The plugins' hooks run in the order the plugins were given, the first
outermost (see [Plugins](plugins.md#around-every-call)). When the cache
answers from its store, the hooks given after it do not run for that
call. Give the plugins that must see every call, such as the
[metrics](metrics.md) and the [audit log](audit.md), before the cache.

## Reference

| Variable | Meaning | Default |
| --- | --- | --- |
| `ZESTE_CACHE_URL` | `memory`, or `redis://host:port/db` (needs `cache-redis`) | memory |

| `Cache::` | Meaning |
| --- | --- |
| [`from_env()`](api:zeste::cache::Cache::from_env) | memory, or Redis, as `ZESTE_CACHE_URL` says |
| [`memory()`](api:zeste::cache::Cache::memory) | in the process's memory, up to 10,000 values |
| [`redis(url)`](api:zeste::cache::Cache::redis) | in Redis (feature `cache-redis`) |
| [`with_store(store)`](api:zeste::cache::Cache::with_store) | in a store of your own: a type that implements [`zeste::cache::Store`] |
| [`.resource::<R>(ttl)`](api:zeste::cache::Cache::resource) | keeps the answers of `R` for `ttl`, per user |
| [`.resource_by::<R>(ttl, by)`](api:zeste::cache::Cache::resource_by) | keeps the answers of `R` for `ttl`, shared as [`By`](api:zeste::cache::By) says |
| [`.config::<R>(Config { ttl, by })`](api:zeste::cache::Cache::config) | the same, as a value |
| [`.prefix(prefix)`](api:zeste::cache::Cache::prefix) | the keys of the store start with `prefix` (`zeste:` by default): for several applications in one Redis |
| [`.replica_lag(duration)`](api:zeste::cache::Cache::replica_lag) | how late a replica can be (5 s by default) |

| Method | Meaning |
| --- | --- |
| [`get(key)`](api:zeste::cache::Cache::get), [`set(key, bytes, ttl)`](api:zeste::cache::Cache::set), [`remove(key)`](api:zeste::cache::Cache::remove) | a value of the application's |
| [`get_json(key)`](api:zeste::cache::Cache::get_json), [`set_json(key, &value, ttl)`](api:zeste::cache::Cache::set_json) | the same, as JSON |
| [`get_or_set(key, ttl, f)`](api:zeste::cache::Cache::get_or_set) | the value of `key`, or the one `f` makes, kept for `ttl` |
| [`clear_table(database, table)`](api:zeste::cache::Cache::clear_table) | makes the answers that read `table` stale |
| [`touch(tag)`](api:zeste::cache::Cache::touch) | makes the [fragments](pages/cache.md#fragments) kept with `tag` stale, and those that hold them |
| [`clear()`](api:zeste::cache::Cache::clear) | makes every kept answer stale |

| Resource option | Meaning |
| --- | --- |
| `cache_ttl = 60` | keeps the answers for 60 seconds |
| `cache_by = "groups"` | who shares an entry: `user` (the default), `groups`, `mode`, `everyone` |
| `cache_by_checked = true` | a shared answer checked to be the same for all who share it: `zeste check` does not warn of its objects' grants |

| Command | Meaning |
| --- | --- |
| `cache-clear` | makes every answer the cache keeps stale |

| Header sent | Values |
| --- | --- |
| `x-zeste-cache` | `hit`, `miss`, `refresh` |

The parameters that ask for a fresh answer are the constant
[`zeste::cache::FRESH_PARAMS`]: `no_cache` and `nocache`.
