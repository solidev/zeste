//! The stations as a spreadsheet: `GET /stations?format=xlsx`.

use zeste::Export;
use zeste::api::export::{Cell, Column, Columns};

use super::serializers::StationOut;

/// The stations' sheet: what a person reads in a spreadsheet, not the API's
/// fields one by one.
#[derive(Export)]
#[export(of = StationOut, sheet = "Stations", name = "stations")]
pub struct StationXlsx {
    #[column(label = "Code", width = 8)]
    pub code: Column,
    #[column(label = "Nom", width = 24)]
    pub name: Column,
    #[column(label = "Ville")]
    pub city: Column,
    /// Through a nested output: a column only when it is asked for.
    #[column(label = "Région", from = region_details.name)]
    pub region: Column,
    #[column(label = "Ouverte le")]
    pub opened: Column,
    #[column(label = "Ouvre à")]
    pub opens_at: Column,
    #[column(label = "Quais", style = "count")]
    pub platforms: Column,
    #[column(label = "Photo")]
    pub photo: Column,
    /// A function of the typed output.
    #[column(label = "Position", with = position, needs(position))]
    pub position: Column,
    /// A column per service, made from the rows.
    #[columns(with = services, needs(services))]
    pub services: Columns,
}

fn position(station: &StationOut) -> Option<String> {
    let point = station.position.flatten()?;
    Some(format!("{:.4}, {:.4}", point.lat, point.lng))
}

fn services(station: &StationOut) -> Vec<(String, String, Cell)> {
    station
        .services
        .iter()
        .flatten()
        .map(|s| (format!("service_{s}"), s.to_uppercase(), Cell::from("x")))
        .collect()
}

/// A short one: `?export=short`.
#[derive(Export)]
#[export(of = StationOut, sheet = "Stations", name = "short")]
pub struct StationShortXlsx {
    #[column(label = "Code")]
    pub code: Column,
    #[column(label = "Nom")]
    pub name: Column,
}
