# API documentation: the docs plugin

zeste writes the [OpenAPI document](openapi.md) of your API. The `docs`
plugin serves it, and a page that shows it, so that the people who call
your API can read it and try it from a browser:

- `GET /docs`: the page, every domain of the API;
- `GET /docs/<domain>`: the page on one domain;
- `GET /openapi.json`: the document;
- `GET /openapi/<domain>.json`: one domain's.

The documents depend on who asks. Each request is served the operations
its user may call, and the fields they may read: an anonymous request
sees what `anyone` may call, the staff sees what the staff may do. The
[OpenAPI chapter](openapi.md#the-document-each-user-is-served) says how
the document is cut.

> **Coming from Django:** this is `drf-spectacular`'s
> `SpectacularAPIView` with `SpectacularSwaggerView` (or
> `SpectacularRedocView`), and `SERVE_PUBLIC = False`, which generates
> the schema for `request.user`. Nothing is mounted in `urls.py`: the
> plugin adds its routes.

## Turning it on

Turn on the `docs` feature of `zeste` in your `Cargo.toml` (the plugin is
the crate `zeste-docs`, re-exported as `zeste::docs`):

```toml
zeste = { version = "…", features = ["docs"] }
```

Then install the plugin in `app()`:

```rust
// sample/src/lib.rs
.with(zeste::docs::Docs::from_env().expect("ZESTE_DOCS"))
```

[`Docs::from_env()`](api:zeste::docs::Docs::from_env) reads two
variables, described [below](#choosing-the-document-served);
[`Docs::new()`](api:zeste::docs::Docs::new) reads none. Run the sample
(`make sample-seed sample-serve`) and open
`http://127.0.0.1:8080/docs`.

## The page

The page is [Scalar](https://scalar.com), an open-source (MIT) reader of
OpenAPI documents, under a bar of zeste's:

- **The bar** links to every domain (by its [title](openapi.md#titles)),
  and to the whole API. It says how many operations the page shows, and
  for whom: "71 operations, as anyone". It has a field for a token.
- **Scalar** shows the domains as groups in its sidebar, each with its
  resources by their titles, and each resource with its operations. An
  operation shows its parameters, its body, its answers and who may call
  it. Its search (`Ctrl K`) finds an operation or a schema. "Test
  Request" opens a form that calls the operation from the page.

The page follows the browser's light or dark mode. Scalar's buttons
that offer its own services (an AI agent, an API client, SDK
generation) and its telemetry are turned off.

## Trying the API with a token

To see your API and call it, sign in first:

1. Call `POST /auth/token` from the page ("Signing in" in the sidebar), with
   your user name and password: it answers `{"access": …, "refresh":
   …}`.
2. Paste `access` in the bar's token field, and press **Use**.

The page then fetches the document again with the token (`Authorization:
Bearer …`), so it shows what you may call, and gives the token to Scalar,
whose "Test Request" sends it. The token is kept in the browser's tab
(`sessionStorage`): another tab, or the tab once closed, has none.
**Forget** removes it. A token the API refuses (one that has expired) is
said in the bar, and the page shows what anyone sees:

```text
GET /openapi.json, with Authorization: Bearer expired
```

```text
{{#include ../queries-project/out/sample-openapi-wrong-token.txt}}
```

On the sample, the same document read by an anonymous client, by alice
(a user), and by the staff: the number of operations, then each group
and its tags.

```text
{{#include ../queries-project/out/sample-openapi-anonymous.txt}}
```

```text
{{#include ../queries-project/out/sample-openapi-alice.txt}}
```

```text
{{#include ../queries-project/out/sample-openapi-staff.txt}}
```

## Choosing the document served {#choosing-the-document-served}

By default, each user is served their document. An application whose
API is public anyway, or whose clients generate their code from the
served document, may serve the whole document to everyone instead:

```rust
.with(zeste::docs::Docs::from_env().expect("ZESTE_DOCS").full())
```

The environment decides over the code, so that one deployment can
differ from the others:

| `ZESTE_DOCS` | Served |
| --- | --- |
| not set, or empty | what the application chose: each user's, unless it says [`.full()`](api:zeste::docs::Docs::full) |
| `filtered` | each user's document |
| `full` | the whole document, to everyone; the token is not read |

Another value stops the application when it starts:

```text
ZESTE_DOCS=all: zeste reads `filtered` (each user's document) or `full` (every operation, to everyone)
```

## Where Scalar comes from

Scalar's script is loaded from a CDN (jsDelivr), at the version zeste was
tried with, pinned: zeste changes it on purpose, never by itself. The page
checks the file's hash ([Subresource
Integrity](https://developer.mozilla.org/docs/Web/Security/Subresource_Integrity)),
so a file changed on the CDN is not run. To load it from elsewhere (a
copy you serve, a network without access to the CDN), give its address:
[`.scalar("/static/scalar.js")`](api:zeste::docs::Docs::scalar), or
`ZESTE_DOCS_SCALAR_URL`. A script of your own is not checked by a hash.

## Who may read the docs

Anyone: the page holds nothing of the API, and the documents are each
user's. The page shows the names and titles of the domains to anyone,
and hides those with nothing for the user.

## Paths

| Route | By default | Changed by |
| --- | --- | --- |
| the page, and one domain's | `/docs`, `/docs/<domain>` | [`.path("/api/docs")`](api:zeste::docs::Docs::path) |
| the documents | `/openapi.json`, `/openapi/<domain>.json` | [`.openapi("/api/schema")`](api:zeste::docs::Docs::openapi): `/api/schema.json`, `/api/schema/<domain>.json` |

The page follows the application's
[trailing slash](resources.md#trailing-slashes): under
`TrailingSlash::Always` it is at `/docs/` and `/docs/<domain>/`, its
links to the domains end with `/`, and `/docs` is a 404. The documents
keep their paths, which are names of files: `/openapi.json` in either
form of the API.

The plugin's routes are not in the OpenAPI document: they serve it.
`zeste routes` lists them with the other plugins' routes that the document
does not describe:

```text
{{#include ../queries-project/out/sample-routes-plugins.txt}}
```

The answers of the documents are never kept by a shared cache
(`Cache-Control: private, no-store`): each one is a user's.

## What mistakes are found, and when

| Mistake | When | What you are told |
| --- | --- | --- |
| the `docs` feature off | compile time | `zeste::docs` is not found |
| an empty `title = ""` | compile time | "an empty title: leave it out, and zeste makes one from the path" |
| an operation added by hand without `x-allowed` | `zeste check` | "… does not say who may call it …"; it is left out of each user's document |
| `ZESTE_DOCS` set to another value | start | the message above |
| a wrong or expired token | a request | `401` from `/openapi.json`; the page says so and shows what anyone sees |

## Reference

| Item | Meaning |
| --- | --- |
| [`Docs::new()`](api:zeste::docs::Docs::new) | the plugin: the page at `/docs`, the documents at `/openapi.json`, each user's |
| [`Docs::from_env()`](api:zeste::docs::Docs::from_env) | the same, with `ZESTE_DOCS` and `ZESTE_DOCS_SCALAR_URL` |
| [`.full()`](api:zeste::docs::Docs::full), [`.filtered()`](api:zeste::docs::Docs::filtered) | the whole document to everyone; each user's (the default) |
| [`.path(..)`](api:zeste::docs::Docs::path), [`.openapi(..)`](api:zeste::docs::Docs::openapi) | where the page and the documents are |
| [`.scalar(url)`](api:zeste::docs::Docs::scalar) | Scalar's script from elsewhere |
| [`Docs::serving()`](api:zeste::docs::Docs::serving), [`Serving`](api:zeste::docs::Serving) | what is served, the environment's choice first |
| [`SCALAR_URL`](api:zeste::docs::SCALAR_URL) | Scalar's script, at the pinned version |
| [`OpenApi`](api:zeste::api::OpenApi) | the service of every application's state that holds its documents, built at the first request that asks |
