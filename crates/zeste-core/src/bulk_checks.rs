//! The compile errors of the bulk writes (`bulk_create`,
//! `bulk_create_with`, `bulk_update`), as doctests: a baseline that
//! compiles, then each mistake. Hidden from the documentation;
//! `tests/errors.rs` holds each to its `// error:` comment.
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_commune")]
//! # #[unique(on(country_id, insee))]
//! # pub struct Commune {
//! #     pub id: i64, pub country_id: i64, pub insee: String, pub name: String,
//! #     pub postcodes: Vec<String>,
//! # }
//! async fn write(db: &Db, communes: &[Commune]) -> Result<(), zeste::db::Error> {
//!     let _: Vec<Commune> = db.bulk_create(communes).await?;
//!     let _ = db.bulk_create_with(communes, Conflicts::ignore()).await?;
//!     let conflicts = Conflicts::update(CommuneUnique::CountryIdInsee, &[CommuneColumn::Name]);
//!     let _ = db.bulk_create_with(communes, conflicts).await?;
//!     let _: u64 = db.bulk_update(communes, &[CommuneColumn::Postcodes]).await?;
//!     Ok(())
//! }
//! ```
//!
//! A conflict to update targets one of the model's uniques, its enum
//! `<Model>Unique`: columns are no target (many rows have no Django
//! algorithm to fall back to). The compiler's own sentence, which names
//! the enum expected:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_commune")]
//! # pub struct Commune { pub id: i64, pub insee: String, pub name: String }
//! async fn write(db: &Db, communes: &[Commune]) -> Result<(), zeste::db::Error> {
//!     let _ = db
//!         .bulk_create_with(communes, Conflicts::update(&[CommuneColumn::Insee], &[CommuneColumn::Name]))
//!         .await?;
//!     Ok(())
//! }
//! // error: type mismatch resolving `<Commune as Object>::Unique == &[CommuneColumn; 1]`
//! ```
//!
//! An array column whose elements zeste cannot send as text: a bulk
//! write does not compile; `insert` and `save` do. (The compiler says it
//! once for each place the future holds the bound.)
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_route")]
//! # pub struct Route {
//! #     pub id: i64,
//! #     #[column(sql = "geometry(Point,4326)[]")]
//! #     pub points: Vec<zeste::db::geo::Point>,
//! # }
//! async fn write(db: &Db, routes: &[Route]) -> Result<(), zeste::db::Error> {
//!     let _ = db.bulk_create(routes).await?;
//!     Ok(())
//! }
//! // error: a bulk write sends an array column's elements as text, and `zeste::zeste_db::geo::Point` cannot be written as one
//! ```
