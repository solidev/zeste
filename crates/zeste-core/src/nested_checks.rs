//! The compile errors of nested routes (`zeste::api::nesting`, zeste's
//! feature `nested-routes`), as doctests: a baseline that compiles, then each
//! mistake, which must not. Hidden from the documentation; `tests/errors.rs`
//! holds each to its `// error:` comment, built with the features its
//! `// features:` comment names.
//!
//! The baseline: stations under their region (a form named `in_region`),
//! notes under a station and under a station of a region, the test client's
//! calls of a form. Built with the feature.

/// ```
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(under = StationResource, by = station_id),
///            nested(under = StationResource::in_region, by = station_id, flat = false))]
/// #[rule(anyone)]
/// pub struct NoteResource;
///
/// async fn calls(client: zeste::testing::Client) {
///     let _ = client.nested(NoteResource::station, StationId::new(1)).list().await;
///     let _ = client.nested(NoteResource::in_region_station, (1, StationId::new(2))).list().await;
/// }
/// ```
///
/// A `by` that holds another table's key (a region's, under a station):
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(under = StationResource, by = region_id))]
/// #[rule(anyone)]
/// pub struct NoteResource;
/// // error: `by` names no key to the parent's model
/// ```
///
/// A `by` that is no key (a text):
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(under = StationResource, by = text))]
/// #[rule(anyone)]
/// pub struct NoteResource;
/// // error: `by` names no key to the parent's model
/// ```
///
/// A `by` that is no column of the child: the compiler says it.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(under = StationResource, by = statoin_id))]
/// #[rule(anyone)]
/// pub struct NoteResource;
/// // error: named `statoin_id` found for struct `Note`
/// ```
///
/// A form of the parent that does not exist:
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(under = StationResource::in_reigon, by = station_id))]
/// #[rule(anyone)]
/// pub struct NoteResource;
/// // error: has no nested form of the name `under = …` gives it
/// ```
///
/// Two forms of one name (two `nested(..)` under one parent, unnamed):
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(under = StationResource, by = station_id),
///            nested(under = StationResource, by = station_id, flat = false))]
/// #[rule(anyone)]
/// pub struct NoteResource;
/// // error: two nested forms of `NoteResource` are named `station`: name one of them, `nested(name = "…", ..)`
/// ```
///
/// A name that is not a Rust name:
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(name = "in station", under = StationResource, by = station_id))]
/// #[rule(anyone)]
/// pub struct NoteResource;
/// // error: a form's name is a Rust name (`in_region`)
/// ```
///
/// `nested(..)` without its column:
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(under = StationResource))]
/// #[rule(anyone)]
/// pub struct NoteResource;
/// // error: `nested(..)` says the column that holds the parent's key: `by = parent_id`
/// ```
///
/// `nested(..)` without its parent:
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(by = station_id))]
/// #[rule(anyone)]
/// pub struct NoteResource;
/// // error: `nested(..)` says its parent: `under = ParentResource` (or a form of it, `under = ParentResource::name`)
/// ```
///
/// A key `nested(..)` does not know:
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(over = StationResource, by = station_id))]
/// #[rule(anyone)]
/// pub struct NoteResource;
/// // error: unknown key: expected `under = ParentResource`, `by = column`, `name = "…"` or `flat = false`
/// ```
///
/// `flat = false` on a resource without nested forms:
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut, flat = false)]
/// #[rule(anyone)]
/// pub struct NoteResource;
/// // error: `flat = false` is for a resource that has nested forms: `NoteResource` has no `nested(..)`
/// ```
///
/// The test client given another table's key for a form's parent:
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # // features: nested-routes
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_region")]
/// # pub struct Region { pub id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_station")]
/// # pub struct Station { pub id: StationId, #[fk(Region)] pub region_id: RegionId, pub name: String }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_note")]
/// # pub struct Note {
/// #     pub id: NoteId,
/// #     #[fk(Station)]
/// #     pub station_id: StationId,
/// #     #[fk(Region)]
/// #     pub region_id: RegionId,
/// #     pub text: String,
/// # }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Region)]
/// # pub struct RegionOut { pub id: Option<RegionId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Station)]
/// # pub struct StationOut { pub id: Option<StationId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Note)]
/// # pub struct NoteOut { pub id: Option<NoteId> }
/// # #[derive(Resource)]
/// # #[resource(model = Region, path = "regions", out = RegionOut)]
/// # #[rule(anyone)]
/// # pub struct RegionResource;
/// # #[derive(Resource)]
/// # #[resource(model = Station, path = "stations", out = StationOut,
/// #            nested(name = "in_region", under = RegionResource, by = region_id))]
/// # #[rule(anyone)]
/// # pub struct StationResource;
/// #[derive(Resource)]
/// #[resource(model = Note, path = "notes", out = NoteOut,
///            nested(under = StationResource, by = station_id))]
/// #[rule(anyone)]
/// pub struct NoteResource;
///
/// async fn calls(client: zeste::testing::Client) {
///     let _ = client.nested(NoteResource::station, RegionId::new(1)).list().await;
/// }
/// // error: these are not the keys of this form's parents
/// ```
#[cfg(feature = "nested-routes")]
pub mod with_the_feature {}

/// Without zeste's feature `nested-routes`, `nested(..)` does not compile
/// (nor `flat`), and says which feature to turn on. Built without it.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::{Resource, Serializer};
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_train")]
/// # pub struct Train { pub id: TrainId }
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_wagon")]
/// # pub struct Wagon { pub id: WagonId, #[fk(Train)] pub train_id: TrainId }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Train)]
/// # pub struct TrainOut { pub id: Option<TrainId> }
/// # #[derive(Debug, Clone, Serializer)]
/// # #[serializer(model = Wagon)]
/// # pub struct WagonOut { pub id: Option<WagonId> }
/// # #[derive(Resource)]
/// # #[resource(model = Train, path = "trains", out = TrainOut)]
/// # #[rule(anyone)]
/// # pub struct TrainResource;
/// #[derive(Resource)]
/// #[resource(model = Wagon, path = "wagons", out = WagonOut,
///            nested(under = TrainResource, by = train_id), flat = false)]
/// #[rule(anyone)]
/// pub struct WagonResource;
/// // error: nested routes need zeste's feature `nested-routes`: `zeste = { version = "…", features = ["nested-routes"] }`
/// ```
#[cfg(not(feature = "nested-routes"))]
pub mod without_the_feature {}
