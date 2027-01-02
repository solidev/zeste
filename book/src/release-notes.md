# Release notes

What each release brings, and what an application has to change to take it.
zeste's crates have one version and go together. Until 0.1.0, any release may
change the API. The list of the commits is in the repository's
[CHANGELOG.md](https://github.com/solidev/zeste/blob/main/CHANGELOG.md).

## 0.0.2

Signing in from a browser, large tables, tables people write, what the API
tells its screens, and the mistakes that the first applications met.

### To change in an application

- **`zeste_auth::models::User` has a column `is_confirmed`** (the domain
  `auth`'s migration `0002_user_confirmed`): run `zeste migrate`. Accounts
  that exist are confirmed. One that is not is refused with its password,
  `code: "not_confirmed"`; `.unconfirmed_sign_in()` lets it in. A user model
  of your own changes nothing until it names its column by
  `AuthUser::CONFIRMED`; `zeste check` warns of a sign-up without it.
- **With `Cookies`, the server renews an expired access cookie** from the
  refresh cookie, whose path is now `/`. `Cookies::without_renewal()` keeps
  the former way.
- **A page asked with refused cookies is shown as to anyone**, the cookies
  cleared, in place of a bare 401.
- **A sign-in form that is refused** comes back with `failed` = `1`,
  `throttled` (and `wait`), `unconfirmed`, `invalid` (and `fields`) or
  `error`: a page that compares it reads the new values. A form posted from
  another site is a 403.
- **`/` of a site whose languages all have a prefix** answers a 302 to the
  visitor's language, in place of a 404. The parameter `set-lang` and the
  cookie `zeste_lang` are zeste's.
- **A nullable text emptied in a form is null**, no longer `""`.
- **An input from a model takes a translated column as a text**: without the
  spaces around it, and refused past its `max_length`.
- **`#[search]` on a column that is not a text** does not compile.
- **`input::body_as::<T>`** asks for `T: JsonSchema`: derive it.
- **An `Action { .. }` written by hand** has a field `touches`: `None`.
- **A `Sheet { .. }` written by hand** has a field `footer`: `Vec::new()`.
- **The OpenAPI document** has `x-resource`, `x-touches`, lengths and
  formats: review the snapshots you keep. When several resources serve a
  table, one says `#[resource(.., main)]`; `zeste check` warns until then.
- **The tests' client fails a request that wrote a table its action does not
  name**: `#[action(.., touches(..))]`.
- **In a sub-query, a column of another table is the enclosing query's**,
  when one is on that table; it was an error. `.outer()` is needed when both
  are on one table.
- **A command of yours named `storage-init`** has to change its name.

### Added

- Signing in: `POST /auth/register` from a page's form, and
  `zeste_auth::pages::sign_up` (feature `pages`), which keeps what was
  typed; `.reset_without_password()`; `session::Renewal`.
- Pages: `Storage::srcset`; `PageCall::switch_url`; `SiteUrls` and
  `PageLink`, a page's address from an action, a job or a mail, compared
  with the site by `zeste check`.
- `zeste-table` (feature `table`): tables people write, with header rows,
  merged cells and a text per language, kept in a JSON column.
- Large tables: `Db::within` and `Error::is_timeout` (a 503),
  `#[resource(walk = "300ms")]`, `Query::found_first`, `.similar_to(..)`
  (feature `trigram`), `Query::also`.
- OpenAPI: `#[schema(max_length, min_length, min, max, format)]`, checked as
  a body is read; `format` on columns, inputs and outputs (`email`, `uri`,
  `money-cents`); `touches(..)`; `#[resource(.., answers(409))]`, what a
  resource's hooks refuse a write with.
- Exports: `Xlsx::workbook`, a workbook of several sheets as bytes, for a job
  or an action; `Sheet::footer`, a row of totals.
- The audit log: `.write_bodies::<R>()`, the writes with what was sent, and
  `.skip_action::<R>("preview")`.
- Routes of axum's own: served by the tests' client; `ClientAddress`, the
  client's address through the trusted proxies, in an axum or actix-web
  handler.
- Models: `Db::bulk_restore`; `#[model(.., elsewhere)]`, another crate's
  table; `on_delete = no_action`.
- The tool: `inspect` on the domains of another database; `storage-init`;
  `mounted = false` for a crate left out on purpose; a missing
  `embedded.rs` written.

### Fixed

- A unique set with a date, a uuid, an enumerated type or a moment, or with
  a number sent by a form, was a 500. It compares what will be written,
  normalized.
- `zeste make --rename` that matches no change is refused: the column was
  dropped, with its data.
- A trusted proxy given in IPv4 is recognized by a server on `[::]`: every
  client had the proxy's address.
- `createsuperuser`: users named by their address; the address said
  confirmed, so that they can sign in.
- `inspect`: a `bigserial` key is a plain key.
- An action, its parameters or an export's column named `r#move` is `move`.
- `normalize` on a translated column.
- Fixtures: rows go in after those their keys name, up to 1,000 a statement.
- `make` refuses a circle of migrations; `migrate` warns of an edited one.
- `numeric(10, 2)` and `numeric(10,2)` are one type to `check_schema`.
- A check, a normalization or an endpoint's argument may have the name of
  its field or function.
- A view's parameters may be named `search`, `page_size`…
- A type's own sentence reaches the client inside a JSON field.
- A refused connection says PostgreSQL's reason.

## 0.0.1

The first publication: the framework (`zeste` and the crates it
re-exports), signing in (`zeste-auth`), the tools (`zeste-cli`,
`zeste-pages-cli`), and this book.
