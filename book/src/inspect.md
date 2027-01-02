# Starting from a database

You may start a zeste project from a database that already exists: one a
Django application created, or any other PostgreSQL database. Django has
`inspectdb` for this; it prints draft models that you then fix by hand.
`zeste inspect` goes further. It writes:

- a models crate per *domain* (a group of tables, like a Django app);
- a model per table, which keeps every name the database has (tables,
  columns, constraints, indexes), so that the models describe the
  database exactly;
- an API over them: a resource per model, open to superusers by default;
- tests that check the models read and write the real rows.

> **Coming from Django:** `inspectdb` prints draft models, which you fix
> by hand. `zeste inspect` writes a plan you correct, then models
> that keep every name the database has, an API, and tests that read the
> real rows; `zeste verify` then checks that the migrations build that
> same database.

It works in two steps, with a person in between. The first step writes a
*plan*, a TOML file of decisions. You read it and correct it. The second
step applies the plan and writes the project.

```bash
zeste inspect postgres://…/shop > inspect.toml     # 1. the plan
$EDITOR inspect.toml                               #    domains, names, tables left out
zeste inspect --apply inspect.toml --new shop      # 2. the project
```

`zeste inspect` reads only the catalogue of the database (the description
of its tables), never a row, so a replica will do. Without an address, it
reads `DATABASE_URL`, or the project's `.env`.

Once the project is written, [Migrations](migrations.md#taking-over-a-database)
explains how zeste takes over the database.

## The plan

The first step writes what it would do, as TOML. The plan holds
decisions, not the schema: when you apply it, the tables are read again
from the database. A plan looks like this:

```toml
# A domain per prefix of the tables' names.
[domains]
catalog = "catalog"
_legacy = "legacy"

# The domains whose tables are in another database than the application's
# default one.
[databases]

# The extensions the tables need, with the domains whose first migration
# creates them.
[extensions]
postgis = ["locations", "structures"]
pg_trgm = ["catalog"]

# Types, functions and configurations the tables need.
[objects]
"normalize_text(text)" = "catalog"
order_status = "orders"

# Every table modelled, in its domain.
[tables]
catalog_family = "Family"
catalog_family_labels = { model = "FamilyLabels", m2m = "Family.labels" }
users_user = { model = "User", domain = "accounts" }

# Left out, with why.
[skip]
spatial_ref_sys = "a table of an extension"

# The API: a resource per model, for superuser, staff, authenticated or
# anyone; `none` writes no API.
[api]
rule = "superuser"

# The models without a resource, with why.
[api.skip]
factlink_fix_missing = "its key is not an integer, a uuid nor a text (date)"
```

Here is what each part means, and what you may change.

- **A domain is the prefix of a table's name**: what comes before its
  first `_` (a leading `_` belongs to the prefix, so `_legacy_log` is in
  `_legacy`). In `[domains]`, you can rename a domain, or give two
  prefixes the same domain. To move a single table to another domain, add
  `domain = "…"` to its entry in `[tables]`.
- **A struct is named after the rest of the table's name**, in CamelCase,
  cut on `_`. A Django table has no word boundaries
  (`articletariftemplate` becomes `Articletariftemplate`), so rename the
  structs here.
- **A link table becomes a model too.** A link table has a key, two foreign
  keys and the pair unique: what Django makes for a `ManyToManyField`.
  `m2m = "Family.labels"` declares the many-to-many relation `labels`
  through it, on the model of its first key. Both ends must be modelled in
  the same domain. Remove `m2m` to keep only the model.
- **Every table is in the plan**, either modelled or skipped. To leave a
  table out, move it to `[skip]`: Django's own tables, or a table that
  another program owns. A foreign key to a skipped table stays in the
  model, by the table's name.
- **An extension or an SQL object can be skipped too**, by its name in
  `[skip]`. A project that ports only part of a database should not create
  what only the other parts use (`vector = "only classify uses it"`).
- **A table zeste cannot model is skipped, with the reason.** It may have a
  column of a type zeste does not know, a key on several columns, or no
  primary key. The first step then ends with a failure, so that you see
  it. zeste never reads something as what it is not.

Some tables are left out without asking: zeste's own (`zeste_migrations`,
and the tables of zeste's plugins, named `zeste_…`), the tables of an
extension, and the partitions of a partitioned table.

### Updating the plan

The database may change while you port it. This command brings the plan
up to date with the database as it is now, and keeps every decision you
made:

```bash
zeste inspect postgres://…/shop --update inspect.toml
```

The file is edited in place: its comments, blank lines and order stay as
you wrote them.

- **What appeared goes to `[skip]`**, marked `# new`. Its reason says what
  the tool proposes, so that the next `--apply` writes nothing nobody
  asked for (a plan may cover only part of a database). To model a new
  table, move it to `[tables]` with the proposal from its reason:

  ```toml
  [skip]
  orders_ordernotification = "new: proposed as \"Ordernotification\""  # new
  ```

  A new extension or SQL object is added the same way, with the domains
  proposed for it. A new table that zeste cannot model gets its reason, and
  the update ends with a failure, as the first step does.
- **What is gone is removed** from every section, and listed at the end of
  the file (`# gone from the database: …`).
- An extension or an object named in `[skip]` is kept for as long as the
  database has it.

Updating a plan that is already up to date changes nothing.

### Another database {#another-database}

An application may read a second database, beside its own: that of an old
application, for an import. Inspect it as the first one, and say in
`[databases]` that its domains are there, by the name your application
gives that database:

```toml
[domains]
article = "legacy"
auth = "legacy"

[databases]
legacy = "legacy"
```

Its models are then written for a database that is only read
([Several databases](databases.md#several-databases)):

- each says it, `#[model(table = "…", database = "legacy")]`. A table named
  as one of your own is not mistaken for it;
- the crate is **not given to `app()`**, whose migrations would create its
  tables. Its manifest says that this is on purpose, so `zeste doctor` does
  not ask for it:

  ```toml
  [package.metadata.zeste]
  mounted = false
  ```

  You can write these lines in any models or api crate;
- it has no resource, no foreign table and no test that copies its rows.
  The test that reads them is in the crate itself
  (`legacy-models/tests/read.rs`), and runs when
  `ZESTE_INSPECT_SOURCE_LEGACY` names the database.

A key from a table of one database to a table of another is refused.

## Applying the plan {#applying-it}

`--apply` reads the plan and the database again. It writes nothing if they
do not agree, and lists every problem at once:

- a table of the database that is neither in `[tables]` nor in `[skip]`;
- a table of the plan that the database no longer has;
- a column of a type zeste does not know;
- a name that cannot be a crate's or a type's;
- two tables with the same struct name in one domain;
- a table that a model of the project already describes, in another
  domain than the plan says.

With `--new FOLDER`, the project is created as `zeste new` makes it, and
the models go into it.

### Applying again, in a project

Run without `--new`, inside a project, `--apply` writes only what the
project does not have yet. So the plan can grow with the port: you move a
table from `[skip]` to `[tables]`, then apply again.

- A table that a model of the project already describes
  (`#[model(table = "…")]`) is kept as it is, whatever you changed in it.
- A new domain is written whole, as with `--new`.
- In a domain that exists, the new models get their files, and the
  domain's `lib.rs` is **edited, not rewritten**: the `mod`, `pub use` and
  `Table::of::<…>()` lines of `schema()` are added, and the rest is kept.
  The same goes for the tests that inspect wrote (`read.rs`, `copy.rs`,
  `api.rs`): the new tables' lines are added.
- With `[api]`, resources are written for the **new** tables only. An API
  crate that exists gets the `pub mod` and `.resource::<…>()` lines. A
  table modelled before keeps the API the application gave it, under its
  own names.
- What cannot be placed (a file that is no longer as inspect wrote it) is
  printed as `NOT edited`, with the line to add by hand.

Then `zeste make` writes the first migration of the new tables.

### What a model looks like

A table becomes a model that says everything the database has: its
lengths, its unique constraints and its indexes, each under the name the
database gives it.

```rust
#[derive(Debug, Clone, Model)]
#[model(table = "logs_processor")]
#[index(name = "logs_processor_name_3e149381_like", sql = "USING btree (name varchar_pattern_ops)")]
pub struct Processor {
    pub id: ProcessorId,
    #[column(max_length = 255, unique = "logs_processor_name_3e149381_uniq")]
    pub name: String,
    pub last_id: Option<i64>,
    pub description: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
```

The `_like` index is the one Django adds on PostgreSQL beside an indexed
text column. zeste has no attribute for it, so it is kept as SQL.

**A foreign key to a model of the same domain** carries a relation
(`#[fk(Family, …)]`). It also gives the target a relation back, under the
name Django gives it by default: `<model>_set`
(`Group::usergrouplink_set()`), or `<model>_<key>_set` when the table has
several keys to the same target (`Location::distance_location_a_set()`).
Rename them to the `related_name` the Django application used. The
relation back is a trait, written beside the key
(`GroupUsergrouplinkSet`). The domain's `lib.rs` re-exports each model's
module whole (`pub use usergrouplink::*;`), so `use users_models::*`
brings the trait into scope.

**A foreign key to another domain** is written by its table's name, and
`unfollowed`: `#[fk(table = "users_user", unfollowed, …)]`. The domains of
a database point to each other, but their crates cannot depend on each
other in both directions. When the code follows such a key, its relation
is declared in a crate that sees both models, and `unfollowed` removed
([Organising an application](crates.md#a-key-that-points-the-other-way)).

**A `parent_id` key to the table itself** makes the model a tree
(`tree = "parent_id"`, which gives `descendants` and `ancestors`), as the
models of django-tree-queries and django-mptt are.

**The keys are typed** ([Primary keys](models/primary-keys.md#typed-keys)):
a model's own key is its alias (`pub id: ProcessorId`, with `key = …`
when it is not an `i64`); a key to a table modelled in the same domain is
that model's alias (`pub family_id: FamilyId`); a key to a table of
another domain, or to a model kept from an earlier apply, is
`zeste::table_key!("users_user")`, the same type. A key stays raw, an
`i64` or the column's type, when no model has its table (`external`),
when it points to another column than the key, or when its type is not
the key's. The serializers and inputs inspect writes use the same types.

**A JSON column** (`jsonb`, `json`) is any JSON, `Json`, with a comment
that says how to type it:

```rust
    // any JSON: type it, Json<T> with #[zeste::json] on T (zeste inspect json TABLE.COLUMN drafts T)
    pub stats: Json,
```

`zeste inspect json TABLE.COLUMN` reads the column's rows (`--sample N`:
the first N) and prints a draft of `T`: a `#[zeste::json]` struct per
object, a field per key, its type from the values (`i64`, `f64`,
`String`, `bool`, `Vec<…>`, a nested struct; `Json` where the values
are of several kinds), `Option` where some rows lack the key, a map when
the keys are many and their values alike, and the counts as doc
comments. Edit it (the keys of other models are `i64`s in the draft:
make them `StorageId`s), put it in the model, then `zeste dbcheck` reads
every row as it ([The command line](cli.md)).

**Columns that look like one translated field** (`title_fr`,
`title_en`, `title_es`: django-modeltranslation's) are written as they
are, each a field, with the proposal above the first, and in the plan's
header:

```rust
    // zeste inspect: title_fr, title_en, title_es could be one translated field: `#[i18n] title` (zeste's feature `i18n`; the book, "Translated fields")
    #[column(max_length = 200)]
    pub title_fr: String,
```

A group is two columns or more of one base and a language code each
(`fr`, `pt_br`), of one type, without a key, a default or a uniqueness,
at most one of them not null (the master's), and no column of the
base's own name. Making it one field is yours: zeste's feature `i18n`,
the languages in the workspace (the master first), `#[zeste::i18n]` on
the struct and `#[i18n] title: String` in place of the columns
([Translated fields](models/translated-fields.md)). The columns are the
same, so `zeste check` asks for no migration.

**A model whose fields all have a default** derives `Default`, so that a
test writes a row with only the values it cares about:
`Storage { cvva: "AD1".into(), ..Default::default() }`.

Once everything is written, inspect runs `cargo fmt --all` on the project.
The generated code is formatted as the rest is, and a later `cargo fmt`
changes nothing. Without rustfmt, inspect says so and leaves the files as
written.

### Deletion rules and foreign tables {#deletion-rules-and-foreign-tables}

A key's `on_delete` comes from the database (`ON DELETE CASCADE`). But a
Django database says nothing there: every Django key is `NO ACTION`, and
the rules live in the Python code. The models then need the rules from
that code. You give them with `--rules rules.json`, a file the old
application writes itself (for Django, with the script of
[the Django chapter](django.md#its-deletion-rules)). With it:

- A new model's key whose rule the database does not hold gets the
  file's rule: `#[fk(.., on_delete = cascade, in_code, ..)]`. The database
  key stays as it is, and zeste's deletion applies the rule
  ([Models](models/foreign-keys.md)). Django's `SET_DEFAULT` and `SET(..)`,
  which zeste does not have, are written as the database says, with a note.
- The models **kept** from an earlier apply get it too: their `#[fk(..)]`
  lines are rewritten, and a key that is already right is left as it is.
  So do the `external` keys (to a table no model describes), because their
  target may be a foreign table, which a cascade reaches.

Every apply also writes the **foreign tables**: the tables left out
(`[skip]`) that a deletion of the models' rows reaches. These are the
skipped tables with a key to a modelled table; then, for those whose key
cascades, the skipped tables that point to them, and so on. They go into a
crate of their own, `crates/foreign/foreign-tables`, as
`Table::foreign(..)` values. The crate is rewritten whole by every apply,
and given to the application:

```rust
.foreign_tables(foreign_tables::tables())
```

A modelled table is one of the plan's `[tables]`, or one a model of the
project already describes (its `#[model(table = "…")]`). A table of
`[skip]` that the project models by hand is therefore never foreign: a
deletion starts from it, as from the plan's, and the tables pointing at
it are found.

See [Tables no model describes](inputs.md#tables-no-model-describes) for
what zeste does with them. A table without a primary key of one integer
column cannot be walked: inspect says so, and the database refuses a
deletion that reaches it.

Afterwards, `zeste dbcheck --rules rules.json` compares every key of the
models and of the foreign tables with the file. A rule copied by hand, or
changed in the old application since, shows up.

### The tests inspect writes

The application gets two tests of the models:

- `app/tests/read.rs` reads rows of every table through its model, when
  `ZESTE_INSPECT_SOURCE` names the database.
- `app/tests/copy.rs` also needs `ZESTE_INSPECT_REBUILD`: a server where it
  migrates a schema of its own from nothing. It copies rows of every table
  into it through the models ([`Insert`](api:zeste::query::Insert)), reads them back, and compares
  them. The keys are not checked while it copies (a table's rows may come
  before the rows they point to), which needs a superuser on that server.

## The API {#the-api}

Over the models, inspect writes an API crate per domain. Each model gets a
resource at `/<domain>/<table without its prefix>` (`/catalog/family`),
with the rule of `[api]`, and five actions: list, retrieve, create,
update and delete.

- Its serializer sends every column, generated from the model
  (`#[zeste::serializer(model = M, fields = all, keys = columns)]`): keys
  under their columns' names.
- Its input writes every column the database does not compute itself (a
  generated column, or a key the database gives, are left out), generated
  too (`#[zeste::input(.., fields = all, keys = columns, fk = false)]`,
  [What the model gives](inputs.md#what-the-model-gives)). A text may be
  blank and keeps its spaces (`#[input(allow_blank, keep_spaces)] pub
  name: _`), because Django keeps both. A binary column (`Bytes`) is
  named (`pub signature: _`): an input from the model leaves it out unless
  named, as Django's `BinaryField` is not editable. A column with a
  database default is `optional`: it is left out if the client does not
  send it.
- Its keys are not checked by the input (`fk = false`, its comment says
  why): the round trip of `app/tests/api.rs` writes rows whose targets it
  did not copy. A missing key is still refused, by the database's foreign
  key, as a 400 that names the constraint. Remove `fk = false` to answer
  it with DRF's sentence on the field (`Invalid pk "9" - object does not
  exist.`).
- A Rust `default` moved into a model kept (`#[column(default = …)]`, the
  value a Python default gave) stays: inspect leaves the models it finds
  as they are, but for the rules of their keys.
- Its filters are empty.

A model whose primary key is not an integer, a uuid nor a text has no
resource, because a resource finds its objects by that key in its URL.
The plan lists it in `[api.skip]` with that reason.

Nothing is guessed beyond that. Which fields a client may write, the
filters, the search, the relations sent nested, the rules of each action:
you write them yourself, resource by resource.

With any rule other than `anyone`, nobody can reach the resources until
the application signs its users in (`.auth(..)` in `app()`, see
[Authentication](authentication.md)). The plan cannot know how a
database's users prove who they are.

`app/tests/api.rs` tests the whole API (with axum). A request without
credentials must be refused. Then, signed in as a superuser by an
authenticator of its own, the test lists the rows of each resource in the
database, creates each row again through the API's JSON in a schema
migrated from nothing, changes it, deletes it, and checks it is gone. It
needs `ZESTE_INSPECT_SOURCE` and `ZESTE_INSPECT_REBUILD`, as `copy.rs` does.

## The round trip

When the project is written, each of these checks says that the project
*is* the database:

| What is checked | Command | Expected |
| --- | --- | --- |
| it builds | `cargo build`, `zeste doctor` | nothing to report |
| the migrations | `zeste make`, `zeste check` | a first migration per domain |
| the models are the database | `zeste dbcheck`, `zeste constraints` (on it) | 0 differences |
| the migrations are the models, and the database | `zeste verify --database <empty server> --against <the database>` | the same tables, names and definitions |
| the models read the rows | `ZESTE_INSPECT_SOURCE=… cargo test -p app --test read` | every table read |
| the models write them back | `… ZESTE_INSPECT_REBUILD=… cargo test -p app --test copy` | every row read back the same |
| the API | `… cargo test -p app --test api` | refused without credentials; every row created, changed, deleted |

`verify --against` migrates an empty schema from nothing and compares it
with the database the models were written from: every column, key,
uniqueness, condition, index, default, type and function, by name and by
definition. The server it migrates needs the extensions the database has.

On the database of a real Django application (261 tables, used by Django
and by two other services), this gave 260 models in 26 domains and 37
migrations, with 0 differences at each step. The rows of every table were
read, and 33,882 of them written back the same. The 259 resources created,
changed and deleted 1,052 rows.

What is left to do then is the takeover
([Migrations](migrations.md#taking-over-a-database)): record the
migrations on the database (`zeste migrate --fake`), then change it
through them.

An enumerated type in `[objects]` is written as a Rust enum in its
domain's `enums.rs`, a variant per label, each label and the type's name
said (`#[enum_type(name = "order_status")]`, `#[choice("PRV")]`); its
columns are of that enum ([`EnumType`](models/custom-types.md#enum-types)).
Labels have no French or English words in the database: the labels of
the OpenAPI document are the variants' names until you write them.

## What is not modelled

Views, triggers, partitioned tables, sequences that are not a key's, and
schemas other than the one inspected (`--schema`, `public` by default).
The plan's header lists what the schema has of them.

A `bigserial` key is modelled: the database numbers it, as it does an
identity, so the model has a plain `id`. Another column that takes its
values from a sequence keeps its default, `nextval(..)`, and inspect says
it: no migration makes the sequence, so write its `CREATE SEQUENCE` in the
first one.

zeste's own tables are left out: `zeste_migrations`, and every table named
`zeste_…`, such as `zeste_audit` of the [audit log](audit.md) or `zeste_mail`
of the [mail](mail.md). Their plugins model them. A prefix `zeste` is not a
domain, because its crates would be named like zeste's own.

## Reference

### Options

```bash
zeste inspect [URL] [--schema S]                    # the plan, on standard output
zeste inspect [URL] --update PLAN                   # the plan brought up to date, in place
zeste inspect [URL] --apply PLAN [--rules FILE]     # the models, in the project
zeste inspect [URL] --apply PLAN --new FOLDER [--web axum|actix] [--zeste PATH | --zeste-git URL] [--title T]
zeste inspect json TABLE.COLUMN [--sample N]        # a draft of a JSON column's type (DATABASE_URL)
```

| Option | Means |
| --- | --- |
| `URL` | the database; by default `DATABASE_URL`, or the project's `.env` |
| `--schema S` | the schema to read (`public`) |
| `--update PLAN` | rewrites the plan from the database, keeping its decisions |
| `--apply PLAN` | writes the models, the API and the tests the plan says |
| `--new FOLDER` | with `--apply`: a new project in this folder, as `zeste new` makes it |
| `--web`, `--zeste`, `--zeste-git`, `--title` | with `--new`: as for `zeste new` |
| `--rules FILE` | with `--apply`: the deletion rules the database does not hold |

### The plan's sections

| Section | Entry | Means |
| --- | --- | --- |
| `[domains]` | `prefix = "domain"` | the domain of the tables with this prefix |
| `[databases]` | `domain = "name"` | the domain's tables are in this database, only read ([Another database](#another-database)) |
| `[extensions]` | `name = ["domain", …]` | the domains whose first migration creates the extension |
| `[objects]` | `"name(args)" = "domain"` | the domain that creates this type, function or configuration |
| `[tables]` | `table = "Struct"` | the table is modelled as `Struct`, in its prefix's domain |
| `[tables]` | `table = { model = "…", domain = "…", m2m = "Model.relation" }` | the same, in another domain, or as a link table |
| `[skip]` | `name = "why"` | a table, an extension or an object left out |
| `[api]` | `rule = "…"` | `superuser`, `staff`, `authenticated`, `anyone`, or `none` for no API |
| `[api.skip]` | `table = "why"` | a modelled table without a resource |

### The environment of the tests

| Variable | Used by | Is |
| --- | --- | --- |
| `ZESTE_INSPECT_SOURCE` | `read.rs`, `copy.rs`, `api.rs` | the database the models were written from |
| `ZESTE_INSPECT_SOURCE_LEGACY` | `legacy-models/tests/read.rs` | the same, for the models of the database `legacy` (`[databases]`) |
| `ZESTE_INSPECT_REBUILD` | `copy.rs`, `api.rs` | a server where a schema is migrated from nothing; `copy.rs` needs a superuser there |
