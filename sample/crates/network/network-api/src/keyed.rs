//! Resources of models whose keys are not integers: notes keyed by a
//! UUID, their replies (an integer key, a UUID key to their note), the
//! operators keyed by a code they are given.

use network_models::NoteId;
use network_models::{Note, Operator, Reply};
use zeste::{FilterSet, Resource};

use crate::stations::StationResource;

#[zeste::serializer(model = Note, fields = all, mandatory(id))]
pub struct NoteOut {
    /// Its replies, nested: grouped by the note's UUID.
    #[nested(many, by = Reply::note_id(), on_request)]
    pub replies: Option<Vec<ReplyBrief>>,
}

/// A reply inside its note.
#[zeste::serializer(model = Reply, fields(id, text), mandatory(id))]
pub struct ReplyBrief;

#[zeste::input(model = Note, fields = all)]
pub struct NoteIn;

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Note)]
pub struct NoteFilters {}

// ANCHOR: notes
/// The notes, and those of a station: `/stations/{station}/notes`, and
/// `/regions/{region}/stations/{station}/notes` (the station checked
/// inside its region).
#[derive(Resource)]
#[resource(model = Note, path = "notes", out = NoteOut, input = NoteIn, filters = NoteFilters, delete,
           nested(under = StationResource, by = station_id),
           nested(under = StationResource::in_region, by = station_id))]
#[rule(anyone)]
#[ordering(by(id), default("id"))]
pub struct NoteResource;
// ANCHOR_END: notes

#[zeste::serializer(model = Reply, fields = all, mandatory(id))]
pub struct ReplyOut {
    /// The note, nested: loaded by its UUID.
    #[nested(key = note_id, on_request)]
    pub note_details: Option<NoteOut>,
    /// Its note's text in capitals: an annotation through a key that is a
    /// UUID.
    #[annotated(expr = Reply::note().text().upper(), on_request)]
    pub shouted: Option<String>,
}

#[zeste::input(model = Reply, fields = all)]
pub struct ReplyIn;

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Reply)]
pub struct ReplyFilters {
    /// The replies of a note, by its UUID.
    #[filter(path = Reply::note_id())]
    pub note: Option<NoteId>,
}

/// The replies, and those of a note: `/notes/{note}/replies`, the note's
/// key a prefixed UUID.
#[derive(Resource)]
#[resource(model = Reply, path = "replies", out = ReplyOut, input = ReplyIn, filters = ReplyFilters,
           nested(under = NoteResource, by = note_id))]
#[rule(anyone)]
#[ordering(by(id), default("id"))]
pub struct ReplyResource;

#[zeste::serializer(model = Operator, fields = all, mandatory(code))]
pub struct OperatorOut;

/// Its key is given (`#[model(manual_key)]`): written by the input.
#[zeste::input(model = Operator, fields = all)]
pub struct OperatorIn;

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Operator)]
pub struct OperatorFilters {}

#[derive(Resource)]
#[resource(model = Operator, path = "operators", out = OperatorOut, input = OperatorIn, filters = OperatorFilters, delete)]
#[rule(anyone)]
#[ordering(by(code, name), default("code"))]
pub struct OperatorResource;
