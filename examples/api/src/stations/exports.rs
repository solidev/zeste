//! The stations as a spreadsheet: `GET /stations?format=xlsx`.

use zeste::Export;
use zeste::api::export::{Cell, Column, Columns};

use super::StationOut;

// ANCHOR: export
#[derive(Export)]
#[export(of = StationOut, sheet = "Stations", name = "default")]
pub struct StationXlsx {
    #[column(label = "Name", width = 24.0)]
    pub name: Column,
    #[column(label = "Region", from = region_details.name)]
    pub region: Column,
    #[column(label = "Platforms", style = "count")]
    pub platforms: Column,
    #[column(label = "Position", with = position, needs(position))]
    pub position: Column,
    #[columns(with = flags, needs(flags))]
    pub flags: Columns,
}

fn position(station: &StationOut) -> Option<String> {
    let point = station.position.flatten()?;
    Some(format!("{:.4}, {:.4}", point.lat, point.lng))
}

/// A column per flag the exported stations have.
fn flags(station: &StationOut) -> Vec<(String, String, Cell)> {
    let flags = station.flags.iter().flatten();
    flags
        .map(|flag| (format!("flag_{flag}"), flag.clone(), Cell::from("x")))
        .collect()
}
// ANCHOR_END: export
