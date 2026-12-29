//! The compile errors of a type of chrono's where jiff's is meant (a port
//! that forgot a field), as doctests: the forms that compile, then each
//! mistake. Hidden from the documentation; `tests/errors.rs` holds each to
//! its `// error:` comment.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{FilterSet, Input, Serializer};
//! use zeste::db::jiff::Timestamp;
//! use zeste::db::jiff::civil::{Date, DateTime, Time};
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_journey")]
//! pub struct Journey {
//!     pub id: i64,
//!     pub departs_at: Timestamp,
//!     pub local: Option<DateTime>,
//!     pub day: Date,
//!     pub gate_closes: Option<Time>,
//! }
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Journey)]
//! pub struct JourneyOut { pub departs_at: Option<Timestamp>, pub day: Option<Date> }
//!
//! #[derive(Debug, Input)]
//! #[input(model = Journey)]
//! pub struct JourneyIn { pub departs_at: Option<Timestamp>, pub day: Option<Date> }
//!
//! #[derive(Debug, Default, FilterSet)]
//! #[filterset(model = Journey)]
//! pub struct JourneyFilters {
//!     #[filter(path = Journey::departs_at(), lookup = ge)]
//!     pub from: Option<Timestamp>,
//! }
//! ```
//!
//! A column of a model:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone)] pub struct Utc;
//! # #[derive(Debug, Clone)] pub struct DateTime<Tz>(Tz);
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_journey")]
//! pub struct Journey { pub id: i64, pub departs_at: DateTime<Utc> }
//! // error: `DateTime<Utc>` is chrono's: zeste's dates and times are jiff's, write `Timestamp` (zeste::db::jiff::Timestamp)
//! ```
//!
//! A date, a time, a moment of no zone, each told its own name:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone)] pub struct NaiveDate;
//! # #[derive(Debug, Clone)] pub struct NaiveTime;
//! # #[derive(Debug, Clone)] pub struct NaiveDateTime;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_journey")]
//! pub struct Journey {
//!     pub id: i64,
//!     pub day: NaiveDate,
//!     // error: `NaiveDate` is chrono's: zeste's dates and times are jiff's, write `Date` (zeste::db::jiff::civil::Date)
//!     pub gate_closes: Option<NaiveTime>,
//!     // error: `NaiveTime` is chrono's: zeste's dates and times are jiff's, write `Time` (zeste::db::jiff::civil::Time)
//!     pub local: NaiveDateTime,
//!     // error: `NaiveDateTime` is chrono's: zeste's dates and times are jiff's, write `DateTime` (zeste::db::jiff::civil::DateTime)
//! }
//! ```
//!
//! A field of a serializer:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone)] pub struct Utc;
//! # #[derive(Debug, Clone)] pub struct DateTime<Tz>(Tz);
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_journey")]
//! # pub struct Journey { pub id: i64, pub departs_at: zeste::db::jiff::Timestamp }
//! #[derive(Serializer)]
//! #[serializer(model = Journey)]
//! pub struct JourneyOut { pub departs_at: Option<DateTime<Utc>> }
//! // error: `DateTime<Utc>` is chrono's: zeste's dates and times are jiff's, write `Timestamp` (zeste::db::jiff::Timestamp)
//! ```
//!
//! A field of an input:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Input;
//! # #[derive(Debug, Clone)] pub struct Utc;
//! # #[derive(Debug, Clone)] pub struct DateTime<Tz>(Tz);
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_journey")]
//! # pub struct Journey { pub id: i64, pub departs_at: zeste::db::jiff::Timestamp }
//! #[derive(Input)]
//! #[input(model = Journey)]
//! pub struct JourneyIn { pub departs_at: Option<DateTime<Utc>> }
//! // error: `DateTime<Utc>` is chrono's: zeste's dates and times are jiff's, write `Timestamp` (zeste::db::jiff::Timestamp)
//! ```
//!
//! A filter:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::FilterSet;
//! # #[derive(Debug, Clone)] pub struct Utc;
//! # #[derive(Debug, Clone)] pub struct DateTime<Tz>(Tz);
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_journey")]
//! # pub struct Journey { pub id: i64, pub departs_at: zeste::db::jiff::Timestamp }
//! #[derive(FilterSet)]
//! #[filterset(model = Journey)]
//! pub struct JourneyFilters {
//!     #[filter(path = Journey::departs_at(), lookup = ge)]
//!     pub from: Option<DateTime<Utc>>,
//! }
//! // error: `DateTime<Utc>` is chrono's: zeste's dates and times are jiff's, write `Timestamp` (zeste::db::jiff::Timestamp)
//! ```
