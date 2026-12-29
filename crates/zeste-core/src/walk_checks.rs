//! The compile errors of the tree walks and of unions, typed: a walk's
//! CTE is a `Cte<Descent<M>>` or a `Cte<Ascent<M>>` whose columns are read
//! with `c()`, `with_start()` gives `(start, key)` pairs of the model's
//! keys, a union unites the model's rows or the same selected columns.
//! As doctests: a baseline that compiles, then each mistake. Hidden from
//! the documentation; `tests/errors.rs` holds each to its `// error:`
//! comment.
//!
//! The models: regions in a tree, and their stations, keyed by typed keys.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! #[derive(Debug, Row)]
//! #[row(cte)]
//! pub struct Named { pub name: String, pub rank: i64 }
//!
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let below = Region::descendants(2);
//!     let stations = Query::<Station>::new()
//!         .with(&below)
//!         .join_cte(&below.r(), Station::region_id().eq(below.c().key()))
//!         .select((Station::name(), below.c().depth()));
//!     let _: Vec<(String, i64)> = db.rows(&stations).await?;
//!     let pairs = db.rows(&Region::ancestry(vec![3, 4]).with_start()).await?;
//!     let _: Vec<(RegionId, RegionId)> = pairs;
//!     let up = Region::ancestors_of([RegionId::new(3)]);
//!     let _ = Query::<Region>::new()
//!         .with(&up)
//!         .join_cte(&up.r(), Region::id().eq(up.c().key()))
//!         .select((up.c().start(), Region::name()))
//!         .order_by([up.c().start().asc(), up.c().height().desc()]);
//!     let tree = Region::tree_by_text(Region::name().expr());
//!     let _ = Query::<Region>::new().with_tree(&tree).select((tree.key(), tree.path()));
//!
//!     let names = Query::<Station>::new()
//!         .select(Station::name())
//!         .union(Query::<Region>::new().select(Region::name()));
//!     let _: Vec<(String,)> = db.rows(&names).await?;
//!     let named = Query::<Station>::new()
//!         .select(Named::columns((Station::name(), func::int(1))))
//!         .union_all(Query::<Region>::new().select(Named::columns((Region::name(), func::int(0)))));
//!     let named = named.clone().order_by([named.c().rank().asc()]);
//!     let _: Vec<Named> = db.rows(&named).await?;
//!     let _ = Query::<Station>::new().union(Query::<Station>::new()).select(Station::name());
//!     Ok(())
//! }
//! ```
//!
//! A walk's column misspelt: the compiler's words.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! fn f(below: &Cte<zeste::query::tree::Descent<Region>>) {
//!     let _ = below.c().strat();
//! }
//! // error: no method named `strat` found for struct `DescentColumns<M>` in the current scope
//! ```
//!
//! A walk's column named by text, as before the walks were typed (its key
//! was `id`, it is `key` now): refused, the columns are read with `c()`.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! fn f() -> Cond {
//!     let below = Region::descendants(2);
//!     Station::region_id().eq(below.col::<RegionId>("id"))
//! }
//! // error: the columns of a `Cte<Descent<Region>>` are typed: read them with `c()`, not named by text
//! ```
//!
//! The same through a read of the walk under an alias, and `select` by text:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! fn f() {
//!     let up = Region::ancestors_of([RegionId::new(3)]);
//!     let _ = up.r().alias("u").col::<i64>("height");
//!     let _ = up.select("key");
//! }
//! // error: the columns of a `Cte<Ascent<Region>>` are typed: read them with `c()`, not named by text
//! ```
//!
//! A walk's key compared with another table's key:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! fn f() -> Cond {
//!     let below = Region::descendants(2);
//!     Station::id().eq(below.c().key())
//! }
//! // error: a `Id<TableKey<15176298469815119672, i64>>` column cannot be compared with `zeste::prelude::Typed<Id<TableKey<1567426774426197144, i64>>>`
//! ```
//!
//! A walk's pairs read as raw keys: the compiler's words, the keys are the model's.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let pairs: Vec<(i64, i64)> = db.rows(&Region::ancestry(3).with_start()).await?;
//!     Ok(())
//! }
//! // The compiler's words; its note: expected `Vec<(i64, i64)>`, found `Vec<(Id<…>, Id<…>)>`.
//! // error: `?` operator has incompatible types
//! ```
//!
//! The same, the rows' type given to `rows`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let pairs = db.rows::<(i64, i64)>(&Region::ancestry(3).with_start()).await?;
//!     Ok(())
//! }
//! // error: the rows of `CteRows<(Id<TableKey<1567426774426197144, i64>>, Id<TableKey<1567426774426197144, i64>>)>` are not read as `(i64, i64)`
//! ```
//!
//! A tree of another model: the compiler's words.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! let tree = Region::tree(Region::id().expr());
//! let _ = Query::<Station>::new().with_tree(&tree);
//! // error: mismatched types
//! ```
//!
//! A union of the model's rows and of selected columns:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! let _ = Query::<Station>::new().union(Query::<Station>::new().select(Station::name()));
//! // error: `zeste::prelude::Query<Station>` and `zeste::prelude::Query<Station, (std::string::String,)>` are not two branches of one union
//! ```
//!
//! A union of two models' rows:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! let _ = Query::<Station>::new().union(Query::<Region>::new());
//! // error: a union of two models unites selected columns, and these branches read the model's rows (`Untyped`)
//! ```
//!
//! A union of columns of other types:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! let _ = Query::<Station>::new()
//!     .select(Station::id())
//!     .union(Query::<Region>::new().select(Region::name()));
//! // error: `zeste::prelude::Query<Station, (Id<TableKey<15176298469815119672, i64>>,)>` and `zeste::prelude::Query<Region, (std::string::String,)>` are not two branches of one union
//! ```
//!
//! A union made by an extra, of a branch that selects its own columns:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! const SCORE: Extra<i64> = Extra::new("score");
//! let _ = SCORE.union([
//!     (Query::<Station>::new().select(Station::name()), func::int(1)),
//!     (Query::<Station>::new().select(Station::name()), func::int(0)),
//! ]);
//! // error: a union with an extra unites the model's rows, and this branch selects `(std::string::String,)`
//! ```
//!
//! The columns of a union of tuples, which have no names:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", tree = "parent_id")]
//! # pub struct Region {
//! #     pub id: RegionId, pub name: String,
//! #     #[fk(Region, on_delete = set_null)] pub parent_id: Option<RegionId>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: StationId, pub name: String,
//! #     #[fk(Region)] pub region_id: RegionId,
//! # }
//! let names = Query::<Station>::new()
//!     .select(Station::name())
//!     .union(Query::<Region>::new().select(Region::name()));
//! let _ = names.c();
//! // error: the method `c` exists for struct `zeste::prelude::Union<(std::string::String,)>`, but its trait bounds were not satisfied
//! ```
