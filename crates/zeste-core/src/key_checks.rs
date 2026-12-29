//! The compile errors of a model's key, as doctests: a baseline that
//! compiles, then each mistake. Hidden from the documentation;
//! `tests/errors.rs` holds each to its `// error:` comment.
//!
//! A key that is a UUID, made by zeste or the database; one that is a text
//! the code gives:
//!
//! ```
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_note")]
//! pub struct Note { pub id: zeste::db::types::Uuid, pub text: String }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_operator", pk = "code", manual_key)]
//! pub struct Operator { pub code: String, pub name: String }
//!
//! let _: zeste::query::KeyOf<Note> = zeste::db::types::Uuid::now_v7();
//! let _: zeste::query::KeyOf<Operator> = "SNCF".to_owned();
//! ```
//!
//! A key of a type zeste cannot read from a URL nor compare:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_measure", pk = "at", manual_key)]
//! pub struct Measure { pub at: f64, pub value: f64 }
//! // error: `f64` cannot be a primary key
//! ```
//!
//! A prefix is lowercase letters and digits, beginning with a letter:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_storage", prefix = "Stor_")]
//! pub struct Storage { pub id: i64 }
//! // error: a prefix is lowercase letters and digits, beginning with a letter (`stor`): its keys are sent as `stor_10`
//! ```
//!
//! Typed keys: a model whose key is its alias (`StationId`, which the
//! derive makes) has keys that are its table's only. A key declared where
//! the model cannot be seen names the table (`zeste::table_key!`), and is
//! the same type. A raw key (a literal, an `i64` read elsewhere) goes
//! anywhere:
//!
//! ```
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_station")]
//! pub struct Station {
//!     pub id: StationId,
//!     #[fk(table = "accounts_user", on_delete = set_null)]
//!     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//! }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "accounts_user")]
//! pub struct User { pub id: UserId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "fleet_wagon")]
//! pub struct Wagon { pub id: WagonId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "timetable_journey")]
//! pub struct Journey {
//!     pub id: JourneyId,
//!     #[fk(Station, on_delete = restrict)]
//!     pub origin_id: StationId,
//! }
//!
//! let station = Station { id: StationId::new(1), manager_id: None };
//! let user = User { id: UserId::new(2) };
//! let mut journey = Journey { id: JourneyId::new(3), origin_id: StationId::new(4) };
//! journey.origin_id = station.id;
//! let _ = journey.origin_id == station.id;
//! let _: Option<UserId> = station.manager_id;
//! let _ = station.manager_id == Some(user.id);
//! let _ = Query::<Journey>::new().filter(Journey::origin_id().eq(Station::id()));
//! let _ = Query::<Journey>::new().filter(Journey::origin_id().eq(4));
//! let _ = Query::<Station>::new().filter(Station::manager_id().eq(user.id));
//! let raw: i64 = journey.origin_id.into_raw();
//! let _ = StationId::new(raw);
//! ```
//!
//! Two tables' keys compared, as values:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_station")]
//! pub struct Station { pub id: StationId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "fleet_wagon")]
//! pub struct Wagon { pub id: WagonId }
//!
//! fn same(station: &Station, wagon: &Wagon) -> bool {
//!     station.id == wagon.id
//! }
//! // error: can't compare `Id<TableKey<11418860347264034834, i64>>` with `Id<TableKey<9871827677836208860, i64>>`
//! ```
//!
//! And as columns, in a query:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_station")]
//! pub struct Station { pub id: StationId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "fleet_wagon")]
//! pub struct Wagon { pub id: WagonId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "timetable_journey")]
//! pub struct Journey {
//!     pub id: JourneyId,
//!     #[fk(Station, on_delete = restrict)]
//!     pub origin_id: StationId,
//! }
//!
//! let wrong = Query::<Journey>::new().filter(Journey::origin_id().eq(Wagon::id()));
//! // error: a `Id<TableKey<11418860347264034834, i64>>` column cannot be compared with `zeste::prelude::Path<Id<TableKey<9871827677836208860, i64>>>`
//! ```
//!
//! A column compared with another table's key, as a value:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_station")]
//! pub struct Station { pub id: StationId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "fleet_wagon")]
//! pub struct Wagon { pub id: WagonId }
//!
//! fn at(wagon: &Wagon) -> Query<Station> {
//!     Query::<Station>::new().filter(Station::id().eq(wagon.id))
//! }
//! // error: a `Id<TableKey<11418860347264034834, i64>>` column cannot be compared with `Id<TableKey<9871827677836208860, i64>>`
//! ```
//!
//! One table's key given for another's:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_station")]
//! pub struct Station { pub id: StationId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "fleet_wagon")]
//! pub struct Wagon { pub id: WagonId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "timetable_journey")]
//! pub struct Journey {
//!     pub id: JourneyId,
//!     #[fk(Station, on_delete = restrict)]
//!     pub origin_id: StationId,
//! }
//!
//! fn leave_from(journey: &mut Journey, wagon: &Wagon) {
//!     journey.origin_id = wagon.id;
//! }
//! // error: expected `11418860347264034834`, found `9871827677836208860`
//! ```
//!
//! A key declared by its table's name is that table's model's key, and no
//! other's:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_station")]
//! pub struct Station {
//!     pub id: StationId,
//!     #[fk(table = "accounts_user", on_delete = set_null)]
//!     pub manager_id: Option<zeste::table_key!("accounts_user")>,
//! }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "fleet_wagon")]
//! pub struct Wagon { pub id: WagonId }
//!
//! fn managed_by(station: &mut Station, wagon: &Wagon) {
//!     station.manager_id = Some(wagon.id);
//! }
//! // error: expected `10122216736221134105`, found `9871827677836208860`
//! ```
//!
//! The two keys of a link given the wrong way round:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "accounts_user")]
//! #[m2m(name = groups, model = Group, through = "accounts_user_groups", from = "user_id", to = "group_id")]
//! pub struct User { pub id: UserId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "accounts_group")]
//! pub struct Group { pub id: GroupId }
//!
//! async fn join(db: &Db, user: &User, group: &Group) -> Result<bool, zeste::db::Error> {
//!     db.link(&USER_GROUPS, group.id, user.id).await
//! }
//! // error: `Id<TableKey<8842442815451591705, i64>>` is not a `Id<TableKey<10122216736221134105, i64>>`, nor the raw key one holds
//! // error: `Id<TableKey<10122216736221134105, i64>>` is not a `Id<TableKey<8842442815451591705, i64>>`, nor the raw key one holds
//! ```
//!
//! The loaders, the links and the trees take the model's keys, typed or
//! raw (`3`, `vec![1, 5]`):
//!
//! ```
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_region", tree = "parent_id")]
//! pub struct Region {
//!     pub id: RegionId,
//!     #[fk(Region, on_delete = cascade)]
//!     pub parent_id: Option<RegionId>,
//! }
//!
//! async fn read(db: &Db, region: &Region) -> Result<(), zeste::db::Error> {
//!     let _ = db.load_one(Query::<Region>::new(), [1, 2]).await?;
//!     let _ = db.load_one(Query::<Region>::new(), [region.id]).await?;
//!     let _ = Region::subtree(1);
//!     let _ = Region::subtree(vec![1, 5]);
//!     let _ = Region::subtree(region.id);
//!     let _ = Region::ancestry(Region::subtree(region.id));
//!     // A query selecting its keys, nullable or not.
//!     let _ = Region::subtree(Query::<Region>::new().select(Region::id()).into_select());
//!     let _ = Region::subtree(Query::<Region>::new().select(Region::parent_id()).into_select());
//!     let _ = Region::descendants(2);
//!     let _ = Region::ancestors_of([region.id]);
//!     Ok(())
//! }
//! ```
//!
//! A loader given another table's keys:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_station")]
//! pub struct Station { pub id: StationId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "fleet_wagon")]
//! pub struct Wagon { pub id: WagonId }
//!
//! async fn read(db: &Db, wagons: &[Wagon]) -> Result<(), zeste::db::Error> {
//!     let _ = db.load_one(Query::<Station>::new(), wagons.iter().map(|w| w.id)).await?;
//!     Ok(())
//! }
//! // error: `Id<TableKey<9871827677836208860, i64>>` is not a `Id<TableKey<11418860347264034834, i64>>`, nor the raw key one holds
//! ```
//!
//! A walk of a tree started from another table's key:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_region", tree = "parent_id")]
//! pub struct Region {
//!     pub id: RegionId,
//!     #[fk(Region, on_delete = cascade)]
//!     pub parent_id: Option<RegionId>,
//! }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_station")]
//! pub struct Station { pub id: StationId }
//!
//! fn below(station: &Station) -> zeste::query::tree::Subtree<Region> {
//!     Region::subtree(station.id)
//! }
//! // error: `Id<TableKey<11418860347264034834, i64>>` is not where a walk of `Region` starts
//! ```
//!
//! A key spelt as the type its alias is, `Id<…>`: the derive's sentence
//! at the field, and the compiler's at the struct (an `Id` is typed by a
//! table, not a model), once per derive that reads the field:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "network_station")]
//! pub struct Station { pub id: StationId }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "fleet_train")]
//! pub struct Train {
//!     pub id: TrainId,
//!     #[fk(Station, on_delete = restrict)]
//!     pub depot_id: Id<Station>,
//! }
//! // error: a key is written with its model's alias (`StationId`, which the derive makes beside the model) or, where the model cannot be seen, `zeste::table_key!("table")`: not as an `Id<…>`
//! // error: `Station` is not what an `Id` is typed by: name a model's key (`StationId`) or a table's (`zeste::table_key!("network_station")`)
//! ```
