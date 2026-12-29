//! What goes out of a station, and what can be written.

use crate::Station;

/// A station as it goes out: every column.
#[zeste::serializer(model = Station, fields = all, mandatory(id))]
pub struct StationOut;

/// What a client sends: the key is the database's.
#[zeste::input(model = Station, fields = all)]
pub struct StationIn;
