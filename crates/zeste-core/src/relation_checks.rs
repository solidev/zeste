//! The compile errors of a relation declared apart from its models
//! (`zeste::relations!`, `#[derive(zeste::Relation)]`), as doctests: a
//! baseline that compiles, then each mistake. Hidden from the
//! documentation; `tests/errors.rs` holds each to its `// error:` comment.
//!
//! The models: a station, whose key to its manager is written by the
//! users' table, and a user. The relation is declared where both are
//! seen, in both spellings:
//!
//! ```
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_station")]
//! pub struct Station {
//!     pub id: StationId,
//!     pub name: String,
//!     #[fk(table = "accounts_user", on_delete = set_null)]
//!     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//!     #[fk(table = "accounts_user", on_delete = set_null)]
//!     pub deputy_id: Option<zeste::table_key!("accounts_user")>,
//! }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "accounts_user")]
//! pub struct User { pub id: UserId, pub username: String }
//!
//! zeste::relations! {
//!     /// The station's manager.
//!     Station.manager_id -> User as manager,
//!         /// The stations the user manages.
//!         back managed_stations;
//! }
//!
//! /// The station's deputy.
//! #[derive(zeste::Relation)]
//! #[relation(from = Station, key = deputy_id, to = User, name = deputy, back = deputised)]
//! pub struct StationDeputyRelation;
//!
//! let _ = Query::<Station>::new().filter(Station::manager().username().eq("sam"));
//! let _ = Query::<User>::new().filter(User::managed_stations().any(|s| s.name().eq("Brest")));
//! let _: UserPath<Null> = Station::deputy();
//! let _ = (relations(), StationDeputyRelation::declared());
//! ```
//!
//! A key that is not one of the model's keys by table: misspelt, or not
//! a key:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "network_station")]
//! # pub struct Station {
//! #     pub id: StationId,
//! #     pub name: String,
//! #     #[fk(table = "accounts_user", on_delete = set_null)]
//! #     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "accounts_user")]
//! # pub struct User { pub id: UserId, pub username: String }
//! zeste::relations! {
//!     Station.manger_id -> User as manager;
//! }
//! // error: `Station` has no key of this name declared by its table: a relation's `key` is a field of `from` with #[fk(table = "…")]
//! ```
//!
//! A key to a model the crate names: its relation is the model's own
//! (`#[fk(Region, ..)]` gives `Station::region()`):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "network_region")]
//! # pub struct Region { pub id: RegionId }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "network_station")]
//! # pub struct Station {
//! #     pub id: StationId,
//! #     #[fk(Region, on_delete = cascade)]
//! #     pub region_id: RegionId,
//! # }
//! #[derive(zeste::Relation)]
//! #[relation(from = Station, key = region_id, to = Region, name = area)]
//! pub struct StationAreaRelation;
//! // error: `Station` has no key of this name declared by its table: a relation's `key` is a field of `from` with #[fk(table = "…")]
//! ```
//!
//! A relation to another model than the one the key's table is:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "network_station")]
//! # pub struct Station {
//! #     pub id: StationId,
//! #     #[fk(table = "accounts_user", on_delete = set_null)]
//! #     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "accounts_group")]
//! # pub struct Group { pub id: GroupId }
//! zeste::relations! {
//!     Station.manager_id -> Group as manager;
//! }
//! // error: `Station.manager_id` points to another table than `Group`'s: `to` is the model whose table its #[fk(table = "…")] names
//! ```
//!
//! A name the model has already: the relation would be hidden behind
//! the column, or the relation, of that name:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "network_station")]
//! # pub struct Station {
//! #     pub id: StationId,
//! #     pub name: String,
//! #     #[fk(table = "accounts_user", on_delete = set_null)]
//! #     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "accounts_user")]
//! # pub struct User { pub id: UserId, pub username: String }
//! zeste::relations! {
//!     Station.manager_id -> User as name;
//! }
//! // error: `Station` has a `name` of its own (a column, a relation, a method of its paths): give the relation another `name`
//! ```
//!
//! The same of the relation back, on the target:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "network_station")]
//! # pub struct Station {
//! #     pub id: StationId,
//! #     #[fk(table = "accounts_user", on_delete = set_null)]
//! #     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "accounts_user")]
//! # pub struct User { pub id: UserId, pub username: String }
//! zeste::relations! {
//!     Station.manager_id -> User as manager, back count;
//! }
//! // error: `User` has a `count` of its own (a column, a relation, a method of its paths): give the relation back another name
//! ```
//!
//! A struct named as one of the traits the relation gives:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "network_station")]
//! # pub struct Station {
//! #     pub id: StationId,
//! #     #[fk(table = "accounts_user", on_delete = set_null)]
//! #     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "accounts_user")]
//! # pub struct User { pub id: UserId }
//! #[derive(zeste::Relation)]
//! #[relation(from = Station, key = manager_id, to = User, name = manager)]
//! pub struct StationManager;
//! // error: `StationManager` is the name of a trait the relation gives (`StationManager`, `StationPathManager`…): name the struct `StationManagerRelation`
//! ```
//!
//! A relation is declared on a unit struct:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "network_station")]
//! # pub struct Station {
//! #     pub id: StationId,
//! #     #[fk(table = "accounts_user", on_delete = set_null)]
//! #     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "accounts_user")]
//! # pub struct User { pub id: UserId }
//! #[derive(zeste::Relation)]
//! #[relation(from = Station, key = manager_id, to = User, name = manager)]
//! pub struct StationManagerRelation { pub note: String }
//! // error: a relation is declared on a unit struct: `pub struct StationManagerRelation;`
//! ```
//!
//! A line of `relations!` without the relation's name:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "network_station")]
//! # pub struct Station {
//! #     pub id: StationId,
//! #     #[fk(table = "accounts_user", on_delete = set_null)]
//! #     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "accounts_user")]
//! # pub struct User { pub id: UserId }
//! zeste::relations! {
//!     Station.manager_id -> User, back managed_stations;
//! }
//! // error: expected `as <relation>`: `Resto.location_id -> Location as location, back restos;`
//! ```
//!
//! The way of before, `forward` on the target's `#[reverse]`, is gone: one
//! way only.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "network_station")]
//! # pub struct Station {
//! #     pub id: StationId,
//! #     #[fk(table = "accounts_user", on_delete = set_null)]
//! #     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//! # }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "accounts_user")]
//! #[reverse(name = managed_stations, model = Station, fk = "manager_id", forward = manager)]
//! pub struct User { pub id: i64 }
//! // error: a key declared by its table is followed by a relation declared where both models are seen: zeste::relations! { <Model>.<key> -> <Target> as <name>, back <name>; }, listed in `app()`
//! ```
