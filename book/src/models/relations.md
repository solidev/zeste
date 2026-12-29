# Reverse and many-to-many relations

A foreign key goes from one model to another: a wagon has a `train`. This
page shows the two other kinds of relations:

- the **reverse** of a foreign key, which goes the other way: a train has
  `wagons`;
- the **many-to-many** relation, through a link table: a user has
  `groups`, and a group has users.

## Why zeste asks you to declare the way back

In Django, `ForeignKey(Train)` on `Wagon` silently gives every train a
`wagon_set` (or the `related_name`). zeste gives nothing back unless you
ask. There are two reasons:

- **Nothing is implicit.** Reading `Train`, you see every relation it
  has.
- **Crates have an order.** `fleet-models` cannot add a function to
  `Station`, which lives in `network-models`, unless it does so in a way
  Rust allows: a trait. The two ways to declare a reverse relation follow
  from that.

## On the target: `#[reverse(..)]`

When the target model's crate can name the model that holds the key
(both are in the same crate, or the target's crate depends on the
other), declare the relation on the target's struct:

```rust
// sample/crates/fleet/fleet-models/src/train.rs, wagon.rs
#[derive(Debug, Clone, Model)]
#[model(table = "fleet_train")]
#[reverse(name = wagons, model = Wagon, fk = "train_id")]
pub struct Train { … }

#[derive(Debug, Clone, Model)]
#[model(table = "fleet_wagon")]
pub struct Wagon {
    pub id: WagonId,
    #[fk(Train, on_delete = cascade)]
    pub train_id: TrainId,
    // …
}
```

| Key | What it is |
| --- | --- |
| `name` | the relation's name: Django's `related_name` |
| `model` | the model that holds the key |
| `fk` | the column of that model that points here, as a string |

`Train::wagons()` is now a path, used like any other:

```rust
// the trains with at least 8 wagons
Query::<Train>::new().filter(Train::wagons().count().ge(8))

// the trains that have a sleeper wagon
Query::<Train>::new().filter(Train::wagons().any(|w| w.kind().eq("sleeper")))
```

A reverse relation is a *many* relation: a train has several wagons. It
is followed with `any`, `count`, `sum` and the other functions of
[Filtering through a many relation](../queries/relations.md#many-relations-exists),
never by a plain `.kind()`, which would not say which wagon.

The reverse relation adds nothing to the database: it is the same
foreign key, walked the other way.

### A key declared by its table: `back`

A key that its crate cannot type, because the target comes from a domain
its crate cannot see, is declared by its table:
`#[fk(table = "accounts_user", …)]`
([Foreign keys](foreign-keys.md#a-key-to-a-model-this-crate-cannot-name)).
It has no relation of its own, and `#[reverse]` does not give it one: the
relation along it and the relation back are declared together, in a crate
that sees both models, the back one with `back`:

```rust
// sample/crates/network/network-shared/src/relations.rs
zeste::relations! {
    /// The user who manages the station, if it has one.
    Station.manager_id -> User as manager,
        /// The stations the user manages.
        back managed_stations;
}
```

`Station::manager()` is the relation along the key, and
`User::managed_stations()` the reverse relation, both traits of
`network-shared` (`StationManager`, `UserManagedStations`, imported where
they are used: [Following relations](../queries/relations.md#relations-declared-in-another-crate)).
[Organising an application](../crates.md#a-key-that-points-the-other-way)
says where such a relation is declared, and how `app()` lists it.

## On the key: `reverse = …`

Often the target cannot name the model that holds the key. A `Station`
(in `network-models`) cannot name a `Journey` (in `timetable-models`,
which comes after). Then the foreign key gives the relation back itself:

```rust
// sample/crates/timetable/timetable-models/src/journey.rs
pub struct Journey {
    // …
    #[fk(Station, on_delete = restrict, reverse = departures)]
    pub origin_id: StationId,
    #[fk(Station, on_delete = restrict, reverse = arrivals)]
    pub destination_id: StationId,
}
```

The derive writes a **trait**, named `<Target><Relation>`, here
`StationDepartures` and `StationArrivals`, with the function
`departures()`, and implements it for `Station`. Code that follows the
relation imports the trait:

```rust
// sample/crates/network/network-api/src/stations/serializers.rs
use timetable_models::StationDepartures as _;

Query::<Station>::new().filter(Station::departures().count().ge(2))
```

`as _` imports the trait without giving it a name in the file: only its
functions are needed.

The import is needed **even in the crate that declares the key**. If you
forget it, the compiler tells you which trait to import. Without
`use timetable_models::StationDepartures as _;`:

```text
{{#include ../../queries-project/out/relations-no-trait.txt}}
```

The derive also writes `<Target>Path<Relation>` (`StationPathDepartures`),
which lets a relation be followed from a path, inside a closure. When you
use it that way, import that trait too.

### Which one to use

| Situation | Use |
| --- | --- |
| both models in the same crate | `#[reverse(..)]` on the target: no import needed |
| the key's crate comes after the target's | `reverse = …` on the key, and import the trait where it is used |

### Two keys to the same model

A journey points twice to the stations. Each key gives its own reverse
relation, with its own name: a station has `departures` and `arrivals`.
Two relations with the same name on a model are refused when the code
compiles.

## Many-to-many relations

A user belongs to several groups, and a group has several users. The
relation goes through a *link table*, with one row per pair:

```rust
// sample/crates/accounts/accounts-models/src/user.rs
#[derive(Debug, Clone, Model)]
#[model(table = "accounts_user")]
#[m2m(name = groups, model = Group, through = "accounts_user_groups",
      from = "user_id", to = "group_id")]
pub struct User { … }
```

| Key | What it is |
| --- | --- |
| `name` | the relation's name |
| `model` | the model at the other end |
| `through` | the name of the link table |
| `from` | the link table's column that points to this model |
| `to` | the link table's column that points to the other model |

This is Django's `ManyToManyField`. Django names the link table
`<app>_<model>_<field>`; zeste asks you for the name, so that a Django
database is described as it is.

### The link table

The link table has no model of its own: the migrations make it from the
declaration. For a post with tags, on a model of the book's own:

```rust
{{#include ../../queries-project/src/lab.rs:m2m}}
```

`zeste schema` prints:

```sql
{{#include ../../queries-project/out/ddl-post.txt}}
```

It is the table Django makes: an `id`, the two keys, each pair once, and
the links deleted with either end.

When the links carry data of their own (the date a user joined a group,
a role), the link is a model of its own, with two foreign keys: Django's
`through=` model. Declare it as a normal model, and its two keys give the
relations.

### Following it in queries

```rust
// the posts tagged "rust"
Query::<Post>::new().filter(Post::tags().any(|t| t.name().eq("rust")))
```

Like a reverse relation, a many-to-many relation is followed with `any`,
`count` and the other functions of a *many* relation. The filter is an
`EXISTS`: a post with two matching tags appears once, without a
`.distinct()`.

### The other side

The `m2m` attribute gives the relation to the model that declares it.
`reverse = …` gives the target the relation back, through the same link
table, as Django's `related_name`. On the post above,
`#[m2m(name = tags, model = Tag, …, reverse = posts)]` would give
`Tag::posts()`, through a trait named after the target and the relation
(`TagPosts`), imported where it is used. (The sample declares none.)

It is declared on the side that has the link table, because that side's
crate can name the other: `Group` gets `users()` from a trait of
`User`'s crate, `GroupUsers` (the target's name, then the relation's),
as for the `reverse` of a [foreign key](foreign-keys.md). There is still
one link table, the declaring side's.

A second `#[m2m(..)]` on `Group` for the same link table would make the
table twice: `zeste check` refuses it, and says to use `reverse` instead.
Without `reverse`, query from the side that has the relation:

```rust
// the users of the group "drivers"
Query::<User>::new().filter(User::groups().any(|g| g.slug().eq("drivers")))
```

### Adding and removing links

```rust
db.link(&POST_TAGS, post.id, tag.id).await?;    // true: added
db.link(&POST_TAGS, post.id, tag.id).await?;    // false: it was there already
db.unlink(&POST_TAGS, post.id, tag.id).await?;  // true: removed
```

These are Django's `post.tags.add(tag)` and `.remove(tag)`. `POST_TAGS`
is the relation's *link*, a constant the derive writes for each
many-to-many relation, named `<MODEL>_<RELATION>` in capitals. Its type
says both ends, [`Link<Post, Tag>`](api:zeste::query::Link): a loader that reads the tags of a
whole page of posts takes it, and a link that does not lead to the
loader's model does not compile ([Loading related
rows](../queries/loading.md#through-a-link-table-load_m2m)). A `Link` is
also a hop, wherever a path or an input's `m2m = …` takes one. The two
keys given to `link` are the models' typed keys (a `PostId`, a `TagId`):
given the wrong way round, they do not compile ([Writing
rows](../queries/writing.md#links-of-a-many-to-many-relation) shows the
message).

The sample's `USER_GROUPS` is used in [Writing
rows](../queries/writing.md#links-of-a-many-to-many-relation), with what
it answered.

In the API, a serializer sends the ids of a many-to-many relation with
[`#[m2m_ids]`](../serializers.md), and an input writes them.

Next: [Trees](trees.md).
