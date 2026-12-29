# Organising an application

A Django project is cut into *apps*: `catalog`, `accounts`, `billing`.
Each app has its `models.py`, its `serializers.py`, its `views.py`, and
the apps import each other freely. A zeste application is cut too, but
into Rust crates, and crates follow two rules that Python modules do not.
This chapter explains those rules, and how zeste organises an application
around them: in *domains* and *layers*.

## Why an application is several crates

**A crate is compiled as a whole.** When you change one line in a crate,
Rust compiles that whole crate again, and then every crate that depends
on it. zeste's derives ([`Model`](api:derive@zeste::Model), [`Serializer`](api:derive@zeste::Serializer), [`Resource`](api:derive@zeste::Resource)…) write a lot of
code for you, so a crate with a few dozen models and their resources
takes a while to compile. If the whole application were one crate, every
change would mean that wait. Cut into crates, a change compiles only the
crate it is in, and the crates above it.

**Crates cannot depend on each other in a circle.** If `fleet` uses
`network`, then `network` cannot use `fleet`. Python allows two modules
to import each other; Cargo does not allow two crates to depend on each
other. So the parts of the application must be put in an order, where
each part uses only the parts before it.

zeste's answer to both rules is to cut the application in two directions:

- by **domain**: one subject of the application, like a Django app
  (`network`, `accounts`, `fleet`);
- by **layer**: within a domain, one crate for the models, one for the
  resources, and others when they are needed.

So each crate is one layer of one domain, named `<domain>-<layer>`:
`fleet-models`, `fleet-api`. The sample is cut this way, even though it
is small:

```text
sample/
  src/lib.rs                    the application: puts the domains together
  crates/
    network/
      network-models            regions and stations
      network-shared            what other domains' resources show of a station,
                                and the station's relation to its manager
      network-api               the stations resource
    accounts/
      accounts-models           users and groups
      accounts-ops              signing in
    fleet/
      fleet-models  fleet-api
    timetable/
      timetable-models  timetable-api
    booking/
      booking-models  booking-ops  booking-api
```

The `zeste` tool writes this layout for you: `zeste add domain` and
`zeste add layer` ([Starting a project](starting.md)). Inside each crate,
zeste's tools write one file per model and one folder per resource: [The
files of an application](style.md) describes that layout, recommended
rather than required, and why.

## Layers

A domain has up to four layers, from the bottom up. A crate may depend
on the layers below its own, never on those above:

| Layer | Holds | May depend on |
| --- | --- | --- |
| `models` | the models, their scopes, their migrations | the models of the domains before its own |
| `shared` | serializers and filters that other domains reuse; the relations of its keys to other domains | models |
| `ops` | what the domain does, without HTTP | models, shared, other `ops` crates |
| `api` | the resources | anything but another `api` crate |

A domain has only the layers it has something to put in. Most domains
have just `models` and `api`.

**The models change least, so they are at the bottom.** Every other crate
depends on them, so a change there recompiles a lot. In practice, models
change less often than the API.

**An api crate is a leaf.** Nothing depends on it except the application
crate. It is where most of the code is, and where most changes are made,
so a change there recompiles only that crate (and the application, which
mostly just links). This is why an api crate must never depend on another
api crate: that would make it a link in a chain again.

**What two api crates both need goes in a `shared` crate.** The trains
and the journeys both show stations, with the same few fields. That
serializer lives in `network-shared`, and both api crates use it:

```rust
// sample/crates/network/network-shared/src/lib.rs
/// A station as another object shows it: enough to name it.
#[derive(Debug, Clone, Serializer)]
#[serializer(model = Station)]
pub struct StationBrief {
    #[field(mandatory)]
    pub id: Option<StationId>,
    #[field(mandatory)]
    pub code: Option<String>,
    #[field(mandatory)]
    pub name: Option<String>,
    pub city: Option<String>,
}
```

**What the domain does goes in an `ops` crate.** It holds the code that
is not about HTTP: signing in, booking a seat under a lock, a job. Django
projects often keep this in a `services.py`. An `ops` crate can be called
from an api crate, from a command, from a job or from a test. The jobs
themselves are written there too, with their schedules, and the
application includes each domain's ([Organising the
jobs](jobs.md#organising)).

An api crate may use the models of any domain, before or after its own:
`network-api` uses `timetable-models` to count a station's departures.
Only the models crates are bound by the order of the domains.

## Domains, in an order

The domains are put in an order, and a model may point only to the models
of its own domain and of the domains before it. In the sample, the order
is `network`, `accounts`, `fleet`, `timetable`, `booking`: a journey (in
`timetable`) points to stations and to trains, and a reservation (in
`booking`) points to journeys.

Rust requires this order, as we saw. It is also a good discipline: the
order tells you which parts of the application are its foundations.

The same order appears in `app()`: the models are given domain after
domain, in that order.

### A key that points the other way

Real data models do have circles, though. In the sample, a station's
manager is a user, and a user has a home station. Since `accounts` comes
after `network`, the user's key to a station is an ordinary key. But the
station's key to a user points up, to a domain that `network-models`
cannot depend on.

This key is written with the name of its table, rather than with the
model, and so is its type:

```rust
// sample/crates/network/network-models/src/station.rs
#[fk(table = "accounts_user", on_delete = set_null)]
pub manager_id: Option<zeste::table_key!("accounts_user")>,
```

Here are the two domains, their crates, and where each piece is written.
An arrow is a dependency of a crate on another, in Cargo's sense:

```d2 title="The sample's network and accounts: their crates, and the relation declared in network-shared"
direction: up
network: "network" {
  models: "network-models\nStation.manager_id: #[fk(table = \"accounts_user\")]"
  shared: "network-shared\nzeste::relations! { Station.manager_id -> User as manager, back managed_stations }"
  api: "network-api"
}
accounts: "accounts" {
  models: "accounts-models\nUser.home_station_id: #[fk(Station)]"
  ops: "accounts-ops"
}
app: "sample: app()"

accounts.models -> network.models: depends on
network.shared -> network.models
network.shared -> accounts.models
network.api -> network.shared
accounts.ops -> accounts.models
app -> network.api
app -> accounts.ops
app -> network.shared: ".relations(network_shared::relations())"
```

That is enough for the column and its constraint. [`zeste::table_key!`]
is the user's key, [`UserId`](api:zeste_auth::models::UserId), the same type in every crate: a crate that
can name the users reads the column as a `UserId` ([Foreign
keys](models/foreign-keys.md#a-key-to-a-model-this-crate-cannot-name)).

The relation along it (`Station::manager()`) and back
(`User::managed_stations()`) needs both models, so it is declared in a
crate that sees both: the `shared` crate of the domain that holds the
key, here `network-shared`, which depends on `accounts-models` for it.
Two spellings write the same thing. Several relations at once, with
[`zeste::relations!`]:

```rust
// sample/crates/network/network-shared/src/relations.rs
use accounts_models::User;
use network_models::Station;

zeste::relations! {
    /// The user who manages the station, if it has one.
    Station.manager_id -> User as manager,
        /// The stations the user manages.
        back managed_stations;
}
```

or one relation on a unit struct, as zeste's other declarations are
written:

```rust
/// The user who manages the station, if it has one.
#[derive(zeste::Relation)]
#[relation(from = Station, key = manager_id, to = User, name = manager, back = managed_stations)]
pub struct StationManagerRelation;
```

Each line reads `<Model>.<key> -> <Target> as <relation>`; `back` is
optional. The doc comments document the relation where it is used. The
macro writes, for each line, the unit struct the derive is written on,
named `<Model><Relation>Relation` (`StationManagerRelation`): the two
spellings mix in a crate.

You then follow it like any other relation:
`Station::manager().username()`, `User::managed_stations().any(..)`, in
a query, a filter, an ordering, a search, a serializer's `annotated`
field or a row's `from = manager.username`. The path along the key is
nullable when the key is an `Option`: `Station::manager()` is a
[`UserPath<Null>`](api:zeste_auth::models::UserPath). The methods come from traits of the crate that declared
them, `StationManager` and `StationPathManager` (the model's and its
path's), `UserManagedStations` and `UserPathManagedStations` back, so you
bring them into scope where you use them:

```rust
use network_shared::relations::StationManager as _;
```

Checked when the code compiles: `manager_id` is a key of `Station`
declared by its table, that table is `User`'s, and neither model has
already a `manager` or a `managed_stations` (a column, a relation, a
method of its paths), which would hide the relation
([Compile errors](errors.md#relations)).

**The relations are listed, as the models are.** `zeste::relations!`
writes the crate's `relations()`; with the derive, you write it:

```rust
pub fn relations() -> Vec<zeste::schema::Relation> {
    vec![StationManagerRelation::declared()]
}
```

and the application gives them to `zeste check`:

```rust
// sample/src/lib.rs
zeste::Application::new("The railway", env!("CARGO_PKG_VERSION"))
    .models(network_models::migrations())
    .models(accounts_models::migrations())
    // …
    .relations(network_shared::relations())
```

A relation declared and not listed is a key nobody follows, which `zeste
check` reports ([How names are checked](#how-names-are-checked)).

> **Coming from Django:** this is the Rust form of Django's lazy
> reference, `models.ForeignKey("accounts.User", …)`: a key written by
> name, to a model that the file cannot import. Django resolves the name
> when the application starts; zeste, when the code compiles (the
> relation's crate names both models) and in `zeste check` (the
> relation is listed).

The same holds of two domains that do not see each other at all, whose
models crates depend on none of the other's: a crate above both declares
their relations, and it is the one place that can.

### A relation back, from a higher domain

The other direction needs nothing special. A key to a model of a lower
domain can give that model a relation back, with `reverse`:

```rust
// sample/crates/timetable/timetable-models/src/journey.rs (fragment)
#[fk(Station, on_delete = restrict, reverse = departures)]
pub origin_id: StationId,
```

This gives `Station::departures()`, through a trait of
`timetable-models` (`use timetable_models::StationDepartures as _;`).
Django gives the same with `related_name="departures"`.

### Keys that no relation follows

A key by table that no relation follows yet says so with `unfollowed`:
`#[fk(table = "…", unfollowed)]`. Models [written from a
database](inspect.md) have many of these, because their domains point to
each other. A key to a table that no model of the application describes
is `external`: `#[fk(table = "…", external)]`. Such a key has no model,
and so no typed key: its field stays a raw `i64`.

### How names are checked

The compiler cannot check a table's name written in a string, nor that
a relation declared in one crate is given to the application. So a test
of the application, which sees every crate at once, checks them: a key
`#[fk(table = "…")]` that no listed relation follows and that does not
say `unfollowed`, a key followed by two relations, a key said
`unfollowed` that a relation follows, a table that no model has, a
`zeste::table_key!` that names another table than its `#[fk]`
([Foreign keys](models/foreign-keys.md#key-table)), and so on. The test
that `zeste new` writes does it, with the other checks of `zeste check`:

```rust
// app/tests/schema.rs
#[test]
fn the_application_holds_together() {
    zeste::testing::check(&app::app());
}
```

For a key nobody follows, it says what to write. The sample without its
`.relations(network_shared::relations())`:

```text
$ zeste check
network_station.manager_id points to `accounts_user` by its name, and no relation follows it: declare it where both models are seen (`zeste::relations! { <model of network_station>.manager_id -> <model of accounts_user> as …, back …; }`), and list it in `app()`, `.relations(…)`; or say that no relation follows it, #[fk(table = "accounts_user", unfollowed)]
error: configuration: migrations: the schema does not hold together
```

You can also run the check on the schema alone:

```rust
#[test]
fn relations_between_domains_are_all_declared() {
    let app = sample::app();
    assert!(zeste::schema::lint(&app.schema(), app.declared_relations()).is_empty());
}
```

## The application crate

The application crate names no model and no resource. Each models crate
gives its tables and migrations (`migrations()`), each api crate gives
its resources (`api()`), and the application puts them together:

```rust
// sample/src/lib.rs (shortened)
pub fn app() -> zeste::Application {
    zeste::Application::new("The railway", env!("CARGO_PKG_VERSION"))
        .models(network_models::migrations())
        .models(accounts_models::migrations())
        // …
        .relations(network_shared::relations())
        .api(network_api::api())
        .api(fleet_api::api())
        // …
        .auth(accounts_ops::TokenAuth)
}
```

This is the place of Django's `INSTALLED_APPS` and root `urls.py`. A new
domain is one line here per crate, and `zeste add domain` writes them; a
crate that declares relations between domains adds its
`.relations(…)`. The
schema, the migrations, the OpenAPI document and the routes all follow
from this value ([The command line](cli.md#the-application-described-once)).

## Checking the rules

The compiler enforces the order of the crates: a circle does not build.
The other rules of this chapter are checked by `zeste doctor`
([Starting a project](starting.md#zeste-doctor)), without building
anything. It reports an api crate that depends on another, a crate that
depends on a higher layer, and a models or api crate that `app()` does
not have.

## Reference

| Rule | Checked by |
| --- | --- |
| Crates do not depend on each other in a circle. | the compiler |
| A crate depends only on the layers below its own. | `zeste doctor` |
| An api crate does not depend on another api crate. | `zeste doctor` |
| Every models crate and every api crate is in `app()`. | `zeste doctor`; a models crate that others point to, also `zeste check` |
| A key by table name is followed by one relation listed in `app()`, or says `unfollowed` or `external`. | `zeste check`, [`zeste::testing::check`], [`zeste::schema::lint`] |
| A relation declared apart follows a key by table of its model, to its target's table, under names the models do not have. | the compiler |

| Attribute | Where | Means |
| --- | --- | --- |
| `#[fk(Target, reverse = name)]` | on a key | a key to a model this crate can name; `Target` gets the relation `name` back |
| `#[fk(table = "…")]` | on a key | a key to a model this crate cannot name, by its table |
| `#[fk(table = "…", unfollowed)]` | on a key | the same, with no relation following it yet |
| `#[fk(table = "…", external)]` | on a key | a key to a table no model describes |
| [`zeste::relations! { Model.key -> Target as name, back name; }`](api:zeste::relations!) | in a crate that sees both models (the key's domain's `shared`) | the relation along a key by table, and back; writes `relations()` |
| [`#[derive(zeste::Relation)] #[relation(from = …, key = …, to = …, name = …, back = …)]`](api:derive@zeste::Relation) | on a unit struct, there | the same, one relation; `declared()` for `relations()` |
| [`.relations(crate::relations())`](api:zeste::Application::relations) | in `app()` | gives the relations to `zeste check` |
