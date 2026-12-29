//! A struct read as the rows of a query.

use zeste::db::Error;
use zeste::prelude::*;

use crate::models::{Station, StationId};

// ANCHOR: row
#[derive(Debug, Row)]
#[row(of = Station)]
pub struct StationSheet {
    pub id: StationId, // Station::id()
    pub code: String,  // Station::code()
    #[row(from = region.name)]
    pub region: String, // Station::region().name()
    #[row(expr = Station::departures().count())]
    pub departures: i64,
    #[row(skip)]
    pub share: f64, // computed in Rust, after
}

/// The stations, each with its share of the departures.
pub async fn sheets(db: &Db) -> Result<Vec<StationSheet>, Error> {
    let query = Query::<Station>::new()
        .order_by([Station::id().asc()])
        .select(StationSheet::columns());
    let mut sheets = db.rows(&query).await?; // a Vec<StationSheet>
    let all: i64 = sheets.iter().map(|sheet| sheet.departures).sum();
    for sheet in &mut sheets {
        sheet.share = sheet.departures as f64 / all.max(1) as f64;
    }
    Ok(sheets)
}
// ANCHOR_END: row
