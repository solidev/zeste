# Permissions per object: levels and grants

[Rules and modes](permissions.md) say who may do what, and on which rows.
Some applications need more: a level per object, given to a user or to a
group (Alice manages line 1, the group `shippers` reads line 2). Django
leaves this to a package (`django-guardian`) or to tables of one's own: a
large application ends up with several, each with a manager that filters by
level and a serializer field that sends the user's levels.

zeste derives all of it from two declarations, so that the condition that
filters and the levels that are sent cannot disagree:

- the **levels**, an enum, each level bringing others;
- the **grants**, a model: who holds which level on which object.

The railway's lines have grants: `Manage`, `Edit`, `Read`.

## The levels: `#[derive(Levels)]`

```rust
{{#include ../../sample/crates/network/network-models/src/line_grant.rs:levels}}
```

`#[levels(chain)]` says each level brings the ones after it: `Manage`
brings `Edit` and `Read`. Levels that are not a chain say each arrow:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
#[levels(implies(Admin => [Lead], Lead => [Write], Write => [Region, Storage],
                 Region => [Read], Storage => [Read]))]
pub enum TariffLevel { Admin, Lead, Write, Region, Storage, Read }
```

Here `Region` and `Storage` are side by side: `Write` brings both, neither
brings the other. What each level brings is closed when the code compiles
(Django's `induced`), and so is what grants it (Django's `implied`): one
declaration, read both ways, where two tables written by hand could
disagree.

The enum is also an [enum of choices](models/choices.md): the grants'
column holds it as text, each level its name in capitals (`"EDIT"`)
unless `#[choice("value", "Label")]` says another. Do not derive
`TextChoices` beside it. Its `Default` is its last level.

[`LevelSet<L>`](api:zeste::query::LevelSet) is a set of levels: `LevelSet::of(level)` is a level and
what it brings, `contains`, `iter`, `union`. In JSON it is the levels'
values in small letters, in the enum's order: `["edit", "read"]`.

What does not compile:

```text
error: the levels of `FolderLevel` go round: `Owner` → `Write` → `Read` → `Owner`; a level brings those below it, never itself back
error: `Writ` is not a level of `FolderLevel`
error: levels say what each brings: #[levels(chain)] (each brings the ones after it) or #[levels(implies(Admin => [Write], ..))]
```

## The grants: `#[model(grants(..))]`

```rust
{{#include ../../sample/crates/network/network-models/src/line_grant.rs:grants}}
```

`grants(target = Line, levels = LineLevel)` makes the model a table of
grants. The derive finds its columns: the key to `Line` (`key = …` when
there are two), the column of `LineLevel`, and who holds the grant: a
`user_id` and a `group_id`, one of them at least (`user = …`, `group =
…` for other names). It is an ordinary model otherwise: its migration,
its constraints (here a check that someone holds the grant), its
resource if the application writes grants through the API.

What does not compile:

```text
error: a grants table has a column of its levels, `FolderLevel`
error: a grants table has a key to `Folder`: #[fk(Folder)] on its column
error: a grants table says who holds a grant: a `user_id` or a `group_id` column (or `user = …`, `group = …`)
```

`zeste dbcheck` reads the column of levels as it reads any column of
choices: a stored level the enum lacks (`"OWNER"`) is reported with its
rows' count.

## The condition: `granted`

`Line::granted(user, LineLevel::Edit)` is the condition "the user holds
at least `Edit` on the row": a grant of theirs, or of one of their
groups, of a level that brings `Edit`:

```rust
{{#include ../../sample/crates/network/network-api/src/lines/views.rs:editable}}
```

In a query of its own:

```rust
{{#include ../queries-project/src/grants.rs:granted}}
```

```sql
{{#include ../queries-project/out/grants-granted.sql}}
```

The levels that grant `Edit` (`MANAGE`, `EDIT`) are sent as values: what
brings what was closed when the code compiled. The lines Alice may edit:
`{{#include ../queries-project/out/grants-granted.txt}}`, by her own grant.

It is a [`Cond`](api:zeste::query::Cond) like any other, and its place is
a mode's query: the list, its count, its filters, each object (outside:
a 404) and the re-read after a write then follow it. The railway's
`/granted_lines`:

```rust
{{#include ../../sample/crates/network/network-api/src/granted_lines.rs:mode}}
```

Alice lists lines 901 and 902, Bob (in her group) 902 alone, and
`/granted_lines/901` is a 404 for him; the staff's mode sees every line.
A scope or a filter takes it as well. A model reached through a relation
takes the keys:
`Order::process_id().in_sub(OrderProcess::granted_keys(user, Read))`.

The groups are the user's by key: [`Identity::group_ids`](api:zeste::api::Identity), which
zeste-auth fills beside `groups` (their slugs), and which an
application's own `Authenticate` fills too: integers or UUIDs
([`GroupKeys`](api:zeste::query::GroupKeys)), as the groups are keyed,
and the grants' `user_id` and `group_id` columns of the same types. Nobody signed in holds
nothing. **The superuser is not special** in `granted`: the rules give
them a mode of their own, as everywhere in zeste.

## The levels of a page: `#[computed(levels = M)]`

```rust
{{#include ../../sample/crates/network/network-api/src/lines/serializers.rs:user-level}}
```

The field sends the user's levels on each object of the page:
`GET /lines?fields=id,user_level` answers
`{"id": 901, "user_level": ["edit", "read"]}`. One query reads the grants of
the whole page, for the user and their groups. The superuser holds every
level; nobody signed in, none (an empty list). In code, the same map (the
prelude's [`GrantLevels`](api:zeste::api::grants::GrantLevels)):

```rust
{{#include ../queries-project/src/grants.rs:levels}}
```

```text
{{#include ../queries-project/out/grants-levels.txt}}
```

Words of an application's own beside the levels (`"anonymous"`,
`"superuser"`) go in a field of its own. A group that sees everything is a
rule with its own mode.

## Inheritance from a parent object

A tariff's storage is readable with a grant of its own, or with a level
on its tariff. The storage's grants say so:

```rust
#[derive(Debug, Clone, Model)]
#[model(
    table = "tariffs_storage_grant",
    grants(target = Storage, levels = StorageLevel,
           inherits(parent = Tariff, by = tariff_id,
                    [Admin, Lead, Write] => Write, Read => Read))
)]
pub struct StorageGrant { .. }
```

`by` is the storage's key to its tariff. Each arrow says which of the
parent's levels give which level here: any of `Admin`, `Lead` or `Write` on
the tariff gives `Write` on its storages. `granted` adds the parent's
condition, `levels` reads the parents' grants, both from this one
declaration. A parent's level that brings an arrow's (a tariff's `Region`
brings `Read`) gives it too.

## Down a tree

When the objects are a tree (folders, regions), a grant on a node often
means "this node and everything below it". `down` in `grants(..)` says
so; `cut` names a `bool` column of the target that stops what comes from
above, and `keeps` the levels that go through the cuts anyway:

```rust
{{#include ../../sample/crates/network/network-models/src/region_grant.rs:grants}}
```

A grant on a country reaches its regions and their areas. A region with
`restricted = true` takes nothing from above: only its own grants, and
those of the regions below it, apply inside, except a `Manage` grant
from above (a restricted region never becomes unmanageable). The target
must be a tree (`#[model(tree = "parent_id")]`) and the cut a `bool`
column: both are told when the code compiles.

What changes, and what does not:

- `Region::granted(user, level)` walks the tree: a recursive sub-query
  from the user's grants that give the level, stopping at the cut nodes,
  and one through them for the levels `keeps` names. The same name, the
  same type: a mode, a filter or `granted_keys` does not change.
- `Region::levels(ctx, &ids)` and `#[computed(levels = Region)]` read one
  query per level, each the page's rows `granted` keeps: they cannot
  disagree with it.
- `Region::navigable(user)`, written with `down`: the regions above the
  ones the user holds a level on, not held themselves. A tree's list mode
  shows them, unopened: `Region::granted(user, Read).or(Region::navigable(user))`.
- `Region::holds(ctx, id, level)`: whether the request's user holds a
  level on one row, for a write's hook (a move needs `Edit` on both
  ends).
- An `inherits(parent = P, by = column, ..)` on such grants enters at the
  tree's **roots** whose `by` is a granted parent, then walks down with
  the cuts: a space's grants reach its folders, unless a folder is
  restricted.

A row that is in a node, without grants of its own (a station in its
region, a document in its folder), takes the node's levels by its key:

```rust
{{#include ../../sample/crates/network/network-api/src/stations/serializers.rs:region_level}}
```

and is read through the node's condition:
`Station::region_id().in_sub(Region::granted_keys(user, RegionLevel::Read))`.

The cost is a walk of the subtrees the user's grants reach, in every
query that reads `granted`: see "What it costs" below.

### What it costs

Measured at a document manager's sizes (three spaces, one folder in ten
restricted; `crates/zeste/tests/tree_permissions_scale.rs`, release, a local
PostgreSQL):

| Folders | Who | Reached | A page of 50 | Its count | Its levels |
| --- | --- | --- | --- | --- | --- |
| 765 | a space's reader | 182 | 3.3 ms | 2.9 ms | 7.9 ms |
| 8,400 | a space's reader | 1,716 | 7.9 ms | 9.3 ms | 12.0 ms |
| 58,500 | a space's reader | 11,153 | 31.1 ms | 41.1 ms | 35.7 ms |
| 58,500 | an editor of 5 folders | 967 | 6.9 ms | 14.1 ms | 12.8 ms |

The walk grows with what the user's grants reach, not with the table.

## What is tested, and what is not here

zeste's own tests hold `granted` and the levels to each other: for every
user, object and level of a fixture, the row is in `granted(user, level)`
if and only if `level` is in the user's levels on it, by a grant of
theirs, of a group, of a parent, or none. An application with grants of
its own can write the same test on its fixtures.

The walks down a tree are held to a resolver written in the test
(`crates/zeste/tests/tree_permissions.rs`: generated trees, cuts and grants;
`granted`, `levels` and `navigable` for every user, node and level), and to
the cases a document manager expects, written one by one.

Next: [Throttling](throttling.md).
