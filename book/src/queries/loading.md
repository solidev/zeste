# Loading related rows

A model holds its columns, never its related rows: a `Journey` has a
`train_id`, not a `train`. To show a page of journeys with their trains,
you read the trains too. The wrong way is one query per journey (the
"N+1" problem); the right way is one query for the trains of the whole
page. This is Django's `prefetch_related`, and zeste's *loaders* do it.

```rust
{{#include ../../queries-project/src/loading.rs:page}}
```

```text
{{#include ../../queries-project/out/loading-page.txt}}
```

Two queries in all, whatever the number of journeys. A loader answers a
`HashMap` keyed by the key you gave.

The keys are the models' typed keys ([Primary keys](../models/primary-keys.md#typed-keys)):
`journey.train_id` is a `TrainId`, and the map is a
`HashMap<TrainId, Train>`. A raw key goes there too, `[1, 2, 2]` below;
another table's typed key does not compile:

```text
error[E0277]: `Id<TableKey<9871827677836208860, i64>>` is not a `Id<TableKey<11418860347264034834, i64>>`, nor the raw key one holds
```

(wagons' keys given to load stations). An empty list says its type,
`Vec::<TrainId>::new()`: with no key, nothing tells a raw one from a
typed one.

[Serializers](../serializers.md) do this by themselves for their nested
fields: you need loaders in your own code (an operation, an action, a
job).

## The target of a foreign key: `load_one`

```rust
{{#include ../../queries-project/src/loading.rs:one}}
```

```text
{{#include ../../queries-project/out/loading-one.txt}}
```

`load_one(query, keys)` reads the rows of `query` whose **primary key**
is one of `keys`, and answers them by key. Give it the foreign keys of a
page; repeated keys are read once.

## The rows that point here: `load_many`

```rust
{{#include ../../queries-project/src/loading.rs:many}}
```

```text
{{#include ../../queries-project/out/loading-many.txt}}
```

The wagons of each train, by id, in their order in the train; train 99
has none.

`load_many(query, key, keys)` reads the rows of `query` whose column
`key` is one of `keys`, and groups them by that column. It is the reverse
of a foreign key: the wagons of some trains.

## Through a link table: `load_m2m`

```rust
{{#include ../../queries-project/src/loading.rs:m2m}}
```

```text
{{#include ../../queries-project/out/loading-m2m.txt}}
```

`load_m2m(query, &link, keys)` reads the rows of `query` linked to each
of `keys` through a many-to-many relation. `USER_GROUPS` is the
relation's *link*, a constant the model derive writes for each
many-to-many relation, named `<MODEL>_<RELATION>` in capitals: the
relation `groups` of `User`. Its type says both ends, [`Link<User, Group>`](api:zeste::query::Link).

A link that does not lead to the query's model does not compile:

```text
{{#include ../../queries-project/out/loading-wrong-hop.txt}}
```

A `Link` is also a hop wherever one is expected: in a path, in an
input's `m2m = …` ([Inputs](../inputs.md)), and in `link` and `unlink`
([Writing rows](writing.md)).

## Only the keys: `load_m2m_ids` and `load_m2m_ids_in`

When you need the ids at the other end, not the rows:

```rust
{{#include ../../queries-project/src/loading.rs:ids}}
```

```text
{{#include ../../queries-project/out/loading-ids.txt}}
```

```rust
{{#include ../../queries-project/src/loading.rs:ids-in}}
```

```text
{{#include ../../queries-project/out/loading-ids-in.txt}}
```

Shippers, then drivers.

`load_m2m_ids` reads only the link table: it is the cheapest. With
`false`, the ids are in the order of the target's key. Note that it
answers an empty list for a key without links (`5: []`), where the other
loaders leave such a key out of the map.

## What all loaders do

- **The query's filters and order are kept.** `load_many(Query::<Wagon>::new().filter(Wagon::kind().eq("freight")), …)`
  reads only the freight wagons; the order of each list is the query's.
- **Keys are sorted and made unique** before they are sent.
- **A key with no related row is not in the map**, except for
  `load_m2m_ids` and `load_m2m_ids_in`, which give it an empty list: what
  a serializer sends for an m2m field without links. Use `.get(&key)` and handle `None`, or
  `.get(&key).map(Vec::as_slice).unwrap_or_default()` for the lists.
- **An empty list of keys sends nothing at all**, no query and no
  connection, but for `load_m2m_ids`, which reads the link table all the
  same and answers an empty map.
- **Very long lists are cut** into queries of 10,000 keys each.

## Summary

| Loader | Reads | Keyed by | Django |
| --- | --- | --- | --- |
| `load_one(query, keys)` | the rows with these primary keys | the primary key | `select_related`, or `prefetch_related` of a key |
| `load_many(query, key, keys)` | the rows whose `key` column is in `keys` | `key` | `prefetch_related("wagons")` |
| `load_m2m(query, &link, keys)` | the rows linked to `keys` | the origin's key | `prefetch_related("groups")` |
| `load_m2m_ids(&link, keys, link_order)` | the linked ids, from the link table | the origin's key | `values_list` on the through table |
| `load_m2m_ids_in(query, &link, keys)` | the linked ids, through a query on the target | the origin's key | |

Next: [Writing rows](writing.md).
