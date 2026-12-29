//! Note: the table `railway_note`.

use super::{Station, StationId};
use zeste::prelude::*;

/// What travellers are told of a station.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_note")]
pub struct Note {
    pub id: NoteId,
    #[fk(Station, on_delete = cascade)]
    pub station_id: StationId,
    pub text: String,
}
