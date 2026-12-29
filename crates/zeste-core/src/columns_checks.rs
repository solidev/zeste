//! The compile errors of the attributes that generate fields from a
//! model (`#[zeste::serializer]`), as doctests: the forms that compile,
//! then each mistake. Hidden from the documentation; `tests/errors.rs`
//! holds each to its `// error:` comment.
//!
//! The forms: every column, a list, every column but some, nothing
//! generated but a field typed by the model (`_`), a unit struct.
//!
//! ```
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_producer")]
//! pub struct Producer { pub id: ProducerId, pub name: String }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_brand")]
//! pub struct Brand {
//!     pub id: BrandId,
//!     #[column(max_length = 100)]
//!     pub code: String,
//!     pub name: Option<String>,
//!     #[column(max_length = 3)]
//!     pub r#type: String,
//!     #[fk(Producer)]
//!     pub producer_id: Option<ProducerId>,
//! }
//!
//! #[zeste::serializer(model = Brand, fields = all, mandatory(id))]
//! pub struct BrandOut {
//!     #[nested(key = producer_id)]
//!     pub producer_details: Option<Option<ProducerShortOut>>,
//! }
//!
//! #[zeste::serializer(model = Producer, fields(id, name))]
//! pub struct ProducerShortOut;
//!
//! #[zeste::serializer(model = Brand, fields = all, exclude(producer, type))]
//! pub struct BrandShortOut {
//!     #[field(on_request)]
//!     pub name: _,
//! }
//!
//! #[zeste::serializer(model = Brand, keys = columns)]
//! pub struct BrandKeyOut {
//!     pub producer_id: _,
//! }
//!
//! fn read(out: BrandOut, short: BrandShortOut, key: BrandKeyOut) {
//!     let _: Option<BrandId> = out.id;
//!     let _: Option<String> = out.code;
//!     let _: Option<Option<String>> = short.name;
//!     let _: Option<Option<ProducerId>> = key.producer_id;
//! }
//! ```
//!
//! A name of `exclude(..)` that is no column:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, fields = all, exclude(nmae))]
//! pub struct BrandOut;
//! // error: `exclude(..)` names `nmae`: `Brand` has no such column
//! ```
//!
//! A key named by its column, when it is sent under its relation's name:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_producer")]
//! # pub struct Producer { pub id: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, #[fk(Producer)] pub producer_id: i64 }
//! #[zeste::serializer(model = Brand, fields(id, producer_id))]
//! pub struct BrandOut;
//! // error: `fields(..)` names `producer_id`: it is sent as `producer`; name it so, or say `keys = columns`
//! ```
//!
//! `exclude(..)` without `fields = all`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, fields(id), exclude(code))]
//! pub struct BrandOut;
//! // error: `exclude(..)` goes with `fields = all`
//! ```
//!
//! `fields` said twice:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, fields = all, fields(id))]
//! pub struct BrandOut;
//! // error: `fields` is said twice: `fields = all`, or `fields(..)`
//! ```
//!
//! A field written and excluded:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, fields = all, exclude(code))]
//! pub struct BrandOut {
//!     #[field(on_request)]
//!     pub code: _,
//! }
//! // error: `code` is excluded and written: remove one
//! ```
//!
//! A name of `mandatory(..)` that is no field:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, fields(id), mandatory(code))]
//! pub struct BrandOut;
//! // error: `mandatory(..)` names `code`: not a field of `BrandOut`
//! ```
//!
//! A field written that is no column and has no kind:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, fields = all)]
//! pub struct BrandOut {
//!     pub nmae: Option<String>,
//! }
//! // error: `nmae` is not a column of `Brand`: a field of another kind says so (`#[annotated]`, `#[computed]`, `#[nested]`…), or `column = …` names the column
//! ```
//!
//! `_` on a field of another kind:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, fields = all)]
//! pub struct BrandOut {
//!     #[annotated(expr = Brand::code().upper())]
//!     pub upper: _,
//! }
//! // error: `_` takes a column's type: this field is of another kind, its type is written
//! ```
//!
//! A type written that is not the model's:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, fields = all)]
//! pub struct BrandOut {
//!     pub code: Option<i32>,
//! }
//! // error: mismatched types
//! ```
//!
//! The derives written below the attribute, which writes them:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, fields = all)]
//! #[derive(Debug)]
//! pub struct BrandOut;
//! // error: `#[zeste::serializer]` derives `Debug`, `Clone` and `Serializer` itself: remove them from `#[derive(..)]`
//! ```
//!
//! A key the attribute does not take:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, feilds = all)]
//! pub struct BrandOut;
//! // error: unknown key: expected `model`, `fields`, `exclude(..)`, `keys`, `mandatory`, `times`, `i18n`, `alias`, `prefix`, `skip_nulls` or `parameters`
//! ```
//!
//! A model that is not one (a model is a macro too, which its derive
//! writes):
//!
//! ```compile_fail
//! pub struct Brand { pub id: i64 }
//! #[zeste::serializer(model = Brand, fields = all)]
//! pub struct BrandOut;
//! // error: cannot find macro `Brand` in this scope
//! ```
//!
//! `times = local` on a model without a time:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub code: String }
//! #[zeste::serializer(model = Brand, fields = all, times = local)]
//! pub struct BrandOut;
//! // error: `times = local`: `Brand` has no `Timestamp` column
//! ```
//!
//! A format of times zeste does not have:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: i64, pub created: zeste::query::jiff::Timestamp }
//! #[zeste::serializer(model = Brand, fields = all, times = iso)]
//! pub struct BrandOut;
//! // error: expected `times = local`
//! ```
