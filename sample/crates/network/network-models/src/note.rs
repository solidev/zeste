//! Note: the table `network_note`.

use crate::{Station, StationId};
use zeste::prelude::*;

/// A note left on a station, keyed by a UUID: made by zeste (a version 7)
/// unless the application has the database make it.
#[derive(Debug, Clone, Model)]
#[model(table = "network_note", prefix = "note", key = zeste::db::types::Uuid)]
pub struct Note {
    pub id: NoteId,
    #[column(max_length = 200)]
    pub text: String,
    #[fk(Station, on_delete = cascade)]
    pub station_id: StationId,
}
