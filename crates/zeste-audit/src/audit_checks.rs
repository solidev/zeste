//! The compile errors of the audit log's settings, as doctests: a
//! baseline that compiles, then each mistake. Hidden from the
//! documentation; `tests/errors.rs` (in `zeste`) holds each to its
//! `// error:` comment.
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! # #[zeste::serializer(model = Station, fields = all)]
//! # pub struct StationOut {}
//! #[derive(zeste::Resource)]
//! #[resource(model = Station, path = "stations", out = StationOut)]
//! #[rule(anyone)]
//! pub struct StationResource;
//!
//! let audit = zeste::audit::Audit::new().skip_reads::<StationResource>();
//! # let _ = audit;
//! ```
//!
//! A setting of a type that is not a resource, nor a view (a model):
//!
//! ```compile_fail
//! // features: audit
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! let audit = zeste::audit::Audit::new().skip_reads::<Station>();
//! // error: `Station` is not a resource, nor a view: it hosts no actions
//! ```
