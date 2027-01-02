# Introduction

**zeste** is a framework for writing REST APIs on PostgreSQL, in Rust.
It is written for people who know Django and Django REST framework, and
who want to find the same ideas in Rust: models, a query layer,
migrations, serializers, filters, permissions, viewsets.

Here is a complete endpoint, a list of trains that anyone signed in can
read, that the staff can change, searchable and sortable:

```rust
#[derive(Resource)]
#[resource(model = Train, path = "trains", out = TrainOut, filters = TrainFilters, input = TrainIn, delete)]
#[rule(staff)]
#[rule(authenticated, actions(list, retrieve))]
#[search(Train::name(), unaccent)]
#[ordering(by(id, number, name), default("number"))]
pub struct TrainResource;
```

If you know DRF, you can probably read it already: a `ModelViewSet` with
its serializer, its filterset, its permissions, its `search_fields` and
its `ordering_fields`.

## Not a port

zeste is not Django translated into Rust. It keeps Django's ideas, and
changes two things about them.

**It decides at compile time what Django decides at run time.** A field
that does not exist, a relation followed the wrong way, a rule that names
an action the resource does not have: these are errors of the compiler,
not exceptions in production.

**It does nothing behind your back.**

- **Nothing is filtered silently.** A model whose table holds rows that
  most code must not read has no default query at all, so every use says
  which rows it reads.
- **Nothing runs because a row was saved, unless the model says so.**
  There are no signals. What every write of a model does is listed on the
  model (`#[model(behaviours(Tracking))]`); anything else is a function,
  called by name.
- **A filter through a "many" relation never repeats a row.** It is
  written as an `EXISTS`, not a join, so there is no `.distinct()` to
  remember.
- **A list reads only the columns its fields need**, not the whole row,
  and nested objects are loaded once per page, never once per row.
- **Pages never overlap.** Every ordering ends with the primary key.

## How to read this book

- **New to zeste?** Follow the [tutorial](tutorial/index.md). In six
  parts, it builds a small library API from an empty folder to a tested
  application, and introduces every important idea on the way.
- **Looking for the zeste way of something you know in Django?** [zeste
  for Django developers](from-django.md) maps the Django and DRF names to
  zeste's, with links to the chapters.
- **Writing your application with a coding agent?** [Using zeste with
  coding agents](agents.md) gives it `AGENTS.md`, the rules and the
  canonical code of a zeste application, and the whole book in one file.
- **Working on a subject?** The topic guides explain one subject each,
  from the common case to the rare one, and end with a reference section.
  They are grouped as in the table of contents:

| Part | Chapters |
| --- | --- |
| Starting | [the `zeste` tool](starting.md), [the command line](cli.md), [starting from an existing database](inspect.md), [porting a Django application](django.md), [the sample application](sample.md), [organising an application in crates](crates.md) |
| The data | [models](models/index.md), [queries](queries/index.md), [geography](geography.md), [migrations](migrations.md), [primary and replica databases](databases.md) |
| The API | [resources](resources.md), [serializers](serializers.md), [inputs](inputs.md), [filters](filters.md), [parameters](parameters.md), [authentication](authentication.md), [signing in](signing-in.md), [permissions](permissions.md), [actions](actions.md), [OpenAPI](openapi.md), [exports](exports.md) |
| The pages | [pages rendered by the server](pages/index.md): [a first site](pages/first-site.md), [routing](pages/routing.md), [page sets](pages/page-sets.md), [templates](pages/templates.md), [forms](pages/forms.md), [lists and details](pages/lists.md), [users and rights](pages/users.md), [languages](pages/languages.md), [kept pages](pages/cache.md), [error pages](pages/errors.md), [feeds, sitemaps, assets](pages/assets.md) |
| Beyond the API | [plugins](plugins.md): [logging](logging.md), [CORS](cors.md), [health](health.md), [metrics](metrics.md), [cache](cache.md), [audit log](audit.md), [mail](mail.md), [jobs](jobs.md), [files](files.md), [images](images.md), [behaviours](behaviours.md) |

The words with a precise meaning (*domain*, *resource*, *mode*,
*scope*…) are defined in the [glossary](glossary.md).

The API documentation of the crates (rustdoc) is beside this book,
starting at the [`zeste`](api:zeste) crate; the names in the book link to
it.

## Where it stands

zeste is young. It was grown against a real Django application of some size
(several hundred models), whose answers it was compared with, request by
request, and it is tested on PostgreSQL. It is at its second publication,
0.0.2: the names in this book can still change.

It runs on **axum** and on **actix-web**. The core knows neither: each
has its adapter, behind a Cargo feature of the same name, and your code
is the same with both.

## The crates

You depend on `zeste`; it re-exports the others.

| Crate | What it is |
| --- | --- |
| [`zeste`](api:zeste) | what an application depends on: it re-exports the crates below and the [plugins](plugins.md), each behind a Cargo feature |
| [`zeste-core`](api:zeste_core) | what `zeste` re-exports besides the crates below: the application's CLI, testing, and the plugins not in a crate of their own yet; a plugin crate depends on it ([Plugins](plugins.md)) |
| [`zeste-query`](api:zeste_query) | the query layer, without any database driver |
| [`zeste-db`](api:zeste_db) | PostgreSQL: running queries, migrations, replicas, reading a database's schema |
| [`zeste-api`](api:zeste_api) | resources, serializers, permissions, the two web adapters, the hooks plugins add |
| [`zeste-macros`](api:zeste_macros) | the derives: [`Model`](api:derive@zeste::Model), [`Resource`](api:derive@zeste::Resource), [`Serializer`](api:derive@zeste::Serializer), [`Input`](api:derive@zeste::Input), [`FilterSet`](api:derive@zeste::FilterSet)… |
| `zeste-audit`, `zeste-metrics`, `zeste-docs`, `zeste-jobs`, `zeste-mail`, `zeste-events`, `zeste-embed`, `zeste-storage`, `zeste-images`, `zeste-cache`, `zeste-pages`, `zeste-diagram`, `zeste-table`, `zeste-django` | plugins in crates of their own, re-exported by `zeste` behind their features (`zeste::audit`…) |
| `zeste-pages-cli` | `zeste add pages` (`zeste-add-pages`, which the tool runs from the `PATH`) |
| `zeste-cli` | the `zeste` tool: new projects, domains, models, resources, a project written from a database |
| [`zeste-auth`](api:zeste_auth) | signing in: tokens, passwords, password reset, sign-in codes. A separate dependency, not re-exported by `zeste` ([Signing in](signing-in.md)) |

Most examples in the topic guides come from the sample application of
the repository, [the railway](sample.md): you can read it whole, run it
and change it. The tutorial builds its own, smaller application. Five
more, one subject each, are in the repository's `examples/`: `hello` (the
least), `api`, `queries`, `site` and `services` (the plugins). The
examples of the API documentation are copied from them.
