//! The compile errors of `#[zeste::input]` and of what a creation writes
//! (`hooks_write(..)`, the required columns, what the behaviours write), as
//! doctests: the forms that compile, then each mistake. Hidden from the
//! documentation; `tests/errors.rs` holds each to its `// error:`
//! comment. The mistakes `#[zeste::input]` shares with
//! `#[zeste::serializer]` (`fields`, `exclude`) are `columns_checks`'.
//!
//! The forms: every column but those a behaviour writes, a field written
//! over a generated one (`_`), a field that writes no column, the hooks
//! writing a required column.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # use zeste::api::resource::Writes;
//! # use zeste::behaviours::Tracking;
//! # use zeste::query::jiff::Timestamp;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_brand")]
//! pub struct Brand {
//!     pub id: BrandId,
//!     #[column(max_length = 100, unique)]
//!     pub code: String,
//!     pub name: Option<String>,
//!     #[column(default = 1)]
//!     pub rank: i32,
//!     pub created: Timestamp,
//!     pub updated: Timestamp,
//! }
//!
//! #[zeste::serializer(model = Brand, fields = all)]
//! pub struct BrandOut;
//!
//! #[zeste::input(model = Brand, fields = all, exclude(created, updated))]
//! pub struct BrandIn {
//!     #[input(min = 0)]
//!     pub rank: _,
//!     #[input(skip)]
//!     pub note: Option<String>,
//! }
//!
//! #[derive(Resource)]
//! #[resource(model = Brand, path = "brands", out = BrandOut, input = BrandIn,
//!            behaviours(Tracking))]
//! #[rule(anyone)]
//! pub struct BrandResource;
//!
//! #[zeste::input(model = Brand, fields(name, rank))]
//! pub struct BrandNameIn;
//!
//! #[derive(Resource)]
//! #[resource(model = Brand, path = "named", out = BrandOut, input = BrandNameIn,
//!            behaviours(Tracking), hooks, hooks_write(code))]
//! #[rule(anyone)]
//! pub struct BrandNameResource;
//! impl Writes for BrandNameResource {}
//!
//! fn read(input: BrandIn) {
//!     let _: Option<String> = input.code;
//!     let _: Option<Option<String>> = input.name;
//!     let _: Option<i32> = input.rank;
//! }
//! ```
//!
//! A column a behaviour needs but the client writes, offered by a
//! generated input: `flags` (`Flags`), the logo's key (`Logo`, sent as
//! `logo`), `content_src` (`Content`, the model's). What they write on a
//! creation (their `WRITES`: `content_html`) is left out.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # use zeste::behaviours::{Content, Flags};
//! # use zeste::images::{Logo, LogoField};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_image")]
//! # pub struct Image { pub id: ImageId, #[column(max_length = 500)] pub file: String }
//! # #[zeste::serializer(model = Image)]
//! # pub struct ImageOut;
//! # #[zeste::input(model = Image, fields = all)]
//! # pub struct ImageIn;
//! # #[derive(Resource)]
//! # #[resource(model = Image, path = "images", out = ImageOut, input = ImageIn)]
//! # #[rule(anyone)]
//! # pub struct ImageResource;
//! # pub struct BrandLogo;
//! # impl LogoField for BrandLogo {
//! #     type Images = ImageResource;
//! #     type Changes = ImageIn;
//! #     const COLUMN: &'static str = "logo_id";
//! # }
//! #[zeste::with_fields(zeste::behaviours::flags, zeste::behaviours::content)]
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_brand", behaviours(Content))]
//! pub struct Brand {
//!     pub id: BrandId,
//!     pub code: String,
//!     #[fk(Image, on_delete = set_null, name = logo)]
//!     pub logo_id: Option<ImageId>,
//! }
//!
//! #[zeste::serializer(model = Brand)]
//! pub struct BrandOut;
//!
//! #[zeste::input(model = Brand, fields = all, exclude(content_html))]
//! pub struct BrandIn;
//!
//! #[derive(Resource)]
//! #[resource(model = Brand, path = "brands", out = BrandOut, input = BrandIn,
//!            behaviours(Flags, Logo<BrandLogo>))]
//! #[rule(anyone)]
//! pub struct BrandResource;
//!
//! fn read(input: BrandIn) {
//!     let _: Option<Vec<String>> = input.flags;
//!     let _: Option<Option<ImageId>> = input.logo_id;
//!     let _: Option<String> = input.content_src;
//! }
//! ```
//!
//! A required column nothing writes (`code`):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: BrandId, pub code: String, pub name: Option<String> }
//! # #[zeste::serializer(model = Brand)]
//! # pub struct BrandOut;
//! #[zeste::input(model = Brand, fields(name))]
//! pub struct BrandIn;
//!
//! #[derive(Resource)]
//! #[resource(model = Brand, path = "brands", out = BrandOut, input = BrandIn)]
//! #[rule(anyone)]
//! pub struct BrandResource;
//! // error: a creation of `Brand` needs `code` (NOT NULL, no default), and neither the resource's input nor a behaviour writes it: write it in the input, give the column a `db_default`, or say that the hooks write it, `hooks_write(code)`
//! ```
//!
//! A required column a behaviour needs but does not write (`Flags`'
//! `flags`, without the field group's default): the input must write it.
//!
//! ```compile_fail
//! # // features: behaviours
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # use zeste::behaviours::Flags;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: BrandId, pub code: String, pub flags: Vec<String> }
//! # #[zeste::serializer(model = Brand)]
//! # pub struct BrandOut;
//! #[zeste::input(model = Brand, fields = all, exclude(flags))]
//! pub struct BrandIn;
//!
//! #[derive(Resource)]
//! #[resource(model = Brand, path = "brands", out = BrandOut, input = BrandIn,
//!            behaviours(Flags))]
//! #[rule(anyone)]
//! pub struct BrandResource;
//! // error: a creation of `Brand` needs `flags` (NOT NULL, no default), and neither the resource's input nor a behaviour writes it: write it in the input, give the column a `db_default`, or say that the hooks write it, `hooks_write(flags)`
//! ```
//!
//! A column a behaviour writes, offered by a generated input:
//!
//! ```compile_fail
//! # // features: behaviours
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # use zeste::behaviours::Tracking;
//! # use zeste::query::jiff::Timestamp;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand {
//! #     pub id: BrandId, pub code: String, pub created: Timestamp, pub updated: Timestamp,
//! # }
//! # #[zeste::serializer(model = Brand)]
//! # pub struct BrandOut;
//! #[zeste::input(model = Brand, fields = all)]
//! pub struct BrandIn;
//!
//! #[derive(Resource)]
//! #[resource(model = Brand, path = "brands", out = BrandOut, input = BrandIn,
//!            behaviours(Tracking))]
//! #[rule(anyone)]
//! pub struct BrandResource;
//! // error: `created` is written by a behaviour of `Brand` or of its resource: leave it out of the input, `exclude(created)`
//! ```
//!
//! `hooks_write(..)` naming no column:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # use zeste::api::resource::Writes;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: BrandId, pub code: String }
//! # #[zeste::serializer(model = Brand)]
//! # pub struct BrandOut;
//! # #[zeste::input(model = Brand, fields = all)]
//! # pub struct BrandIn;
//! #[derive(Resource)]
//! #[resource(model = Brand, path = "brands", out = BrandOut, input = BrandIn,
//!            hooks, hooks_write(nmae))]
//! #[rule(anyone)]
//! pub struct BrandResource;
//! impl Writes for BrandResource {}
//! // error: `hooks_write(..)` names `nmae`: `Brand` has no such column
//! ```
//!
//! `hooks_write(..)` naming a column the input writes:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # use zeste::api::resource::Writes;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: BrandId, pub code: String }
//! # #[zeste::serializer(model = Brand)]
//! # pub struct BrandOut;
//! # #[zeste::input(model = Brand, fields = all)]
//! # pub struct BrandIn;
//! #[derive(Resource)]
//! #[resource(model = Brand, path = "brands", out = BrandOut, input = BrandIn,
//!            hooks, hooks_write(code))]
//! #[rule(anyone)]
//! pub struct BrandResource;
//! impl Writes for BrandResource {}
//! // error: `hooks_write(..)` names `code`, which `BrandIn` writes
//! ```
//!
//! `hooks_write(..)` without `hooks`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: BrandId, pub code: String }
//! # #[zeste::serializer(model = Brand)]
//! # pub struct BrandOut;
//! # #[zeste::input(model = Brand, fields = all)]
//! # pub struct BrandIn;
//! #[derive(Resource)]
//! #[resource(model = Brand, path = "brands", out = BrandOut, input = BrandIn,
//!            hooks_write(code))]
//! #[rule(anyone)]
//! pub struct BrandResource;
//! // error: `hooks_write(..)` says which columns the hooks write: add `hooks` and write them in `Writes::creating`
//! ```
//!
//! The model's key, written by an input:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: BrandId, pub code: String }
//! #[zeste::input(model = Brand, fields(id, code))]
//! pub struct BrandIn;
//! // error: `id` is not written by an input: the model's key, a generated column or one read through SQL
//! ```
//!
//! A field of no column, which does not say so:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: BrandId, pub code: String }
//! #[zeste::input(model = Brand, fields = all)]
//! pub struct BrandIn {
//!     pub note: Option<String>,
//! }
//! // error: `note` is not a column of `Brand`: a field that writes none says so (`skip`, `m2m = …`), or `column = …` names the column
//! ```
//!
//! `_` on a field that writes no column of its name:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: BrandId, pub code: String }
//! #[zeste::input(model = Brand, fields = all)]
//! pub struct BrandIn {
//!     #[input(skip)]
//!     pub note: _,
//! }
//! // error: `_` takes a column's type: this field writes no column of its name, its type is written
//! ```
//!
//! The derives `#[zeste::input]` writes, written again:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Resource;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_brand")]
//! # pub struct Brand { pub id: BrandId, pub code: String }
//! #[zeste::input(model = Brand, fields = all)]
//! #[derive(Debug)]
//! pub struct BrandIn;
//! // error: `#[zeste::input]` derives `Debug` and `Input` itself: remove them from `#[derive(..)]`
//! ```
//!
//! `fk = true` on a field: `fk` alone checks the key.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_line")]
//! # pub struct Line { pub id: LineId, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_stop")]
//! # pub struct Stop { pub id: StopId, #[fk(Line)] pub line_id: LineId }
//! #[zeste::input(model = Stop, fields = all)]
//! pub struct StopIn {
//!     #[input(fk = true)]
//!     pub line_id: _,
//! }
//! // error: `fk` takes nothing (check the key), a model (`fk = Model`) or `false` (do not check it)
//! ```
//!
//! `fk = 3` on a field:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_line")]
//! # pub struct Line { pub id: LineId, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_stop")]
//! # pub struct Stop { pub id: StopId, #[fk(Line)] pub line_id: LineId }
//! #[zeste::input(model = Stop, fields = all)]
//! pub struct StopIn {
//!     #[input(fk = 3)]
//!     pub line_id: _,
//! }
//! // error: `fk` takes nothing (check the key), a model (`fk = Model`) or `false` (do not check it)
//! ```
//!
//! `fk` on the struct without `false`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_line")]
//! # pub struct Line { pub id: LineId, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_stop")]
//! # pub struct Stop { pub id: StopId, #[fk(Line)] pub line_id: LineId }
//! #[zeste::input(model = Stop, fields = all, fk = true)]
//! pub struct StopIn;
//! // error: expected `fk = false`: the input's keys are not checked (a field says `fk` to check its own)
//! ```
