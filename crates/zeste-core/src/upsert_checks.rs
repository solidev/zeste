//! The compile errors of batch W's reads and writes (`latest`,
//! `earliest`, the upserts, the bulk writes), as doctests: a baseline
//! that compiles, then each mistake. Hidden from the documentation;
//! `tests/errors.rs` holds each to its `// error:` comment.
//!
//! The models: a region and its stations (a reverse relation).
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub opened: Option<jiff::civil::Date>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let all = Query::<Station>::new();
//!     let _: Option<Station> = db.first(&all).await?;
//!     let _: Option<Station> = db.last(&all).await?;
//!     let _: Option<Station> = db.latest(&all, |s| s.opened()).await?;
//!     let _: Option<Station> = db.earliest(&all, |s| (s.region().name(), s.id())).await?;
//!     Ok(())
//! }
//! ```
//!
//! `latest` through a relation to many: each row has several values.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let _ = db.latest(&Query::<Region>::new(), |r| r.stations().name()).await?;
//!     Ok(())
//! }
//! // error: `latest` and `earliest` order by paths of one value per row: `zeste::prelude::Path<std::string::String, Many>` is not one
//! ```
//!
//! A model's uniques are the variants of its `<Model>Unique`: its key,
//! each `#[column(unique)]`, each `#[unique(on(..))]` (a constraint, or a
//! unique index with `index`, partial with `where`), named from their
//! columns or by `variant = …`:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::query::Unique;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_zone")]
//! #[unique(on(storage_id, kind))]
//! #[unique(on(storage_id, code), where = "code <> ''", index, name = "t_zone_code", variant = ByCode)]
//! pub struct Zone {
//!     pub id: i64,
//!     #[column(unique)]
//!     pub slug: String,
//!     pub storage_id: i64,
//!     pub kind: String,
//!     pub code: String,
//! }
//!
//! assert_eq!(ZoneUnique::Id.columns(), ["id"]);
//! assert_eq!(ZoneUnique::Slug.columns(), ["slug"]);
//! assert_eq!(ZoneUnique::StorageIdKind.columns(), ["storage_id", "kind"]);
//! assert_eq!(ZoneUnique::ByCode.condition(), Some("code <> ''"));
//! ```
//!
//! A condition without `index`: a constraint cannot have one.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_zone")]
//! #[unique(on(storage_id, code), where = "code <> ''")]
//! pub struct Zone { pub id: i64, pub storage_id: i64, pub code: String }
//! // error: a unique with a condition is a partial unique index, which a constraint cannot be: add `index`, #[unique(on(..), where = "…", index)]
//! ```
//!
//! Two uniques of one variant: a constraint and a partial index on the
//! same columns.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_zone")]
//! #[unique(on(storage_id, code))]
//! #[unique(on(storage_id, code), where = "code <> ''", index, name = "t_zone_code")]
//! pub struct Zone { pub id: i64, pub storage_id: i64, pub code: String }
//! // error: two uniques of `Zone` are the variant `ZoneUnique::StorageIdCode`: name one with `variant = …`, #[unique(on(..), variant = …)]
//! ```
//!
//! The upserts: the object, what its row is found by (a unique of its
//! model, or its columns), the columns an update writes.
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_country")]
//! # pub struct Country { pub id: i64, #[column(unique)] pub code: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_commune")]
//! # #[unique(on(country_id, insee))]
//! # pub struct Commune { pub id: i64, pub country_id: i64, pub insee: String, pub name: String }
//! async fn write(db: &Db, commune: &Commune) -> Result<(), zeste::db::Error> {
//!     let (_, _): (Commune, bool) = db.get_or_create(commune, CommuneUnique::CountryIdInsee).await?;
//!     let _ = db.get_or_create(commune, &[CommuneColumn::Name]).await?;
//!     let _ = db
//!         .update_or_create(commune, CommuneUnique::CountryIdInsee, &[CommuneColumn::Name])
//!         .await?;
//!     Ok(())
//! }
//! ```
//!
//! Another model's unique:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_country")]
//! # pub struct Country { pub id: i64, #[column(unique)] pub code: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_commune")]
//! # pub struct Commune { pub id: i64, pub country_id: i64, pub insee: String }
//! async fn write(db: &Db, commune: &Commune) -> Result<(), zeste::db::Error> {
//!     let _ = db.get_or_create(commune, CountryUnique::Code).await?;
//!     Ok(())
//! }
//! // error: `CountryUnique` is not a unique of `Commune`
//! // error: `CountryUnique` is not a unique nor columns of `Commune`
//! ```
//!
//! Another model's columns, as what the row is found by:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_country")]
//! # pub struct Country { pub id: i64, #[column(unique)] pub code: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_commune")]
//! # pub struct Commune { pub id: i64, pub country_id: i64, pub insee: String }
//! async fn write(db: &Db, commune: &Commune) -> Result<(), zeste::db::Error> {
//!     let _ = db.get_or_create(commune, &[CountryColumn::Code]).await?;
//!     Ok(())
//! }
//! // error: `CountryColumn` is not a column of `Commune`
//! ```
//!
//! And as the columns an update writes:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_country")]
//! # pub struct Country { pub id: i64, #[column(unique)] pub code: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_commune")]
//! # pub struct Commune { pub id: i64, pub country_id: i64, #[column(unique)] pub insee: String }
//! async fn write(db: &Db, commune: &Commune) -> Result<(), zeste::db::Error> {
//!     let _ = db.update_or_create(commune, CommuneUnique::Insee, &[CountryColumn::Code]).await?;
//!     Ok(())
//! }
//! // error: `CountryColumn` is not a column of `Commune`
//! ```
//!
//! A unique the model does not declare has no variant: the compiler's
//! own sentence, the one place zeste has none. So has a unique index
//! written in SQL (`#[index(unique, sql = "…")]`), whose columns zeste
//! does not know:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_item")]
//! # #[index(name = "t_item_hash", unique, sql = "(md5(label))")]
//! # pub struct Item { pub id: i64, pub label: String }
//! async fn write(db: &Db, item: &Item) -> Result<(), zeste::db::Error> {
//!     let _ = db.get_or_create(item, ItemUnique::Label).await?;
//!     Ok(())
//! }
//! // error: no variant, associated function, or constant named `Label` found for enum `ItemUnique` in the current scope
//! ```
