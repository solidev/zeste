# Changelog

The commits of each release, with their text. What a release changes in an
application, and how to follow it, is in the book's [release
notes](https://zeste.solidev.net/release-notes.html).

## 0.0.2

### Imports, inspection, migrations; / by language, srcset

- Db::bulk_restore writes rows as they are, keys and dates kept.
- zeste inspect: the domains of another database, two tables of one name, a
  domain refused said once; elsewhere, a model of another crate's table.
- make refuses a circle of migrations and writes a missing embedded.rs;
  migrate warns of an edited one; on_delete = no_action.
- Pages: / of a prefixed site sends to the visitor's language; srcset.
- storage-init makes the bucket; a refused connection says why.
- #[search] on a column that is not a text does not compile.
- CI: eight rustc at most, one build at a time.

### Signing in: a session that lasts, a confirmed address, sign-up pages

- The server renews the access cookie from the refresh cookie.
- AuthUser::CONFIRMED, an address confirmed apart from is_active; a reset
  for accounts without a password.
- POST /auth/register from a page's form, zeste_auth::pages::sign_up; a
  refused form says why.

### Clearer errors, fixtures loaded in batches

- Fixtures go in several rows at a time.
- A nullable text emptied in a form is null.
- A check or a normalization may have its field's name; a parameter given
  twice is named; numeric(10, 2) is numeric(10,2).
- jobs-run says what a run came to in words.

### Large tables: a limit of time, lists that stop walking, close texts

- Db::within limits each statement's time: Error::is_timeout, a 503.
- Query::found_first and #[resource(walk = "300ms")]: a list that does not
  walk its whole table.
- similar_to, by a trigram index; Query::also, values beside a model.
- A view's parameters may take the names of a resource's list.

### zeste-table: tables people write

Header rows, merged cells and a text per language, kept in a JSON column
(feature table). A type that checks itself is heard inside a JSON field.

### What the API tells its screens: whose key, limits, formats, touches

- OpenAPI: x-resource on a typed key, x-touches on an action, the lengths,
  bounds and formats of #[schema(..)], checked as a body is read.
- Formats on columns, inputs and outputs (email, uri, money-cents).
- SiteUrls and PageLink: a page's address from an action, a job, a mail.
- Fixtures: each row goes in after those its keys name.

### Mistakes the first applications met

- A unique set compares what will be written: a date, a uuid, an enumerated
  type or a form's number was a 500.
- make: a --rename that matches no change is refused.
- A trusted proxy given in IPv4 is recognized behind an IPv6 socket.
- createsuperuser for users named by their address; r#move is move; a
  bigserial key is a plain key.
- CI: type-checked with Rust 1.95, the oldest declared.

### Axum's own routes, the audit log's writes, workbooks, sub-queries

- The tests' client serves the routes of .axum(..); ClientAddress.
- Audit: write_bodies and skip_action; answers(..) on a resource.
- Xlsx::workbook, several sheets as bytes, and Sheet::footer.
- A column of the query around needs no .outer() in a sub-query.
- A translated column is a text for an input; createsuperuser says the
  address confirmed.

## 0.0.1

The first publication: the framework (`zeste` and the crates it
re-exports), signing in (`zeste-auth`), the tools (`zeste-cli`,
`zeste-pages-cli`), and [the book](https://zeste.solidev.net).
