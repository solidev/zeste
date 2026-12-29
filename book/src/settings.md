# Settings: the environment variables

Django reads its settings from `settings.py`. zeste has no settings file:
what is part of the application is Rust code, in `app()`, checked by the
compiler, and what changes from one machine to another (the database,
the address to listen on, a secret) comes from **environment
variables**. This page lists them all, says what each expects, and what
happens when one is wrong.

The `zeste` tool reads the project's `.env` and gives its variables to the
application; a variable already set in the shell wins over the file
([Starting a project](starting.md)). A server started otherwise (a
container, a service) reads the environment it is given.

## What happens when a variable is wrong

**A value that cannot be read stops the command.** A setting of zeste's own
that is set to something it cannot use is not replaced by its default,
silently: every command (`serve`, `migrate`, a job's worker…) but `help`
stops with a message that names the variable and says what was expected:

```bash
ZESTE_BODY_LIMIT=64M zeste migrate
```

```text
{{#include ../tutorial-project/out/x-setting-wrong.txt:2}}
```

An application that builds its state without the command line gets the
same message as an error in its log. The plugins read their own variables
when they are installed (`from_env()`), and refuse what they cannot read
in their own words: `ZESTE_JWT_SECRET` missing stops the tutorial's
application at its start.

**A variable that nothing reads is said.** Each plugin declares the
variables it reads when it is installed. A variable whose name starts with
`ZESTE_`, that is set, and that nothing in the application reads, is a
warning in the log when the application starts, and a note of `zeste
check`, with the names that are read:

```bash
ZESTE_CORS_ORIGIN=https://example.com zeste check
```

```text
{{#include ../tutorial-project/out/x-setting-unread.txt:2:}}
```

(The variable is `ZESTE_CORS_ORIGINS`, and this application has no CORS
plugin anyway.) It is a note and not an error: the environment `check`
runs in is not always the application's, and a variable may be meant for
another application.

**A variable set to nothing, or to spaces, is as one not set**, and its
default applies: `ZESTE_STORAGE=` in a `.env` is the folder `./media`,
`ZESTE_MAIL_URL=` the console.

> **Coming from Django:** a misspelt setting in `settings.py` is a
> variable nobody reads, and Django says nothing. zeste says it.

## Reference

### The application's

| Variable | Read by | Expects | When unset |
| --- | --- | --- | --- |
| `DATABASE_URL` | every command that uses a database, `serve` | a PostgreSQL address, `postgres://user:password@host:port/database` | the command stops, except those that need no database |
| `DATABASE_URL_<NAME>` | the commands given `--to name`, and a database named `name` | an address ([Databases](databases.md)) | the command stops |
| `BIND` | `serve` | `host:port` | `127.0.0.1:8080` |
| `DATABASE_REPLICA_URLS` | `serve` | URLs, comma-separated | none: the requests that only read go to these replicas of `DATABASE_URL` ([Databases](databases.md)) |
| `ZESTE_BODY_LIMIT` | every request | a number of bytes | 32 MiB; a larger body is a `413`. The default: a route may say its own (`body_limit`, [Limits](limits.md#a-body-larger-than-most)) |
| `ZESTE_SLOW_QUERY_MS` | the log | a number of milliseconds | `500`: a slower statement is logged at `warn` ([Logging](logging.md)) |
| `ZESTE_LOG` | the log | `text` or `json` | `text` |
| `ZESTE_DB_POOL_SIZE` | each database's pool | a number of connections | four per CPU ([Limits](limits.md)) |
| `ZESTE_DB_POOL_WAIT_MS` | each database's pool | a number of milliseconds | `30000`; a request that waits longer is a `503` |
| `ZESTE_THROTTLE` | [throttling](throttling.md) | `off` or `on` | `on`: as the application says; `off`, nothing throttled (zeste-auth's attempts still counted) |
| `ZESTE_THROTTLE_ANON` | throttling | a rate, `100/hour` | the application's ([`Application::throttle`](api:zeste::Application::throttle)); turns throttling on when it has none |
| `ZESTE_THROTTLE_USER` | throttling | a rate, `1000/hour` | the same, for each user |
| `ZESTE_NESTED_ROUTES` | [nested routes](nested-routes.md#switches), with zeste's feature `nested-routes` | `off` or `on` | `on`: as the application and its domains say; `off`, no nested route served |
| `ZESTE_TRUSTED_PROXIES` | [throttling](throttling.md#trusted-proxies), zeste-auth's limits, the audit log | addresses and networks, comma-separated: `10.0.0.0/8,192.168.1.5` | the application's (`trusted_proxies`) only |

A statement's own time limit is PostgreSQL's, given in the address:
see [Limits](limits.md#a-statement-that-never-ends).

### The plugins'

| Variable | Plugin | Expects | When unset |
| --- | --- | --- | --- |
| `ZESTE_JWT_SECRET` | [`zeste_auth::Auth`] | the secret that signs the tokens | [`from_env()`](api:zeste_auth::Auth::from_env) refuses |
| `ZESTE_JWT_AUDIENCE`, `ZESTE_JWT_ISSUER` | `zeste_auth::Auth` | the tokens' audience and issuer | none |
| `ZESTE_AUTH_SECRET_KEY` | `zeste_auth::Auth` | Django's `SECRET_KEY`, for reset and activation tokens | ([Signing in](signing-in.md)) |
| `ZESTE_AUTH_MASTER_PASSWORD_HASH` | `zeste_auth::Auth` | the master password's hash | no master password |
| `ZESTE_AUTH_ITERATIONS` | `zeste_auth::Auth` | the iterations of a new password's hash | 1,200,000 |
| `ZESTE_CORS_ORIGINS` | [`Cors`](api:zeste::api::cors::Cors) | origins, comma-separated, or `*` | CORS is off ([CORS](cors.md)) |
| `ZESTE_CORS_ALLOW_HEADERS` | `Cors` | request headers allowed besides the defaults | the defaults |
| `ZESTE_CORS_EXPOSE_HEADERS` | `Cors` | answer headers a client may read besides the defaults | the defaults |
| `ZESTE_CORS_CREDENTIALS` | `Cors` | yes or no | no |
| `ZESTE_CORS_MAX_AGE` | `Cors` | seconds | `86400` |
| `ZESTE_CACHE_URL` | [`Cache`](api:zeste::cache::Cache) | `memory`, or `redis://…` | memory ([Cache](cache.md)) |
| `ZESTE_MAIL_URL` | [`Mailer`](api:zeste::mail::Mailer) | a transport: `console:`, `smtp://…`, `mailgun://…` | `console:` ([Mail](mail.md)) |
| `ZESTE_MAIL_FROM` | `Mailer` | the default sender | none |
| `ZESTE_MAIL_REDIRECT` | `Mailer` | an address that receives every message | none |
| `ZESTE_EMBED_URL` | [`Embeddings`](api:zeste::embed::Embeddings) | an embedder: `openai://…`, `openai+http://…`, `fake:`, with `model`, `dimensions`, `batch` | required ([Vector search](vectors.md#embeddings)) |
| `ZESTE_EMBED_KEY` | `Embeddings` | the embedding server's key | none |
| `ZESTE_STORAGE` | [`Storage`](api:zeste::storage::Storage) | `file:///folder` or `s3://bucket/prefix` | `./media` ([Files](files.md)) |
| `ZESTE_MEDIA_URL` | `Storage` | the public address of the files | served by the application at `/media` |
| `ZESTE_STORAGE_ACCEL` | `Storage` | an nginx internal location | none |
| `ZESTE_STORAGE_PRIVATE` | `Storage` | folders whose files are private, comma-separated | none |
| `ZESTE_STORAGE_SIGNING_KEY` | [files](files.md#signed-links) | a secret, 32 bytes or more | none: no signed link |
| `ZESTE_DOCS` | [`Docs::from_env`](api:zeste::docs::Docs::from_env) | `filtered` (each user's document) or `full` (every operation, to everyone); over what the application chose | the application's choice: `filtered` unless it says [`.full()`](api:zeste::docs::Docs::full) ([API documentation](docs.md)) |
| `ZESTE_DOCS_SCALAR_URL` | `Docs` | where Scalar's script is: a copy of your own | the CDN, at the version zeste pins |
| `HOSTNAME` | [`Jobs`](api:zeste::jobs::Jobs) | the start of a worker's name in `zeste_job_run`, `HOSTNAME:pid` | `worker:pid` ([Jobs](jobs.md)) |

Values read as yes or no take `1`, `true`, `yes`, `on`, or `0`, `false`,
`no`, `off`, in any case. Anything else is an error: `ture` is not no.

### The tests' and the tools'

These are not the application's settings, and are not said when nothing
reads them.

| Variable | Read by | Expects |
| --- | --- | --- |
| `ZESTE_TEST_DATABASE_URL` | [`zeste::testing`]: the tests on PostgreSQL; also read from `.env` | an address; the tests make schemas of their own there ([Testing](testing.md#two-ways-to-isolate-a-test)) |
| `ZESTE_TEST_SKIP_DATABASE` | `zeste::testing` | `1`: the tests on PostgreSQL pass without running |
| `ZESTE_INSPECT_SOURCE`, `ZESTE_INSPECT_REBUILD` | what `zeste inspect` writes | addresses ([Starting from a database](inspect.md)) |
| `ZESTE_TEST_REDIS_URL`, `ZESTE_TEST_S3_URL`, `ZESTE_TEST_SMTP_URL`, `ZESTE_TEST_MAILPIT_URL`, `ZESTE_CLI_E2E` | zeste's own tests | the servers of zeste's `docker-compose.yml` ([The railway](sample.md)) |

### For a plugin of your own

A plugin declares the variables it reads when it is installed, with
[`Setup::variables`](api:zeste::api::Setup::variables), so that they are not said to be unread:

```rust
fn install(self, setup: &mut zeste::api::Setup<'_>) {
    setup.variables(&["ZESTE_ARCHIVE_URL"]);
    // …
}
```

and reads them with [`zeste::db::settings`] (`text`, `parsed`, `flag`), which
give the error in the same words as zeste's. See [Plugins](plugins.md).
