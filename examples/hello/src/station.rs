//! Station: the table `hello_station`.

use zeste::prelude::*;

/// A station.
#[derive(Debug, Clone, Model)]
#[model(table = "hello_station")]
pub struct Station {
    pub id: StationId,
    #[column(max_length = 200)]
    pub name: String,
    #[column(max_length = 100)]
    pub city: String,
}
