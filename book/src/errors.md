# Compile errors

Most mistakes that Django finds at the first request are compile errors
in zeste ([What zeste checks, and when](contract.md)). A derive cannot
always say what is wrong in the compiler's own words, so zeste writes its
own sentence, at the attribute or the name that is wrong. This page lists
those sentences, grouped by what you were writing, with what to do.

Each one is frozen: zeste's tests build every case and hold the message to
the text below (`crates/zeste/tests/errors.rs`, which builds zeste-auth's too). A message that changes is
seen there first.

The compiler frames each sentence as usual (`error[E0080]: evaluation
panicked: …`, or `error[E0277]: …`), and points at the place:

```text
error[E0080]: evaluation panicked: `hide(borower)`: `borower` is not a field of the resource's output
  --> crates/lending/lending-api/src/loans/views.rs:36:52
   |
36 | #[mode(LoanMode::Own, query = Loan::of(user), hide(borower))]
   |                                                    ^^^^^^^ evaluation of `loans::views::_` failed here
```

Below, only zeste's sentence is given, with the names of the case it was
frozen on.

## Models

| The error says | What to do |
| --- | --- |
| `on_delete = set_null` needs a nullable key: make the field an `Option` | a key that may lose its target holds a null: `Option<StationId>` |
| zeste makes only integer and uuid keys, and `code` is `text`: give it yourself, #[model(manual_key)] | a text key is given by the code, not by the database ([Primary keys](models/primary-keys.md)) |
| `f64` cannot be a primary key | a key is an integer, a [`Uuid`](api:zeste::db::types::Uuid) or a `String` ([Primary keys](models/primary-keys.md)) |
| a prefix is lowercase letters and digits, beginning with a letter (`stor`): its keys are sent as `stor_10` | `#[model(prefix = "stor")]` ([Primary keys](models/primary-keys.md#keys-sent-with-a-prefix)) |
| `default` is a Rust value; `"'open'"` is SQL: write `db_default = "'open'"` | `default` is Django's `default=`, a Rust value; the SQL one is `db_default` ([Column options](models/column-options.md#default-a-value-for-the-inputs)) |
| the model has no `parent` field for its tree's parent | `#[model(tree = "…")]` names a field of the model ([Trees](models/trees.md)) |
| the levels of `FolderLevel` go round: `Owner` → `Write` → `Read` → `Owner`; a level brings those below it, never itself back | a level brings those below it ([Per object](permissions-objects.md)) |
| `Writ` is not a level of `FolderLevel` | the arrows of `#[levels(implies(..))]` name the enum's variants |
| levels say what each brings: #[levels(chain)] (each brings the ones after it) or #[levels(implies(Admin => [Write], ..))] | say it on the enum |
| a grants table has a column of its levels, `FolderLevel` | `grants(levels = L)`: a column of type `L` ([Per object](permissions-objects.md#the-grants-modelgrants)) |
| a grants table has a key to `Folder`: #[fk(Folder)] on its column | `grants(target = M)`: a foreign key to `M` |
| a grants table says who holds a grant: a `user_id` or a `group_id` column (or `user = …`, `group = …`) | one of them at least |
| `DateTime<Utc>` is chrono's: zeste's dates and times are jiff's, write `Timestamp` (zeste::db::jiff::Timestamp) | the same for `NaiveDate` (`Date`), `NaiveDateTime` (`DateTime`), `NaiveTime` (`Time`), in a model, a serializer, an input, a filter, a row or an action's parameters ([Fields](models/fields.md#dates-and-times)) |
| the table of `ArticleKey` is another crate's (`elsewhere`): it is not in this crate's `schema()` | its own crate creates that table: give the model to the domain, `.elsewhere::<ArticleKey>()` ([Foreign keys](models/foreign-keys.md#elsewhere)) |
| `Article` does not say that its table is another crate's | `.elsewhere::<M>()` takes a model `#[model(.., elsewhere)]`; a crate's own is listed in `schema()` |
| `zeste::behaviours::tracking` needs zeste's feature `behaviours`: `zeste = { workspace = true, features = ["behaviours"] }` | the crate's `Cargo.toml` lacks the feature. It may still build in the workspace, where another crate turns it on: `cargo check -p <the crate>` shows it ([Behaviours](behaviours.md)) |
| a binary column is `Bytes` (zeste::db::types::Bytes), not `Vec<u8>`, which is an array of numbers | a `bytea` column is spelt [`Bytes`](api:zeste::db::types::Bytes) ([Fields](models/fields.md#bytes)) |

## Keys of another table

A typed key ([Primary keys](models/primary-keys.md#typed-keys)) holds the
keys of one table. Given for another table's, it is the compiler's own
error, not a sentence of zeste's: the types name the tables by a number,
their names hashed (`zeste::query::table_hash("network_station")` is
`11418860347264034834`). The line the compiler points at says which
keys were mixed. The cases are frozen on the tables `network_station`
(`11418860347264034834`), `fleet_wagon` (`9871827677836208860`),
`accounts_user` (`10122216736221134105`) and `accounts_group`
(`8842442815451591705`).

| The error says | What to do |
| --- | --- |
| expected `11418860347264034834`, found `9871827677836208860` | a wagon's key given for a station's (`journey.origin_id = wagon.id`): give a station's |
| can't compare [`Id<TableKey<11418860347264034834, i64>>`](api:zeste::db::Id) with `Id<TableKey<9871827677836208860, i64>>` | two tables' keys compared as values (`station.id == wagon.id`) |
| a `Id<TableKey<11418860347264034834, i64>>` column cannot be compared with `zeste::prelude::Path<Id<TableKey<9871827677836208860, i64>>>` | the same, as columns in a query (`Journey::origin_id().eq(Wagon::id())`) |
| a `Id<TableKey<11418860347264034834, i64>>` column cannot be compared with `Id<TableKey<9871827677836208860, i64>>` | a column compared with another table's key, as a value (`Station::id().eq(wagon.id)`) |
| expected `10122216736221134105`, found `9871827677836208860` | a key declared by its table's name (`zeste::table_key!("accounts_user")`) is that table's: a user's key, not a wagon's |
| `Id<TableKey<9871827677836208860, i64>>` is not a `Id<TableKey<11418860347264034834, i64>>`, nor the raw key one holds | a loader, a link or a tree given another table's keys (wagons' keys to load stations); for `db.link`, the two keys given the wrong way round |
| `Id<TableKey<11418860347264034834, i64>>` is not where a walk of `Region` starts | `Region::subtree(station.id)`: a walk starts from the model's keys, another walk of it, or a query of its keys ([Trees](models/trees.md)) |
| a key is written with its model's alias (`StationId`, which the derive makes beside the model) or, where the model cannot be seen, `zeste::table_key!("table")`: not as an `Id<…>` | a model's field written `Id<Station>`: write `StationId`. The compiler adds its own sentence on the struct, `` `Station` is not what an `Id` is typed by: name a model's key (`StationId`) or a table's (`zeste::table_key!("network_station")`) ``, once per derive |

A raw key (`3`, an `i64` read elsewhere) is accepted wherever zeste takes
a key: what is refused is a key typed for another table. A key that must
cross on purpose does it with `Id::new` and `.into_raw()`.

## Relations between domains {#relations}

A relation along a key declared by its table, declared where both models
are seen ([Organising an application](crates.md#a-key-that-points-the-other-way)).
Frozen in `crates/zeste-core/src/relation_checks.rs`, on a `Station` whose
`manager_id` is `#[fk(table = "accounts_user")]`, and a `User`.

| The error says | What to do |
| --- | --- |
| `Station` has no key of this name declared by its table: a relation's `key` is a field of `from` with #[fk(table = "…")] | `key` misspelt, or a key `#[fk(Region, ..)]`, which has its relation already (`name = …`, `reverse = …` there) |
| `Station.manager_id` points to another table than `Group`'s: `to` is the model whose table its #[fk(table = "…")] names | the relation's `to` (`-> Group`) is the model of the key's table: `-> User` |
| `Station` has a `name` of its own (a column, a relation, a method of its paths): give the relation another `name` | the model's own `name` would hide the relation's: another name (`as manager`) |
| `User` has a `count` of its own (a column, a relation, a method of its paths): give the relation back another name | the same of `back` |
| `StationManager` is the name of a trait the relation gives (`StationManager`, `StationPathManager`…): name the struct `StationManagerRelation` | with `#[derive(zeste::Relation)]`, the struct is the relation's name for its list; the traits take the others |
| a relation is declared on a unit struct: `pub struct StationManagerRelation;` | the derive is on a struct without fields |
| expected `as <relation>`: `Resto.location_id -> Location as location, back restos;` | a line of [`zeste::relations!`] names its relation |
| a key declared by its table is followed by a relation declared where both models are seen: `zeste::relations! { <Model>.<key> -> <Target> as <name>, back <name>; }`, listed in `app()` | a `forward = …` in `#[reverse(..)]`, or a key by table used as a relation: declare the relation apart, with `zeste::relations!` |

What the compiler cannot see, `zeste check` says: a key by table that no
listed relation follows, one followed twice, one said `unfollowed` that a
relation follows ([Organising an application](crates.md#how-names-are-checked)).

## Choices

| The error says | What to do |
| --- | --- |
| a `ReservationStatus` column cannot be compared with `&str` | compare with a variant: `status().eq(ReservationStatus::Booked)` |
| an array of `Tag` is compared with its choices, not with `&str` | `overlaps` and `contains` on an array of choices take variants: `tags().overlaps([Tag::Red])` |
| a choice says its value: #[choice("value", "Label")] (the label is optional), or #[choice(other)] on the variant that keeps the other values | each variant of a [`TextChoices`](api:trait@zeste::TextChoices) has its `#[choice(..)]` |
| two choices of `Status` have the same value | two variants cannot be read from the same text |
| the variant that keeps the other values holds them: `Other(String)` | `#[choice(other)]` goes on a variant with one `String` |
| cannot tell the SQL type of `Status` | a column of a type of yours says its SQL: a text's length for an enum of choices (`#[column(max_length = 10)]`), `#[derive(EnumType)]` for a PostgreSQL enumerated type, or `#[column(sql = "…")]` |
| a PostgreSQL enumerated type holds only its labels: no variant keeps other values | an [`EnumType`](models/custom-types.md#enum-types) has no `#[choice(other)]`: the database refuses other values; keep them with `TextChoices` on a text |
| a label of a PostgreSQL enumerated type is 63 bytes at most | PostgreSQL cuts longer labels: shorten it |
| the name of an enumerated type is a lower-case identifier of 63 bytes at most | `#[enum_type(name = "record_status")]` |

## Serializers and nested fields

| The error says | What to do |
| --- | --- |
| an annotated field cannot read a `i64` as a `i32` | a count, a sum of integers is an `i64`: the field is an `Option<i64>` ([Serializers](serializers.md)) |
| an annotated field cannot read a `std::string::String` as a `i64` | the field's type is the expression's |
| `fields(..)` of `region_details` names `nmae`: RegionOut has no such field | `fields(..)` and `allow(..)` of `#[nested]` name fields of the nested serializer, as they are sent (`parent`, not `parent_id`) |
| `allow(..)` of `region_details` names `parnet`: RegionOut has no such field | the same, for `allow(..)` |
| `group = "…"` is now `group("…", …)`, as in a rule | `readable(group("drivers_*"))` |

## Fields from the model {#fields-from-the-model}

What `#[zeste::serializer]` says ([Serializers](serializers.md#fields-from-the-model)):

| The error says | What to do |
| --- | --- |
| `exclude(..)` names `nmae`: `Brand` has no such column | the lists name the model's columns, as they are sent |
| `fields(..)` names `producer_id`: it is sent as `producer`; name it so, or say `keys = columns` | a key is named by its relation, as `?fields=` names it |
| `exclude(..)` goes with `fields = all` | `exclude` takes columns out of all of them; with `fields(..)`, leave them out of the list |
| `fields` is said twice: `fields = all`, or `fields(..)` | one of them |
| `code` is excluded and written: remove one | a field written in the struct is sent: do not also exclude it |
| `mandatory(..)` names `code`: not a field of `BrandOut` | `mandatory(..)` names a field the serializer has, generated or written |
| `nmae` is not a column of `Brand`: a field of another kind says so (`#[annotated]`, `#[computed]`, `#[nested]`…), or `column = …` names the column | a field written with a column's name replaces it; any other field says what it is |
| `_` takes a column's type: this field is of another kind, its type is written | `_` is for a field over a column |
| `times = local`: `Brand` has no `Timestamp` column | nothing to format: remove it |
| `#[zeste::serializer]` derives `Debug`, `Clone` and `Serializer` itself: remove them from `#[derive(..)]` | the attribute writes them; other derives go below it |
| cannot find macro `Brand` in this scope | the compiler's: `model = …` names a model, whose derive writes a macro of its name; `use` it, or name it by its path |

What `#[zeste::input]` adds ([Inputs](inputs.md#what-the-model-gives)), and
what a resource that creates checks ([Required columns](inputs.md#required-columns)):

| The error says | What to do |
| --- | --- |
| `id` is not written by an input: the model's key, a generated column or one read through SQL | leave it out of `fields(..)`; a key the application gives is `#[model(manual_key)]` |
| `note` is not a column of `Brand`: a field that writes none says so (`skip`, `m2m = …`), or `column = …` names the column | a field written with a column's name replaces it; any other field says what it writes |
| `_` takes a column's type: this field writes no column of its name, its type is written | `_` is for a field over a column |
| `#[zeste::input]` derives `Debug` and `Input` itself: remove them from `#[derive(..)]` | the attribute writes them |
| a creation of `Loan` needs `borrower_id` (NOT NULL, no default), and neither the resource's input nor a behaviour writes it: write it in the input, give the column a `db_default`, or say that the hooks write it, `hooks_write(borrower)` | the `INSERT` would fail in the database: one of the three |
| `created` is written by a behaviour of `Brand` or of its resource: leave it out of the input, `exclude(created)` | a client must not send what a behaviour writes on every creation (its `WRITES`; Django's `auto_now`) |
| `hooks_write(..)` names `nmae`: `Loan` has no such column | the columns, by their names as sent (`borrower` for `borrower_id`) |
| `hooks_write(..)` names `code`, which `StationIn` writes | the input writes it: remove it from `hooks_write(..)` |
| `hooks_write(..)` says which columns the hooks write: add `hooks` and write them in `Writes::creating` | `hooks_write(..)` goes with `hooks` |

## Resources, rules and modes

| The error says | What to do |
| --- | --- |
| `hide(nmae)`: `nmae` is not a field of the resource's output | `hide(..)` names fields of the resource's `out`, as they are sent |
| `hide(region_details.nmae)`: `nmae` is not a field of `region_details` | a path in `hide(..)` is checked to its end, through each nested serializer |
| `hide(region_detials.name)`: `region_detials` is not a field of the resource's output | the first name of the path is a field of the output |
| `StationOut` has no nested field of that name | said with the line above: the name is not a nested field |
| `nmae` is not an ordering name: the default orders by names of `by(..)` or `hidden(..)` (id, name) | `default(..)` of `#[ordering]` uses names that `by(..)` or `hidden(..)` give |
| a rule of `TagResource` names `remove_logo`: the resource has no such action (its operations, its `#[actions]`, its behaviours' actions) | an action of `actions(..)` in a rule exists: an operation, a method of `#[actions]`, or a behaviour's action |
| `lsit` is not an action of `RegionResource` (its operations, its `#[actions]`, its behaviours' actions) | [`action_is!(ctx, Resource, "…")`](api:zeste::action_is!) takes the names of the resource's actions ([Permissions](permissions.md)) |
| `remove` is not an operation: `without(..)` takes list, retrieve, create, update, partial_update or destroy | `without(..)` names operations |
| `TagResource` has no `delete`: it has no destroy to take away | `without(destroy)` on a resource without `delete` takes nothing away |
| `TagResource` has no `input`: it has no create to take away | the same for a creation |
| `TagResource`'s input is used by no operation: `without(..)` takes away create, update and partial_update. Remove `input`, or keep one of them | an input that nothing uses is a mistake |
| a rule of `TagResource` names `create`, which `without(..)` takes away | a rule cannot allow an operation the resource does not have |

## Pagination {#pagination}

A resource's `pagination`, `count`, `max_rows` and `walk`, and the orderings of
a resource read by a cursor ([Pagination](pagination.md)).

| The error says | What to do |
| --- | --- |
| a cursor follows columns: this ordering name orders by a value computed (an aggregate, an annotation, an expression) or through a relation to many | each name of `#[ordering(by(..))]` of a cursor resource is a column of the model, or of a model its keys point to ([What a cursor can follow](pagination.md#what-a-cursor-can-follow)); or paginate it by pages |
| a cursor cannot hold this ordering name's value: its column is of a type a cursor has no kind for | the ordering name of a cursor resource is a column of a type a cursor holds: integers, numbers, numerics, booleans, texts, choices, PostgreSQL enums, dates, timestamps, uuids, keys of those, nullable or not ([What a cursor can follow](pagination.md#what-a-cursor-can-follow)); not an array, a geometry, JSON or a type of your own: order by another column, or paginate it by pages or by limit and offset |
| unknown pagination `keyset`: expected `pages`, `limit_offset`, `cursor` or `none` | `pagination = pages`, `limit_offset`, `cursor` or `none` |
| unknown count `approximate`: expected `exact`, `estimate` or `none` | `count = exact`, `estimate` or `none` |
| a cursor does not count its rows: `count` is for `pagination = pages` or `limit_offset` | remove `count` from a cursor resource |
| `pagination = none` answers every row: say how many at most, `max_rows = 500` | a list without pagination says the most rows it answers ([No pagination](pagination.md#none)) |
| `max_rows` caps a list without pagination, and this one is paginated by `pages`: remove `max_rows`, or say `pagination = none` | `max_rows` is for `pagination = none` (or the application's default none) |
| a list without pagination answers every row and counts none: `count` is for `pagination = pages` or `limit_offset` | remove `count` from a resource without pagination |
| `walk = "300"` is not a time: write a number of milliseconds or of seconds (`"300ms"`, `"2s"`), more than 0 | `walk = "300ms"` ([a filter that keeps few rows](pagination.md#walk)) |
| `walk` is how long a page is looked for, and this list has no pages: remove `walk`, or give it a pagination | `walk` is for a list cut in pages |

## Throttling {#throttling}

`throttle(..)` in `#[resource]`, `#[view]`, `#[endpoint]` and
`#[action]` ([Throttling](throttling.md)).

| The error says | What to do |
| --- | --- |
| `100/hr` is not a rate: write a number of requests per second, minute, hour or day (`100/hour`), or per a number of them (`5/10minutes`) | write the rate as DRF does: `"100/hour"`, `"5/10minutes"` ([Rates](throttling.md#rates)) |
| `0/minute`: a rate lets at least one request through; `throttle(none)` takes an operation out of throttling | a count of at least 1; `throttle(none)` for no throttling |
| `throttle(none)` takes the operation out of throttling: it has no rate nor scope | `none` alone, or rates without it |
| an empty `throttle(..)`: give `anonymous = "…"`, `user = "…"`, `scope = "…"`, or `none` | say what it throttles, or remove it |
| `throttle` says its rates: `throttle(anonymous = "100/hour", user = "1000/hour")`, `throttle(scope = "…", user = "…")`, or `throttle(none)` | the same |
| unknown key: expected `anonymous = "…"`, `user = "…"`, `scope = "…"` or `none` | the kinds are `anonymous`, `user` and `scope` |
| a scope is a name of letters, digits, `_` and `-`: `scope = "uploads"` | a short name, shared by the operations of one budget |

## Nested routes {#nested-routes}

`nested(..)` and `flat` in `#[resource]`, and the test client's calls of
a form ([Nested routes](nested-routes.md)).

| The error says | What to do |
| --- | --- |
| nested routes need zeste's feature `nested-routes`: `zeste = { version = "…", features = ["nested-routes"] }` | turn the feature on ([The feature](nested-routes.md#the-feature)) |
| `by` names no key to the parent's model `Station` | `by` is the child's column that holds the parent's key, typed as the parent model's key (`station_id: StationId` under `StationResource`): not a key to another table, not a text |
| no associated function or constant named `statoin_id` found for struct `Note` | the compiler's own: `by` names a column of the child model |
| `StationResource` has no nested form of the name `under = …` gives it | `under = StationResource::in_region` names a form the parent's `nested(name = "in_region", ..)` gives ([Forms under forms](nested-routes.md#chains)) |
| two nested forms of `NoteResource` are named `station`: name one of them, `nested(name = "…", ..)` | two `nested(..)` under one parent need names of their own |
| `name = "in station"`: a form's name is a Rust name (`in_region`) | the name is a constant of the resource: letters, digits, `_` |
| `nested(..)` says the column that holds the parent's key: `by = parent_id` | add `by = …` |
| `nested(..)` says its parent: `under = ParentResource` (or a form of it, `under = ParentResource::name`) | add `under = …` |
| unknown key: expected `under = ParentResource`, `by = column`, `name = "…"` or `flat = false` | the keys of `nested(..)` |
| `flat = false` is for a resource that has nested forms: `NoteResource` has no `nested(..)` | remove it, or add a `nested(..)` |
| these are not the keys of this form's parents: one key per parent, the outermost first, each its parent's (typed or raw) | [`client.nested(form, keys)`](api:zeste::testing::Client::nested) takes the keys of the form's parents, the outermost first: one key, or a tuple ([In tests](nested-routes.md#testing)) |

## Actions and parameters

| The error says | What to do |
| --- | --- |
| the action `top` reads the `#[query]` parameter `page` twice, or under a name zeste reads itself (page, page_size, limit, offset, cursor, ordering, search, fields, omit, include, format, export, no_cache, nocache, and lang with the feature `i18n`): give it another with `#[query(name = "…")]` | rename the parameter in the query string ([Actions](actions.md)) |
| the action `list` reads the `#[query]` parameter `nocache` twice, or under a name zeste reads itself (on a view: no_cache, nocache, and lang with the feature `i18n`): give it another with `#[query(name = "…")]` | the same, on a [view](views.md#names), which reads fewer names |
| `Figures` reads two query parameters named `nocache`: among its `parameters(..)` and zeste's own on a view (no_cache, nocache, and lang with the feature `i18n`) | one name, one parameter |
| the query string is the parameter named `params`: name it so (or `_params`) | an action reads the whole query string through a parameter named `params` |
| `TagResource` reads the parameters `TagParams` without listing them | add `parameters(TagParams)` to `#[resource]` ([Parameters](parameters.md)) |
| `TagResource` reads the parameters [`SafeDelete`](api:zeste::api::delete::SafeDelete) without listing them | the same, for the parameters a hook or a behaviour reads |
| `TagResource` reads two query parameters named `page`: among its filters, its `parameters(..)`, its behaviours' and zeste's own (page, page_size, limit, offset, cursor, ordering, search, fields, omit, include, format, export, no_cache, nocache, and lang with the feature `i18n`) | one name, one parameter |
| `()` is not this action's object | an argument that is none of `ctx`, `mode`, `params`, `#[query]`, `#[path]`, `#[body]` is a resource's object, its model: a misspelt `mode` is taken for it; a view's action has none |
| `Plain` is not a resource | `#[actions]` is written on the `impl` block of a resource or a view: derive `Resource` or `View` on the type |

## Paths of actions, views and endpoints {#views}

An action's `path = "…"`, a view's and an endpoint's, and the segments
they read ([Actions](actions.md#segments)).

| The error says | What to do |
| --- | --- |
| `lines/{line` is not a path: `{line` is half a segment: a segment is a whole part, `{name}` | a path is its parts joined by `/`, a segment a whole part: `lines/{line}` |
| `/dashboard` is not a path: it has an empty part. A path is its parts joined by `/`, without a leading or a trailing one, a segment written `{name}` (`lines/{line}`) | `path = "dashboard"`: zeste adds the `/` |
| the segment `{line}` of the action `line`'s path is read by no argument: add `#[path] line: …` | each segment is an argument `#[path]` of its name, typed: `#[path] line: LineId` |
| `#[path] line`: the action `line` has no segment `{line}`, in its path nor in its view's | the argument's name is the segment's: rename one or the other |
| the action `summary` does not read every segment of `LineView`'s path: each `{name}` of `#[view(path = …)]` is an argument `#[path] name: …` of each action | a view's segments are read by each of its actions |
| a segment of the path is always there: `#[path]` is not an `Option` | a URL without the segment is another route: give it another action |
| the actions `summary` and `figures` both answer GET at the view's own path: give one another `path` or another method | one method at one place of the URL: one action |
| two actions are named `options` (GET and PATCH): a request finds its action by name, … | two names; both may answer at one `path` ([Actions](actions.md#a-list-action-and-an-object-action-of-the-same-name)) |
| the action `all` has an empty path, which on a resource is its list's or its object's: `path = ""` is for a view's action | a resource's action has a name of its own in its URL |
| the action `near`'s path starts with a segment, which on a resource is where an object's `{id}` is: start it with a text (`path = "by_code/{code}"`) | a list action's path starts with a text: `by_code/{code}` |
| the action `near` names a segment `{id}`, which a resource's object already has in its path: name it otherwise | the object's key is `{id}`: another name for the segment |
| the action `summary` of a view is `cached` without its models: say the models whose tables its answer reads, `cached(Line, Station)`, so that a write to one makes it stale | a view has no tables of its own: `cached(Line, Delay)` names those its answer reads |
| a rule of `Dashboard` names `sumary`: the view has no such action | a rule's `actions(..)` names the view's actions |
| `Dashboard` has no actions | a view's actions are in an `#[actions] impl Dashboard` block |
| the view `Dashboard` has no actions: write them in its `#[actions] impl Dashboard` block, each an `async fn` marked `#[action(GET)]`, `#[action(POST)]`… | the block is there, without a function marked `#[action(..)]` |
| a view has no modes: its rules say who may run which action, and its actions read who asks from `ctx.user` | `mode = …` is a resource's: a view's rules only let in or keep out |
| a view has at least one #[rule(..)]: nobody can call it otherwise | `#[rule(staff)]`, `#[rule(anyone)]`… |
| missing #[view(path = "…")]: the view's URL | `#[view(path = "dashboard")]` |
| unknown key: expected `path = "…"`, `title = "…"`, `parameters(..)`, `options(..)` or `throttle(..)` | what `#[view(..)]` takes |
| an empty title: leave it out, and zeste makes one from the path | `title = "…"` (a view's, an endpoint's, a resource's, and a resource's `one`) says something, or is left out ([Titles](openapi.md#titles)) |
| an action says its method: GET, POST, PUT, PATCH or DELETE | `#[action(GET)]`, `#[endpoint(POST, …)]` |
| an endpoint says its URL: `path = "…"` | `#[endpoint(POST, path = "payments/webhook", rule(anyone))]` |
| an endpoint has at least one `rule(..)`: nobody can call it otherwise | `rule(anyone)`, `rule(staff)`, several if need be |
| an endpoint has one action: its rules name none | `rule(staff)`, without `actions(..)` |
| an endpoint's name is its function's: what its rules and its hooks see | rename the function |

## Inputs

| The error says | What to do |
| --- | --- |
| `&str` is not a field of an input | `ApiError::field` takes the input's field enum, `LoanInField::Book`; for a name known only as text, `ApiError::field_unchecked` ([Inputs](inputs.md)) |
| `#[input(fk)]` on `days`: the column `days` of the input's model is not a key (`#[fk(..)]`); say the model it points to, `fk = Model` | `fk` alone reads the target from the model's `#[fk]` |
| `param = "…"` is now `name = "…"`, as everywhere else | in a filter, `name = "type"` |

A variant of the field enum that does not exist is the compiler's own
error ("no variant … named `Boook` found for enum `LoanInField`").

## Queries

| The error says | What to do |
| --- | --- |
| a `i32` cannot be read as a `i64` | the tuple a query is read as holds each column's type: an `integer` is an `i32` ([Choosing the columns](queries/selecting.md)) |
| a `i64` cannot be read as a `i32` | a count is an `i64` |
| a `std::option::Option<i64>` cannot be read as a `std::option::Option<i32>` | a sum of integers is an `i64`, and may be null |
| the rows of this query are `(i64, std::string::String, i32)`, and cannot be read as `(i64, std::string::String)` | one element per column selected |
| a union has two branches or more (sixteen at most) | `Extra::union` takes two to sixteen branches ([CTEs and unions](queries/ctes-and-unions.md)) |
| cannot borrow data in dereference of [`Partial<Station>`](api:zeste::db::Partial) as mutable | a partial model is changed with `.change(|s| …)`, not in place ([Running a query](queries/running.md)) |
| not a column, an expression, or a tuple of twelve of them at most | for more than twelve, read the rows as a struct that derives [`Row`](api:zeste::Row) ([Rows of your own](queries/rows.md)) |
| a `std::option::Option<i32>` cannot be read as a `i32` | the column may be null: it is nullable, a nullable key is on the way, or it is an aggregate. Read it as an `Option` ([Choosing the columns](queries/selecting.md)) |
| `is_null` through a relation to many is ambiguous | say which: `!rel().any(\|r\| r.col().is_not_null())` or `rel().any(\|r\| r.col().is_null())` ([Following relations](queries/relations.md)) |
| trigram similarity needs zeste's feature `trigram`: `zeste = { version = "…", features = ["trigram"] }` | turn the feature on, and declare `.extension("pg_trgm")` on a domain ([Lookups](queries/lookups.md#similar-texts-trigram-similarity)) |

Some mistakes are left to the compiler's own message, on purpose, where it
is already clear: a parameter of the wrong type (`mismatched types`,
also for a helper written for a `Path<i32>` and given a nullable column,
a `Path<i32, Null>`: write the helper for `Path<i32, Null>`), a
column misspelt (`no function or associated item named `nmae` found for
struct `Station``), a method that does not exist.

## Rows of your own: `#[derive(Row)]` {#rows}

Frozen in `crates/zeste-core/src/row_checks.rs`; see [Rows of your
own](queries/rows.md).

| The error says | What to do |
| --- | --- |
| a `i64` cannot be read as a `i32` | the field's type is its column's: a count is an `i64`. The error points at the field's type |
| a `std::option::Option<i32>` cannot be read as a `i32` | the column may be null: the field is an `Option` |
| `{integer}` is not a column nor an expression of a known type | an `expr` is a path or an expression of a query (`func::count()`, `Query::scalar(..)`), not a value of Rust |
| `main::Sheet` reads the rows of a query of another model, not of `Region` | a row's columns are selected on a query of the model it names in `#[row(of = …)]` |
| the rows of this query are `main::Sheet`, and cannot be read as `(std::string::String,)` | the rows of a query that selected a row's columns are that row |
| a row says the model of the queries it reads: `#[row(of = Model)]`; a CTE's columns without a model: `#[row(cte)]` | add `#[row(of = …)]` to the struct, or `#[row(cte)]` for a CTE's columns ([CTEs and unions](queries/ctes-and-unions.md#a-ctes-columns-as-a-row)) |
| a field reads one column: `from`, `expr` or `skip`, not two of them | keep one |
| expected `from = a.b`, `expr = …`, `nested = a.b`, `skip`, `hidden` or `name = "…"` | a field's attribute takes these keys; its name on the wire is `name = "…"`, not serde's `rename` |
| `hidden` is read and not sent, `skip` is not read: a field is one or the other | `hidden` for a column the code needs and the client does not (a key to group by), `skip` for a value computed in Rust |
| a `hidden` field is not sent: it has no name on the wire | drop `name = "…"` |
| `name` is the name of two fields on the wire | give one of them another `name = "…"` |

Nested rows ([Rows inside a row](queries/rows.md#nested-rows)):

| The error says | What to do |
| --- | --- |
| a nested row behind a nullable key is an `Option` | the path crosses a nullable key: the field is `Option<RegionBrief>`, `None` when the key is null |
| a nested row is read through relations to one: this path crossed a relation to many | a list of rows is not nested in a row: read it with a query of its own, or answer with a serializer and its nested field |
| `StationBrief` is not a row of `Region`, the model this path leads to | the nested row is a row of the model at the end of the path: `#[row(of = Region)]` |
| `RegionCount` cannot be nested: its field `stations` is written from `Region`'s root (`expr = Region::…`) | write that field's `expr` as a closure on the row's path, `expr = \|r\| r.stations().rows().count()`: it is then written from wherever the row is nested |
| `zeste::prelude::Path<i64>` is not a path to a model | `nested` names a relation (`region`), not a column (`region_id`) |
| `std::string::String` is not a row that can be nested | a nested field is a struct that derives `Row` with `of = …`, or an `Option` of one; it comes with "`std::string::String` is not a row of `Region`…", the type being a row of no model |
| `main::Sheet` does not name a CTE's columns | a row that nests another reads several columns in one field, which a CTE cannot name: describe the CTE with a row without nested rows |
| a row without a model nests no row: a nested row is read through its model's relations (`#[row(of = Model)]`) | nesting is for rows of a model |

A path misspelt in `from`, a field that is not a column of the model, or
a method misspelt in an `expr`, are the compiler's words, at the
attribute or the field: ``no method named `nmae` found for struct
`RegionPath<N>` ``. (The cases were frozen on a struct [`Sheet`](api:zeste::api::export::Sheet) of a crate's
`main`: the error names your type by its path.)

## Schemas of your own: `#[derive(JsonSchema)]` {#schemas}

Frozen in `crates/zeste-core/src/schema_checks.rs`; see [Types of your
own](openapi.md#types-of-your-own).

| The error says | What to do |
| --- | --- |
| `Geocoded` has no JSON schema | a field's type must describe itself: derive [`JsonSchema`](api:derive@zeste::JsonSchema) on it too (beside `Serialize`), or implement [`zeste::api::openapi::JsonSchema`] by hand. The error points at the field |
| `#[serde(serialize_with)]` writes this field as its function does, which the derive cannot read: say what it sends with `#[schema(as = Type)]` | add `#[schema(as = String)]` (the type whose JSON the function writes). The same for `with` and `getter` |
| `std::time::Duration` has no JSON schema | the type of `#[schema(as = …)]` must have a schema too |
| `#[serde(remote)]`: the derive cannot see what is sent; implement `zeste::api::openapi::JsonSchema` by hand | the same for `variant_identifier` and `field_identifier` |
| `i64` is not sent as an object: its keys cannot be spread into another object | `#[serde(flatten)]` and a newtype variant of `#[serde(tag = …)]` spread an object's keys: a struct with named fields, a map, an output or a row. serde would refuse anything else when the value is written. The error points at the field |
| unknown `#[schema(..)]` option `descripton` on a field: expected `as`, `description`, `max_length`, `min_length`, `min`, `max` or `format` | a field takes these; a type or a variant `description` |
| `i64` is not a text: `max_length`, `min_length` and the formats `email` and `uri` are a text's | a number's limits are `min` and `max`; a type of yours written as a text says them on its own field |
| `bool` is not a number: `min` and `max` are a number's | a text's length is `min_length` and `max_length` |
| unknown format `emial`: expected `email`, `uri` (checked), or `money-cents` (an amount in cents, said to the screens) | the list is closed: a word nobody reads would check nothing ([What its texts and numbers may be](actions.md#limits)) |
| `f64` is not a whole number: an amount in `money-cents` is a number of cents | an `i64` of cents; an amount in units has no format |
| no value fits: the smallest allowed is larger than the largest | the two limits were exchanged |
| serde does not say which variant of an `untagged` enum it read: this limit would not be checked; tag the enum, or check the value in the action | `#[serde(tag = "kind")]`, which says it |
| a union has no JSON schema: derive `JsonSchema` on a struct or an enum | serde does not send a union either |

## Translated fields: `#[i18n]`, `#[derive(Languages)]` {#i18n}

Frozen in `crates/zeste-core/src/i18n_checks.rs`; see [Translated
fields](models/translated-fields.md).

| The error says | What to do |
| --- | --- |
| `Lang` says the languages En, Fr, Es, and the workspace's Cargo.toml `Fr, En, Es` | the enum's variants are `[workspace.metadata.zeste] languages`, in its order, the master first: a language added to the list is added to the enum |
| a language is a variant without fields | `enum Lang { Fr, En }` |
| the languages are said in the workspace's Cargo.toml: `languages = ["fr", "en"]` in `[workspace.metadata.zeste]`, the master first | add the list |
| `#[i18n]` on `title` needs `#[zeste::i18n]` on the model's struct, above its derives | write `#[zeste::i18n]` above `#[derive(Model)]`: it writes the columns before the derive reads them |
| `#[i18n]` is for text fields: `price` is a `i32` | a translated field is a `String`, an `Option<String>`, or a stored vector (`TsVector`) |
| `#[zeste::i18n]` translates the fields marked `#[i18n]`: none is | mark a field, or remove the attribute |

## JSON columns: `Json<T>`, `#[zeste::json]` {#json}

Frozen in `crates/zeste-core/src/json_checks.rs`; see [Fields](models/fields.md#json).

| The error | What to do |
| --- | --- |
| a JSON column is `Json` (any JSON) or `Json<T>` (a type of yours), not `serde_json::Value`: write `Json` (zeste::prelude::Json) | any JSON is spelt `Json`: its function then gives a JSON node ([Fields](models/fields.md#json)) |
| `Stats` has no JSON paths: it cannot be held in a `Json<..>` column | put `#[zeste::json]` on the type (`#[derive(zeste::JsonPaths)]` when it writes serde's derives itself); a type of another crate goes in a newtype of yours |
| `#[serde(serialize_with)]`: the JSON stored for this key is the function's, which JSON paths cannot follow; skip it (`#[serde(skip)]`) or store a type of its own | the same for `with`, `deserialize_with` and `getter` |
| `#[serde(into = ..)]` stores another type's JSON: JSON paths cannot follow it; hold that type in the column | the column holds what is stored |
| `JsonPaths` on a generic type is not offered: hold a type without parameters in a JSON column (a struct of each kind) | a struct per kind of value |
| these are not values of the JSON list's type: a list of one type is compared with values of that type only | a list of `StorageId`s is compared with `StorageId`s: a `FamilyId` does not compile |
| `Place` cannot key a map held in a JSON column | a JSON object's keys are texts: key the map by texts, integers, typed keys or choices |
| `Typed<i64>` is not a column of type `_` | a write sets a whole column (`Update::set(Provider::stats(), Json(…))`), never a key inside it |
| no method named `line` found for struct `JsonRoot<…>` | the key is not one of the type's (the methods are named after the fields) |

## Actions' answers and bodies {#answers}

Frozen in `crates/zeste-core/src/answer_checks.rs` and
`file_checks.rs`; see [What it
answers](actions.md#what-it-answers) and [The body](actions.md#the-body).
The OpenAPI document describes every action from its types, so each must
have a schema.

| The error says | What to do |
| --- | --- |
| `Geocoded` has no JSON schema | the action's answer (or its `#[body]`) must describe itself: `#[derive(Serialize, zeste::JsonSchema)]` (`Deserialize` for a body), a `Row`, an output. The error points at the type |
| the action `raw` answers any JSON (`serde_json::Value`), which the OpenAPI document cannot describe: answer a type that derives `JsonSchema`, or say it is free-form with [`zeste::api::AnyJson`] | answer a struct of your own; when the JSON truly has no shape (a third party's answer passed along), `zeste::api::AnyJson(value)` says so. The same for an `Option`, a `Vec` or a map of `Value` |
| the action `hook` reads any JSON (`serde_json::Value`), which the OpenAPI document cannot describe: read a type that derives `Deserialize` and `JsonSchema`, or say it is free-form with `zeste::api::AnyJson` | the same for a body |
| an action reads its body as a type: `#[body] body: MyBody` (a struct that derives `Deserialize` and `zeste::JsonSchema`), or `#[body] body: zeste::api::AnyJson` for any JSON | the body is read through `#[body]`: a parameter named `body` without it is refused |
| an action returns `Result<T, ApiError>`, `T` written: its answer is described in the OpenAPI document from its type | not `impl Serialize`, not an alias of `Result` |
| `#[serde(deserialize_with)]` reads this field as its function does, which the derive cannot see: say what it reads with `#[schema(as = Type)]` | as `serialize_with`, for what is read |
| a deletion that answers [`Consequences`](api:zeste::api::delete::Consequences) is written in `Writes::deleting`: add `hooks` and write it | `delete(answer = T)` says what the hook answers ([Deleting](inputs.md#deleting)) |
| a deletion cannot answer `Gone`: it has no JSON schema | derive `Serialize` and `zeste::JsonSchema` on it |
| the action `live` answers events (`Sse<T>`): mark it `#[action(GET, sse)]`, its events are then sent as they come | an `Sse` is sent as a stream, not as JSON: add `sse` ([Events](events.md#sse)) |
| an `sse` action answers `Sse<T>`, its events as they come: `Vec<i64>` is not one | answer `Ok(Sse::new(events))`, or remove `sse` to answer JSON |
| an action that answers a file is not cached by zeste: its `ETag` and `304` are the storage's; remove `cached` | a `Download` is answered by the storage, with its own tags ([A file](actions.md#a-file)) |
| an action that answers a file (`Download`) does not send events: remove `sse` | a file is one answer; events are an `Sse<T>` |
| `LastEventId` is the id a browser's `EventSource` sends when it connects again to a stream: the action `since` sends none, mark it `#[action(GET, sse)]` | only a stream is resumed; remove the argument, or answer `Sse<T>` ([Resuming a stream](events.md#resuming)) |
| `SseEvents` is derived on an enum, a variant per event: `enum JobEvent { Progress(Progress), Done }` | an enum of events; a stream of one type needs no derive (`.named(..)`) ([Events by name](events.md#names)) |
| an event is a variant with one value or none (`Progress(Progress)`, `Done`): put its fields in a struct of their own | the value is the event's data: one struct, deriving `Serialize` and `zeste::JsonSchema` |
| two events are named `done`: rename one with `#[sse(name = "…")]` | each name is what the browser listens to: one per event |
| an event's name is one word: not empty, no space nor line break | the protocol's `event:` line carries one word |
| expected `name = "…"`, the event's name | `#[sse(..)]` takes `name` only |
| an enum of events has no generic parameters: its events are the document's | write the enum for its types |
| `file = "…"` is the type of the file an action answers: the action `count` answers no file, its return type is not `Result<Download, ApiError>` | answer a `Download`, or remove `file` |
| `file = "pdf"` is not a media type: write it `type/subtype` (`application/pdf`, `text/csv`, `image/*`) | the type the document says, as HTTP writes it |
| `body_limit = "2 GB"` is not a size: write a number of bytes, or of KiB, MiB or GiB (`"64 MiB"`, `"2 GiB"`), more than 0 | on an action or a resource: `"2 GiB"`, `"512 KiB"`, `"1048576"` |
| the action `scans` reads `Uploads`: say its parts, `parts(scans = "files", note = "text")`, or `parts(*)` for any, which the OpenAPI document describes | name the form's parts, or take any with `parts(*)` ([Uploads streamed](files.md#uploads-streamed)) |
| `parts(..)` are the parts an action reads with `Uploads`: the action `scans` has no argument `uploads: Uploads` | add the argument, or remove `parts` |
| an action reads its body once: `Uploads` reads it as it comes, `#[body]` reads it whole; keep one | a large file goes through `Uploads`, its other fields as text parts |
| an action that reads `Uploads` is a POST, a PUT or a PATCH: a GET has no body | change the method |
| a part is "file", "files", "text" or "texts", not "pdf" | the kind of a part, not its type |
| the action `plan` answers a file under another name: write its return type `Result<Download, ApiError>`, zeste then sends it as a file | the derive tells a file by the name `Download` in the return type: not an alias |
| `answers(201)`: an action answers its success with `status = …`; `answers(..)` names the refusals it may answer, a 4xx or a 5xx | `status = 201` for the success; `answers(..)` for the refusals ([The statuses it refuses with](actions.md#answers)) |
| `answers(201)`: zeste answers a write's success itself; `answers(..)` names the refusals it may answer, a 4xx or a 5xx | on a resource: remove it |
| `answers(500)`: every operation may fail with a 500, the document does not list it; name the statuses the action itself refuses with | remove it |
| `answers(..)` names the status 409 twice | keep one |
| `answers(..)` names the statuses the action may refuse with: `answers(409, 422)` | an empty `answers()`: name them, or remove it |
| `answers(404)`: zeste documents it for every action; remove it, or give the type of the action `close`'s own body, `404 = MyError`, which replaces zeste's description | zeste lists 400 to 404 for every action, a 413 for one with a `body_limit` of its own or `Uploads`, a 429 for one with a `throttle(..)`, a 416 for a GET that answers a file: remove it, or give the body's type |
| `answers(404)`: zeste documents it for every write; remove it, or give the type of the resource `SpotResource`'s own body, `404 = MyError`, which is added to zeste's | zeste lists 400 to 404 for the writes: remove it, or give the body's type ([The statuses its writes refuse with](inputs.md#answers)) |
| `answers(..)` on a resource names what its writes refuse with, and `SpotResource` has no write: give it an `input` or a `delete`, or say it on its action | `answers(..)` in `#[action(..)]` for an action's refusal |
| the action `close` answers any JSON (`serde_json::Value`) with a 422, which the OpenAPI document cannot describe: give a type that derives `JsonSchema`, or say it is free-form with `zeste::api::AnyJson` | a struct of your own that derives `zeste::JsonSchema` |
| expected [`Deleted<Consequences>`](api:zeste::api::Deleted), found `Deleted` | the compiler's own: the hook answers what `delete(answer = ..)` says, `Deleted<Consequences>` |

One mistake is told only when the application is built (`cargo build`,
`zeste check`), not by `cargo check`: a resource that says
`delete(answer = …)` and keeps the default `Writes::deleting`, which
answers nothing — "a resource whose deletion answers a body
(`delete(answer = ..)`) writes `Writes::deleting`, which gives it".

## CTEs whose columns are a `Row`

Frozen in `crates/zeste-core/src/cte_checks.rs`; see [CTEs and
unions](queries/ctes-and-unions.md#a-ctes-columns-as-a-row).

| The error says | What to do |
| --- | --- |
| `(i64,)` does not name a CTE's columns | `Cte::of` takes a query that selected a row's columns (`Busy::columns()`); for a tuple, name the columns with `Cte::new` |
| a `std::string::String` column cannot be compared with `zeste::prelude::Typed<i64>` | a CTE's column has its field's type: compare it with a column of that type |
| a `std::option::Option<i32>` cannot be read as a `i32` | the field is an `Option`: its column may be null |
| `Below` does not read the columns `(i64,)` | give a row without a model one column per field, in its fields' order |
| a `std::string::String` cannot be read as a `i64` | the column given is read by the field at its place: give a column of the field's type |
| a row without a model has no `from` nor `expr`: its columns are given to `Below::columns((…))` | give the column in the query, `Below::columns((Region::id(), …))`, or give the row a model |
| a row without a model is not sent, and has no name on the wire | a row without a model does not know its keys' prefixes, so it writes no `Serialize`: derive serde's beside it, or give it a model |
| a row reads a model's queries (`of = Model`) or describes a CTE's columns (`cte`), not both | keep one |
| the columns of a [`Cte<Busy>`](api:zeste::query::Cte) are typed: read them with `c()`, not named by text | `busy.c().region()`, `busy.values(\|c\| c.region())` for `in_sub`; `col` and `select("…")` are for a CTE built with `Cte::new` |

A CTE's column misspelt is the compiler's words: `no method named
`regoin` found for struct `BusyColumns``.

## Tree walks and unions

Frozen in `crates/zeste-core/src/walk_checks.rs`; see [Trees](queries/trees.md)
and [CTEs and unions](queries/ctes-and-unions.md#unions).

| The error says | What to do |
| --- | --- |
| the columns of a `Cte<Descent<Region>>` are typed: read them with `c()`, not named by text | a walk's columns are read with `c()`: `below.c().key()`, not `below.col::<RegionId>("id")` (its key column is `key`); the same for `Cte<Ascent<Region>>`, `r()` and aliases |
| a `Id<TableKey<15176298469815119672, i64>>` column cannot be compared with `zeste::prelude::Typed<Id<TableKey<1567426774426197144, i64>>>` | a walk's `key` and `start` are its model's keys (a `RegionId`): compare them with a column of that model's keys |
| `?` operator has incompatible types (expected `Vec<(i64, i64)>`, found `Vec<(Id<…>, Id<…>)>`) | `with_start()` gives the model's keys: leave the type out, `let pairs = db.rows(&walk.with_start()).await?` |
| the rows of [`CteRows<(Id<…>, Id<…>)>`](api:zeste::query::CteRows) are not read as `(i64, i64)` | the same, the type given to `rows::<…>` |
| `zeste::prelude::Query<Station>` and `zeste::prelude::Query<Station, (std::string::String,)>` are not two branches of one union | unite the model's rows and select after the union (`a.union(b).select(…)`), or select the same columns in both branches |
| a union of two models unites selected columns, and these branches read the model's rows ([`Untyped`](api:zeste::query::Untyped)) | two models' rows are not one model's: select the same columns in each branch |
| `zeste::prelude::Query<Station, (i64,)>` and `zeste::prelude::Query<Station, (std::string::String,)>` are not two branches of one union | both branches select the same columns, of the same types, in the same order |
| a union with an extra unites the model's rows, and this branch selects `(std::string::String,)` | `Extra::union` unites the model's rows: select after it |

The compiler's own words: a walk's column misspelt (``no method named
`strat` found for struct `DescentColumns<M>` ``); a tree of another model
given to `with_tree` (`mismatched types`); the columns of a union of
tuples (`the method `c` exists for struct `Union<(String,)>`, but its
trait bounds were not satisfied`: a tuple has no names; unite a row's
columns, a `#[row(cte)]` row, to read them).

## Tests: `#[zeste::test]` {#tests}

Frozen in `crates/zeste-core/src/testing_checks.rs`; see [Testing](testing.md).

| The error says | What to do |
| --- | --- |
| a `#[zeste::test]` is an `async fn`: `async fn name(t: zeste::testing::Test)` | write `async fn` |
| a `#[zeste::test]` takes one argument, the test: `t: zeste::testing::Test` | one argument, the [`Test`](api:zeste::testing::Test): its `db`, `app` and `client()` are there |
| a `#[zeste::test]` has no generic parameters | a test is one function; share code in a function it calls |
| unknown key: expected `schema`, `app = …`, `seed = "file.sql"` or `sql = "file.sql"` | what `#[zeste::test(..)]` takes |
| `schema` takes no value: `#[zeste::test(schema)]` gives the test a schema of its own | `#[zeste::test(schema)]`, or nothing for a transaction rolled back |
| `sql` is the path of an SQL file, from the test's file: `sql = "fixtures/stations.sql"` | a fixture is a file; SQL written in the test goes to `t.sql("…").await` |
| `app` is given twice | one application |
| `lend` is not an action of `BookResource` (its operations, its `#[actions]`, its behaviours' actions) | [`zeste::action!`](api:zeste::action) checks the name as a rule's: the action's name, not its path |

Without zeste's feature `testing`, `#[zeste::test]` says so (not frozen:
the cases are built with it): `#[zeste::test] needs zeste's feature
`testing`: in [dev-dependencies], zeste = { workspace = true, features =
["testing"] }`.

The application `#[zeste::test]` calls by default is `<crate>::app()`, the
crate `[workspace.metadata.zeste] app` names (what `zeste new` writes), or
the package's own: a crate without it is the compiler's `cannot find
function `app` in crate …`; give it, `#[zeste::test(app = my_app::app())]`.

## Signing in: zeste-auth {#auth}

Frozen in `crates/zeste-auth/src/me_checks.rs` and
`registration_checks.rs`; see [Signing in](signing-in.md#who-am-i) and
[Signing up](signing-in.md#signing-up).

| The error says | What to do |
| --- | --- |
| `.me::<Out, In>()` takes a serializer and an input of the user model `zeste_auth::models::User`, and this one's model is `zeste_auth::models::Group` | give `.me(..)` a serializer and an input whose `model = …` is the plugin's user model |
| `.registration::<In>()` takes an input of the user model `zeste_auth::models::User`, and this one's model is `zeste_auth::models::Group` | give `.registration(..)` an input whose `model = …` is the plugin's user model |

What the compiler cannot see, `zeste check` says: a part that sends mails
without a mailer, email verification without `.me::<Out, In>()`, sign-up
on a user model without an `is_active` or an address column, a link
pattern (`Links`) that names what a link cannot carry or does not carry
its token ([Mails](signing-in.md#mails)).
