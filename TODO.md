# To do

What is missing or known to be imperfect, one line each. A bug or a wish
that is not here: <https://github.com/solidev/zeste/issues>.

## Models, queries, migrations

- A primary key of several columns.
- `zeste make` retyping a primary key other tables point to (bigint to uuid) writes SQL PostgreSQL refuses: write that migration by hand.
- Squashing migrations.
- `--fake-initial` does not compare the columns of the tables it finds with the models'.
- `zeste inspect` proposes a comment, not the field, for columns that are translations of one another (`title_fr`, `title_en`), and leaves the keys between domains unfollowed.
- `zeste inspect --apply` does not see a table named in a `#[cfg_attr(.., model(table = ..))]`, and adds the lines of its read and copy tests again when model files are rewritten.
- `zeste dbcheck` does not compare a materialized view's columns with its model, nor the text of a partial index's condition, nor the name of a full-text configuration.
- A plain view has no helper of its own (`.object("VIEW", name, sql)`), and a materialized view reads the tables of its own domain only.
- An enumerated type that is replaced (a label removed, a new order) converts the columns of its own domain only; the migration says so.
- A many-to-many relation across domains is not declared as such: the link's model is written, and nested.
- `#[m2m]` through a table with columns of its own.
- An ordering of a model's own (Django's `Meta.ordering`).
- `#[column(..)]` says the SQL type of a crate's own column type on each field: it should be said once, by the type.
- `distinct()`, `COUNT(DISTINCT ..)`, `string_agg(DISTINCT ..)` and another order than the value's.
- `array_append` and `array_remove` in an update; setting one key of a JSON column (`jsonb_set`).
- Hooks on the links of a many-to-many relation (`linked`, `unlinked`): `db.link` and `db.unlink` run none.
- A lookup whose term is an expression.
- `COPY` from a model's objects; `bulk_restore` spends half its time building its statements, and needs the key's index.
- On geometries: `overlaps`, `touches`, `crosses`, `disjoint`.
- Vectors: `sparsevec`, `bit`.
- `to_tsvector` and `setweight` as typed expressions.
- Lists of nested rows in a `#[derive(Row)]` struct (one nested row works).
- Checked raw statements: a `#[derive(Row)]` struct as their row, statements that write, more than eight parameters.
- A union of selected columns as a common table expression's body; a grouped branch in a union of a model's rows is refused at run time, not at build.
- Nullability is taken on trust from `Typed::new`, `CteRef::col`, `func::call` and an extra column's value.
- A `HAVING` on a grouping key that holds a parameter is refused by PostgreSQL.
- A `case` compared through a relation to many, in a condition lifted into an `EXISTS`, is refused by the renderer.
- Large reads in chunks: another order than the key's; chunks read in parallel.
- `get_or_create` and `update_or_create` match by equality only.
- `bulk_create` with `Conflicts::ignore()` does not say which rows it created, and answers them statement by statement when the rows give different columns.
- `delete::cascade` takes `i64` keys only.
- A JSON row that is not its type, read at run time, says the column's index: not its name, its table and the row's key.

## Resources, inputs, filters

- Prefixed keys for many-to-many fields and computed fields.
- `#[filterset(refuse(..))]` takes identifiers only (no dashed name); a filter set cannot be read under a prefix.
- `#[derive(Export)]` cannot name a field whose name is a Rust keyword (`r#type`).
- An export's file name is the resource's path with its slashes.
- `#[nested(many, by = ..)]` reads the parent's key from `id` by default, whatever the model's key.
- `#[input(validate = f)]` gives `&String` to `f`, which clippy's `ptr_arg` refuses.
- clippy's `duplicated_attributes` fires on two `#[index(..)]` or `#[search(..)]` that repeat a word: allow it in the application.
- Two serializers that nest each other do not compile, and rustc says it (`E0391`), not zeste.
- Cursors over a time of day, an address or a range; `nulls_last` orderings on a list paginated by a cursor.
- A resource's lookup by another type than a text; a nested route that names its parent by the parent's lookup.
- An action of a nested resource that reads rows by its own query is not restricted to the parent.
- Modes on a view.
- An upload's parts are not checked against `parts(..)` when it is read.
- A create with `Upload` fields is read whole in memory.

## The OpenAPI document

- `format` (`#[column(format = "money-cents")]`) is not taken by a `#[derive(Row)]` field.
- A choice filter's `enum`; examples; urlencoded forms of an input.
- An action's 404 for an object outside the user's mode.
- The page that shows it loads Scalar from a CDN: serve its files from the binary, behind a feature.
- A rule on `/docs` itself; a sign-in form on it.

## Permissions and signing in

- A grants model in another crate than its target.
- Grants down a tree: the levels of a page are read by one query per level.
- `inherits(.., by = ..)` naming a field that is not a key to the parent is told by rustc's words, not zeste's.
- Personal API tokens limited to a resource by its name (by path today); signed links to an object of the API or to a page; a signing key's rotation.
- A mailed token of the application's own (its purpose, its life), by the plugin's mails and links.
- Ready pages for signing in and up; a page of its own for a reset or a new password that keeps the form, as `zeste_auth::pages::sign_up` does.
- Password validators beyond the minimum length.
- `PUT /auth/me`; the address waiting for its confirmation shown to its user, and cancelled by them; the old address told of a change.
- WordPress's password hashes.
- The audit log keeps an integer user id: a user keyed by a UUID is logged without it.
- A double-submit CSRF token, for browsers that send no `Origin`.
- Throttling by an API key or a header, per group; exempt users.

## Pages

- An error of the API turned into an error page keeps its status only.
- Under actix-web, `Assets` at the site's root hides the routes an application adds with `.actix(..)`.
- A form refused at sign-in without a `Referer` goes back to `/`.
- Widgets for forms (`{{ form.as_p }}`); a many-to-many field in the forms `zeste add pages` writes.
- Atom feeds; commands to list and add redirects; a CDN's purge.

## Jobs, mail, events, files, search

- Parent and children runs; runs retried by a command; schedules kept in a table; locks shared between jobs and requests; a maintenance window.
- Workers bound to a queue; workers woken by `NOTIFY` rather than by polling; waiting for a run's result.
- A mail the transport refuses leaves no row in `zeste_mail`; a mailer given another transport records the first one's name.
- A transport per account or per message; a hook on delivery events that keeps the table; pruning the mails as a ready-made job.
- The mail's health check asks Mailgun at every `/ready`: cache it, and make its failure not fatal.
- Replaying the server-sent events a client missed; WebSockets.
- A CSV export without an export serializer has no header when it has no row; an export whose columns are made from the rows is written whole before it is sent.
- A list searched by meaning (it is an action today); text and meaning ranked together in one statement; the embedder's health.

## Fixtures and tests

- Django's natural keys, `--exclude`, YAML; a dump that streams.
- Factories of models; a clock a test can set.
- A template database for `#[zeste::test(schema)]`, instead of migrating each schema.
- An action's typed answer in the tests' client; a list's filters typed there.
- `zeste add resource` writes no test of the resource.
- `a_deletion_is_tried_first` fails now and then: a deadlock with another test in the schema they share.

## The tool and the crates

- `zeste help` does not list the `zeste-xyz` tools found on the `PATH`.
- `zeste messages` without `-p` rewrites the catalogues of every crate of the workspace.
- `cargo test --workspace --all-features` turns `trigram` and `vector` on for the examples, whose `check` then asks for the extensions: use `make test`.
- `cargo doc -p zeste-pages -p zeste-macros --all-features` fails with the two together; each alone, and the whole workspace, pass.
- `tools/doc-examples` reads `crates/*/src` only, not the sample.
- `crates/zeste/tests/errors.rs` fails for 8 sentences with Rust 1.101, which names some types by their path (`main::Region`); it passes with the CI's Rust.

## Dependencies

What `cargo audit` still says, each waiting for the crate that brings it:

- `cookie` 0.16 and `h2` 0.3, by actix-web 4 (not built with `axum` alone);
- `chrono` and `humantime`, unmaintained, by object_store (the storage);
- `basic-toml`, unmaintained, by askama (the pages).
