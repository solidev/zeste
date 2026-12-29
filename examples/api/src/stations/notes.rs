//! The notes of the stations, under them only: `/stations/{station}/notes`
//! and `/regions/{region}/stations/{station}/notes`.

use zeste::{FilterSet, Resource};

use super::StationResource;
use crate::models::Note;
use crate::shared::at_station;

/// A note as it goes out.
#[zeste::serializer(model = Note, fields = all, mandatory(id))]
pub struct NoteOut;

/// What can be written of a note: the station is the URL's.
#[zeste::input(model = Note, fields = all, exclude(station))]
pub struct NoteIn;

/// `?city=…`, and a text.
#[zeste::with_fields(at_station(Root = Note))]
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Note)]
pub struct NoteFilters {
    #[filter(path = Note::text(), lookup = icontains)]
    pub text: Option<String>,
}

/// Everyone reads the notes; the staff writes them.
#[derive(Resource)]
#[resource(
    model = Note,
    path = "notes",
    out = NoteOut,
    input = NoteIn,
    filters = NoteFilters,
    delete,
    nested(under = StationResource, by = station_id, flat = false),
    nested(name = "in_region_station", under = StationResource::in_region, by = station_id)
)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve))]
#[ordering(by(id), default("id"))]
pub struct NoteResource;
