//! queries/selecting.md

use fleet_models::Train;
use network_models::{Region, RegionId, Station, StationId};
use timetable_models::{
    Journey, StationDepartures as _, StationPathArrivals as _, StationStops as _,
};
use zeste::db::Db;
use zeste::db::jiff::civil::Date;
use zeste::prelude::*;
use zeste::query::func;

use crate::show;

#[allow(dead_code)] // the fields are shown by Debug
// ANCHOR: sheet
/// A station's sheet: thirteen columns, one more than a tuple reads.
#[derive(Debug, Row)]
#[row(of = Station)]
struct StationSheet {
    id: StationId, // Station::id()
    code: String,  // Station::code()
    name: String,
    city: String,
    status: String,
    platforms: i32,
    services: Vec<String>,
    opened: Option<Date>,
    #[row(from = region.name)] // Station::region().name()
    region: String,
    #[row(from = region.parent.name)] // a nullable key on the way
    region_parent: Option<String>,
    #[row(expr = Station::departures().count())]
    departures: i64,
    #[row(expr = |s| s.arrivals().count())] // the same, on the station's path
    arrivals: i64,
    #[row(expr = Station::stops().count())]
    stops: i64,
}
// ANCHOR_END: sheet

#[allow(dead_code)]
// ANCHOR: nested
/// A region, in a word.
#[derive(Debug, Row)]
#[row(of = Region)]
pub struct RegionBrief {
    pub id: RegionId,
    pub name: String,
}

/// A region, its parent, and how many stations it has.
#[derive(Debug, Row)]
#[row(of = Region)]
pub struct RegionPlace {
    pub id: RegionId,
    pub name: String,
    #[row(nested = parent)] // a nullable key: an `Option`
    pub parent: Option<RegionBrief>,
    #[row(expr = |r| r.stations().count())] // a closure: it can be nested
    pub stations: i64,
}

/// A station and where it is.
#[derive(Debug, Row)]
#[row(of = Station)]
pub struct StationPlace {
    pub code: String,
    #[row(nested = region)] // Station::region(), a key not null
    pub region: RegionPlace,
}
// ANCHOR_END: nested

// ANCHOR: hidden
/// A station in its region's list: the region is read to group by, not sent.
#[derive(Debug, Row)]
#[row(of = Station)]
pub struct StationInRegion {
    #[row(hidden)] // read, not sent
    pub region_id: RegionId,
    pub code: String,
    pub name: String,
}
// ANCHOR_END: hidden

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: values-list
    let query = Query::<Journey>::new()
        .select((
            Journey::code(),
            Journey::origin().city(),
            Journey::destination().region().name(),
        ))
        .order_by([Journey::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: values-list
    show::sql("selecting-values-list", query.to_sql());
    show::rows("selecting-values-list", rows);

    // ANCHOR: typed
    let query: Query<Station, (String, i32)> =
        Query::<Station>::new().select((Station::name(), Station::platforms()));
    let query = query.filter(Station::status().eq("open")); // still the same type
    // ANCHOR_END: typed
    // ANCHOR: written
    let rows: Vec<(String, i32)> = db.rows(&query.into_select()).await?;
    // ANCHOR_END: written
    show::rows("selecting-typed", rows);

    // ANCHOR: nullable
    let query = Query::<Journey>::new()
        .select((Journey::code(), Journey::driver().name()))
        .order_by([Journey::id().asc()]);
    let rows = db.rows(&query).await?; // a Vec<(String, Option<String>)>
    // ANCHOR_END: nullable
    show::rows("selecting-nullable", rows);

    // ANCHOR: one
    let query = Query::<Station>::new()
        .select(Station::code())
        .order_by([Station::id().asc()]);
    let rows = db.rows(&query).await?;
    let codes: Vec<String> = rows.into_iter().map(|(code,)| code).collect();
    // ANCHOR_END: one
    show::value("selecting-one", codes);

    // ANCHOR: as
    let query =
        Query::<Station>::new().select((Station::code(), (Station::platforms() + 1).as_("more")));
    // ANCHOR_END: as
    show::sql("selecting-as", query.to_sql());

    // ANCHOR: computed
    let query = Query::<Train>::new()
        .select((Train::id(), Train::wagons().count()))
        .order_by([Train::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: computed
    show::sql("selecting-computed", query.to_sql());
    show::rows("selecting-computed", rows);

    // ANCHOR: thirteen
    let query = Query::<Station>::new()
        .select(StationSheet::columns())
        .order_by([Station::id().asc()])
        .limit(2);
    let sheets = db.rows(&query).await?; // a Vec<StationSheet>
    // ANCHOR_END: thirteen
    show::sql("selecting-thirteen", query.to_sql());
    show::rows("selecting-thirteen", sheets);

    // ANCHOR: nested-query
    let query = Query::<Station>::new()
        .select(StationPlace::columns())
        .filter(Station::code().in_(["PAR", "BRE"]))
        .order_by([Station::id().asc()]);
    let places = db.rows(&query).await?; // a Vec<StationPlace>
    // ANCHOR_END: nested-query
    show::sql("selecting-nested", query.to_sql());
    show::text(
        "selecting-nested",
        &format!("{}\n", zeste::api::serde_json::to_string_pretty(&places)?),
    );

    // ANCHOR: hidden-query
    let query = Query::<Station>::new()
        .select(StationInRegion::columns())
        .filter(Station::code().in_(["PAR", "BRE", "LYO"]))
        .order_by([Station::id().asc()]);
    let mut by_region: std::collections::BTreeMap<String, Vec<StationInRegion>> =
        Default::default();
    for station in db.rows(&query).await? {
        // `region_id` is read: the code groups by it.
        by_region
            .entry(station.region_id.to_string())
            .or_default()
            .push(station);
    }
    // ANCHOR_END: hidden-query
    show::sql("selecting-hidden", query.to_sql());
    show::text(
        "selecting-hidden",
        &format!(
            "{}\n",
            zeste::api::serde_json::to_string_pretty(&by_region)?
        ),
    );

    // ANCHOR: unchecked
    let select = Query::<Station>::new()
        .select((Station::id(), Station::name()))
        .into_select()
        .unchecked(); // a Select: its rows are read as the code says
    let rows: Vec<(i64, String)> = db.rows(&select).await?;
    // ANCHOR_END: unchecked
    show::value("selecting-unchecked", rows.len());

    // ANCHOR: also
    let stations = Query::<Station>::new()
        .filter(Station::platforms().ge(2))
        .order_by([Station::name().asc()])
        .limit(3)
        .also((Station::region().name(), Station::departures().count()));
    let rows: Vec<(Station, (String, i64))> = db.rows(&stations).await?;
    // ANCHOR_END: also
    show::sql("selecting-also", stations.to_sql());
    let rows = rows.into_iter().map(|(station, beside)| (station.name, beside));
    show::rows("selecting-also", rows);

    // ANCHOR: extra
    const SCORE: Extra<i64> = Extra::new("score");

    let scored = Query::<Station>::new()
        .filter(Station::departures().count().ge(1))
        .extra(SCORE, func::int(10))
        .select((Station::id(), SCORE.value()))
        .order_by([Station::id().asc()]);
    let rows = db.rows(&scored).await?;
    // ANCHOR_END: extra
    show::sql("selecting-extra", scored.to_sql());
    show::rows("selecting-extra", rows);
    Ok(())
}
