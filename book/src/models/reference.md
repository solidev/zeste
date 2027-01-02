# Reference

Every attribute of a model, and every key, in tables. The other pages of
this chapter explain them with examples; the links lead there.

## Django's `Meta` options and their equivalents

| Django | zeste |
| --- | --- |
| `db_table` | `#[model(table = "…")]` (required) |
| a field with `primary_key=True` | the field `id`, or `#[model(pk = "…")]` ([Primary keys](primary-keys.md)) |
| `ordering` | none on the model: a resource's `#[ordering(.., default("…"))]` ([Filters](../filters.md)), or an `order_by` in a scope |
| `unique_together`, `UniqueConstraint` | `#[unique(on(a, b))]` ([Indexes and constraints](constraints.md#unique-together)) |
| `UniqueConstraint(condition=Q(…))` | `#[unique(on(a, b), where = "…", index)]` ([Indexes and constraints](constraints.md#a-unique-index-partial-or-not)) |
| `indexes`, `Index` | `#[index(on(a, b))]`, or `#[index(name, sql)]` |
| `constraints`, `CheckConstraint` | `#[check(name = "…", sql = "…")]` |
| `abstract = True` | [`zeste::field_group!`] and [`#[zeste::with_fields(..)]`](api:zeste::with_fields) ([Sharing fields](field-groups.md)) |
| a custom default manager | `#[model(scoped)]` and the model's own scopes ([Scopes](scopes.md)) |
| `using`, database routers | `#[model(database = "…")]` ([Databases](../databases.md)) |
| `help_text` | the field's doc comment |
| `verbose_name`, `verbose_name_plural` | none |
| `get_latest_by`, `default_related_name`, `permissions` | none |

## Django's field options and their equivalents

| Django | zeste |
| --- | --- |
| `null=True` | `Option<T>` ([Fields](fields.md#null-is-option)) |
| `blank=True` | the [input](../inputs.md)'s business |
| `max_length=` | `#[column(max_length = n)]` |
| `db_default=` | `#[column(db_default = "SQL")]` ([Column options](column-options.md#db_default-the-databases-default)) |
| `default=` | `#[column(default = value)]`, a Rust value the generated inputs write ([Column options](column-options.md#default-a-value-for-the-inputs)) |
| `unique=True` | `#[column(unique)]` |
| `db_index=True` | `#[column(index)]` |
| `choices=` | the input's `choices(..)`, or an enum ([Types of your own](custom-types.md)) |
| `db_column=` | none: the field is named as the column |
| `editable=False` | leave the field out of the input |
| `auto_now`, `auto_now_add` | the [`Tracking`](api:zeste::behaviours::Tracking) behaviour ([Behaviours and hooks](behaviours-and-hooks.md)) |
| `GeneratedField` | `#[column(generated = "SQL")]` |

## `#[model(..)]`

| Key | Meaning |
| --- | --- |
| `table = "…"` | the table's name (required) |
| `pk = "…"` | the field of the primary key, when it is not `id` |
| `manual_key` | the inserts give the key: no identity |
| `key_name = "…"` | the name of the primary key's constraint, when it is not `<table>_pkey` |
| `key = Uuid` | the raw type of a typed key (`pub id: NoteId`), an `i64` by default ([Primary keys](primary-keys.md#a-key-that-is-a-uuid)) |
| `prefix = "…"` | its keys are sent with this prefix (`stor`: `"stor_10"`), and read only with it ([Primary keys](primary-keys.md#keys-sent-with-a-prefix)) |
| `tree = "…"` | the column of the parent: the model is a [tree](trees.md) |
| `scoped` | no default query: [`Query::new()`](api:zeste::query::Query::new) does not compile ([Scopes](scopes.md)) |
| `database = "…"` | the database the table is in, by the name the application gives it |
| `elsewhere` | the table is another crate's, which this one cannot name: not in `schema()`, given to the domain with `.elsewhere::<M>()`, compared by `zeste check` ([Foreign keys](foreign-keys.md#elsewhere)) |
| `behaviours(A, B)` | what every write of the model runs on its statement |
| `hooks(A, B)` | what every write of an object runs after it (or before a deletion), in this order |
| `grants(target = M, levels = L, ..)` | the model is a table of grants on `M`'s objects: `M::granted(user, level)`; `key = …`, `user = …`, `group = …` name its columns when they are not found; `inherits(parent = P, by = column, [A, B] => C, ..)`; `down`, `down(cut = column, keeps = [A])`: the grants walk `M`'s tree ([Per object](../permissions-objects.md#down-a-tree)) |

## `#[column(..)]`

| Key | Meaning |
| --- | --- |
| `max_length = 200` | the length of a text: `character varying(200)` |
| `format = "email"` | what the value is, for the inputs, the outputs and the document: `email`, `uri`, `money-cents` ([the formats](column-options.md#format)) |
| `db_default = "'open'"` | the column's default, in SQL |
| `default = Status::Open` | a Rust value, what a generated input writes on a creation |
| `unique`, `unique = "…"` | the column is unique; with a name, the constraint's name |
| `index`, `index = "…"` | the column is indexed; with a name, the index's name |
| `sql = "geometry(Point,4326)"` | the SQL type, when zeste cannot tell it |
| `read = "ST_AsGeoJSON({})::jsonb"` | the SQL the column is read through, `{}` being the column |
| `generated = "md5(params::text)"` | a generated column (`GENERATED ALWAYS AS (…) STORED`) |

## Rust types and SQL types

| Rust | PostgreSQL | Needs `sql = …` |
| --- | --- | --- |
| `i64`, `i32`, `i16` | `bigint`, `integer`, `smallint` | |
| a model's key (`StationId`), [`zeste::table_key!("…")`](api:zeste::table_key!) | the raw key's (`bigint`, `uuid`, …), the target's for a foreign key | |
| `f64`, `f32` | `double precision`, `real` | |
| `bool` | `boolean` | |
| `String` | `text`, or `character varying(n)` with `max_length` | |
| `jiff::civil::Date` | `date` | |
| `jiff::Timestamp` | `timestamp with time zone` | |
| `jiff::civil::DateTime` | `timestamp without time zone` | |
| `jiff::civil::Time` | `time without time zone` | |
| [`zeste::db::types::Interval`] | `interval` | |
| `Json<T>` (`#[zeste::json]` on `T`), `Json` (any JSON) | `jsonb` | a column of `serde_json::Value` is refused |
| [`zeste::db::types::File`] | `text`, or `character varying(n)` with `max_length` | |
| [`zeste::db::types::Bytes`] | `bytea` | a column of `Vec<u8>` is refused |
| `Vec<T>` | `T[]` | |
| `Option<T>` | `T`, nullable | |
| [`zeste::db::types::Decimal`] | `numeric(p, s)` | yes |
| [`zeste::db::types::Inet`] | `inet` | yes |
| [`zeste::db::geo::Point`], [`Polygon`](api:zeste::db::geo::Polygon), [`MultiPolygon`](api:zeste::db::geo::MultiPolygon), [`Geometry`](api:zeste::db::geo::Geometry), [`Shape`](api:zeste::db::geo::Shape) | PostGIS types | yes |
| [`zeste::db::types::Vector`] | `vector(n)`, `vector` | yes |
| [`zeste::db::types::HalfVec`] | `halfvec(n)`, `halfvec` | yes |
| [`zeste::db::types::TsVector`] | `tsvector` | yes |
| an enum with [`#[derive(EnumType)]`](api:derive@zeste::EnumType) | its enumerated type (`driver_grade`) | |
| [`zeste::db::types::EnumValue`] | any enumerated type, untyped | yes |
| an enum of choices ([`TextChoices`](api:trait@zeste::TextChoices)) | `character varying(n)` with `max_length` | |
| a type of your own, with `max_length` | `character varying(n)` | |
| any other type of your own | any | yes ([Types of your own](custom-types.md)) |

## `#[fk(..)]`

| Key | Meaning |
| --- | --- |
| `Target` (first) | the model the key points to; the field is its typed key (`StationId`) or a raw one ([Foreign keys](foreign-keys.md#typed-and-raw-keys)) |
| `name = relation` | the relation's name, when it is not the field without `_id` |
| `reverse = relation` | the relation the target gets back, as a trait to import ([Relations](relations.md#on-the-key-reverse--)) |
| `on_delete = …` | `cascade`, `set_null` or `restrict`; `no_action`, or without it, the deletion is refused while the row points to it |
| `in_code` | the rule is applied by zeste's deletions, not by the database |
| `deferred` | the key is checked at commit (`DEFERRABLE INITIALLY DEFERRED`) |
| `unindexed` | no index for the key |
| `constraint = "…"`, `index = "…"` | the names the constraint and its index already have ([Migrations](../migrations.md#names)) |
| `table = "…"` (first), `key = "…"` | a key to a table this crate cannot name ([Organising an application](../crates.md#domains-in-an-order)); the field is [`zeste::table_key!("…")`](api:zeste::table_key!), which `zeste check` holds to the table ([Foreign keys](foreign-keys.md#key-table)) |
| `external` | with `table`: the table has no model in the application |
| `unfollowed` | with `table`: no relation follows the key ([models written from a database](../inspect.md)) |
| `prefix = "…"` | with `table`: the prefix of the target's keys, which this key is sent with; `zeste check` compares it with the target's |

## `#[reverse(..)]` and `#[m2m(..)]`

| Attribute | Keys |
| --- | --- |
| `#[reverse(..)]` | `name`, `model`, `fk = "<column of the other table>"`: the relation back along a key `#[fk(Self)]` of `model`. Along a key declared by its table, the relation and its way back are declared apart, [`zeste::relations!`] ([Relations](relations.md#a-key-declared-by-its-table-back)) |
| `#[m2m(..)]` | `name`, `model`, `through = "<link table>"`, `from = "<its column to this model>"`, `to = "<its column to the target>"`; `reverse = <name>` gives the target the relation back, through the same table |

## `#[index(..)]`, `#[unique(..)]`, `#[check(..)]`

| Attribute | Keys |
| --- | --- |
| `#[index(..)]` | `on(columns)`, or `sql = "…"` (what follows `ON <table>`) with `name = "…"`; `unique` (with `sql` only); `name = "…"` |
| `#[unique(..)]` | `on(columns)`, `name = "…"`, `nulls_not_distinct`; `index` (a unique index, not a constraint), `where = "…"` (its condition, with `index`), `variant = Name` (its variant of `<Model>Unique`) |
| `#[check(..)]` | `name = "…"` and `sql = "…"`, both required |

## `#[zeste::i18n]` and `#[i18n]`

| Attribute | Keys |
| --- | --- |
| `#[zeste::i18n]` | above the derives: each `#[i18n]` field is a column per language of `[workspace.metadata.zeste] languages` ([Translated fields](translated-fields.md)) |
| `#[zeste::i18n(status)]` | the same, and a typed JSON column `i18n_<code>` per language but the master: each field's translation status |
| `#[i18n]` | on a `String`, an `Option<String>` or a `TsVector` field |

## Names zeste gives

| Object | Name |
| --- | --- |
| primary key | `<table>_pkey` |
| unique column | `<table>_<column>_key` |
| unique together | `<table>_<col1>_<col2>_key` |
| index | `<table>_<columns>_idx` |
| foreign key | `<table>_<column>_fkey`, and its index `<table>_<column>_idx` |
| check | the `name` you give |

## What the derive generates

For a model `Station` with a column `city` and a relation `region`:

| Item | What it is |
| --- | --- |
| `StationId` | the model's key, when the key field names it (`pub id: StationId`): [`Id<TableKey<HASH, i64>>`](api:zeste::db::Id), the key of the table `network_station` ([Primary keys](primary-keys.md#typed-keys)) |
| `Station::city()` | a [`Path<String>`](api:zeste::query::Path) to the column; a path has its field's type, `Path<i32>` for an `i32` field |
| `Station::region()` | a path to the related model, from which its columns are reached |
| `StationPath` | the type of a path that ends at a `Station`; it has `any`, `count`, `rows` and `filter` for a many relation ([Queries](../queries/aggregates.md)) |
| `STATION_REGION` | the relation's *hop*, `<MODEL>_<RELATION>`: what loaders and [`db.link`](api:zeste::db::Db::link) take |
| `StationColumn` | an enum with a variant per written column, for `update` |
| `StationDepartures`, `StationPathDepartures` | the traits a `reverse = departures` on another model gives (`<Target><Relation>`) |
| `Region::subtree()` and the other tree functions | only with `tree` ([Trees](trees.md)) |
| `insert`, `save`, `update`, `refresh`, `delete`, `delete_cascade` | the [object writes](writing.md) |

A field whose name is a Rust keyword, `r#type`, is the column `type` and
the path `Model::type_()`.

## Error messages of the derive

| Mistake | Message |
| --- | --- |
| an unknown key in `#[model(..)]` | ``unknown key: expected `table`, `pk`, `tree`, `database`, `scoped`, `manual_key`, `key_name`, `prefix`, `key`, `behaviours`, `hooks` or `grants(..)` `` |
| an unknown key in `#[column(..)]` | ``unknown key: expected `max_length`, `format`, `sql`, `default`, `db_default`, `unique`, `index`, `read`, `generated` or `spatial_index` `` |
| `#[column(primary_key)]` | ``the primary key is said on the model, not on its column: `#[model(pk = "siren")]`, and `manual_key` when the application gives its values`` |
| a type zeste does not know, without `sql` nor `max_length` | ``cannot tell the SQL type of `Cover` ``, with a note: the `sql`, a text's length, or `EnumType` |
| a foreign key field not ending in `_id` | ``a foreign key field is named `<relation>_id`, or the relation is given: #[fk(Target, name = relation)]`` |
| a column name in `on(..)` that does not exist | ``the model has no column `nope` `` |
| `Query::new()` on a scoped model | ``` `Loan` is a scoped model: it has no default query ``` |
| a reverse relation used without its trait | ``no associated function or constant named `departures` found``, with a hint naming the trait to import |
| `#[index]` with both `on` and `sql`, or neither; `sql` without `name`; `unique` with `on(..)` | a sentence at the attribute that says which form to write |
| `#[unique(.., where = "…")]` without `index` | ``a unique with a condition is a partial unique index, which a constraint cannot be: add `index` `` |
| two uniques of the same variant of `<Model>Unique` | ``two uniques of `Zone` are the variant `ZoneUnique::StorageIdCode`: name one with `variant = …` `` |
| `#[check]` without `name` or `sql` | the key that is missing |
| `read = "…"` without `{}` | `` `read` is an SQL template: `{}` stands for the column `` |
| a column and a relation of the same name, two relations of the same name | `` `x` is both a column and a relation ``, `` two relations are named `x`: give one of them another `name` `` |
| `#[model(tree = "parent")]` without the field | ``the model has no `parent` field for its tree's parent`` |
| a text key without `manual_key` | ``zeste makes only integer and uuid keys, and `code` is `…`: give it yourself, #[model(manual_key)]`` |
| `on_delete = set_null` on a key that is not an `Option` | ``` `on_delete = set_null` needs a nullable key: make the field an `Option` ``` |

[Compile errors](../errors.md) has the messages frozen by zeste's tests.
