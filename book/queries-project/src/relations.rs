//! queries/relations.md

use accounts_models::User;
use network_models::{Station, StationPath};
use network_shared::relations::{StationManager as _, StationPathManager as _};
use timetable_models::{Journey, StationDepartures as _};
use zeste::db::Db;
use zeste::prelude::*;

use crate::show;

macro_rules! ids {
    ($db:expr, $name:expr, $model:ty, $q:expr) => {{
        let q: Query<$model> = $q;
        show::from($name, q.to_sql());
        let ids = $db
            .rows(&q.select(<$model>::id()).order_by([<$model>::id().asc()]))
            .await?;
        show::value($name, ids.into_iter().map(|(id,)| id).collect::<Vec<_>>());
    }};
}

// ANCHOR: either
/// A large station, in a region that is not restricted.
fn is_hub(station: &StationPath) -> Cond {
    station.platforms().ge(8) & station.region().restricted().eq(false)
}
// ANCHOR_END: either

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: origin
    let from_paris = Query::<Journey>::new().filter(Journey::origin().city().eq("Paris"));
    // ANCHOR_END: origin
    ids!(db, "relations-origin", Journey, from_paris);

    // ANCHOR: shared
    let shared = Query::<Journey>::new()
        .filter(Journey::origin().city().eq("Paris"))
        .filter(Journey::origin().code().eq("PAR"))
        .filter(Journey::destination().region().name().eq("Finistère"));
    // ANCHOR_END: shared
    show::from("relations-shared", shared.to_sql());

    // ANCHOR: inner
    let by_dana = Query::<Journey>::new().filter(Journey::driver().name().eq("Dana Driver"));
    // ANCHOR_END: inner
    ids!(db, "relations-inner", Journey, by_dana);
    // ANCHOR: left
    let dana_or_cancelled = Query::<Journey>::new()
        .filter(Journey::driver().name().eq("Dana Driver") | Journey::status().eq("cancelled"));
    // ANCHOR_END: left
    ids!(db, "relations-left", Journey, dana_or_cancelled);

    // ANCHOR: other-crate
    // use network_shared::relations::{StationManager as _, StationPathManager as _};
    let by_sam = Query::<Station>::new().filter(Station::manager().username().eq("sam"));
    let from_sams = Journey::origin().manager().username().eq("sam"); // through a path
    // ANCHOR_END: other-crate
    ids!(db, "relations-other-crate", Station, by_sam);
    ids!(
        db,
        "relations-other-crate-path",
        Journey,
        Query::<Journey>::new().filter(from_sams)
    );

    // ANCHOR: any
    // The journeys with a stop at Rennes (station 2).
    let at_rennes =
        Query::<Journey>::new().filter(Journey::stops().any(|stop| stop.station_id().eq(2)));
    // ANCHOR_END: any
    ids!(db, "relations-any", Journey, at_rennes);
    // ANCHOR: same-row
    // A stop that is at Rennes AND is the first one.
    let first_at_rennes = Journey::stops().any(|s| s.station_id().eq(2) & s.rank().eq(1));
    // ANCHOR_END: same-row
    ids!(
        db,
        "relations-same-row",
        Journey,
        Query::<Journey>::new().filter(first_at_rennes)
    );
    // ANCHOR: any-rows
    // A stop at Rennes, and a first stop: maybe not the same one.
    let some_rows = Query::<Journey>::new()
        .filter(Journey::stops().station_id().eq(2))
        .filter(Journey::stops().rank().eq(1));
    // ANCHOR_END: any-rows
    ids!(db, "relations-any-rows", Journey, some_rows);
    // ANCHOR: none
    let stops_nowhere =
        Query::<Journey>::new().filter(!Journey::stops().any(|_| Cond::Const(true)));
    // ANCHOR_END: none
    ids!(db, "relations-none", Journey, stops_nowhere);
    // Does not compile (`crates/zeste-core/src/null_checks.rs` holds its error):
    // ANCHOR: ambiguous
    // Query::<Journey>::new().filter(Journey::stops().arrives_at().is_null());
    // ANCHOR_END: ambiguous
    // ANCHOR: further
    // Journeys with a stop in a station of the city of Rennes.
    let in_rennes = Journey::stops().any(|s| s.station().city().eq("Rennes"));
    // ANCHOR_END: further
    ids!(
        db,
        "relations-further",
        Journey,
        Query::<Journey>::new().filter(in_rennes)
    );
    // ANCHOR: either-used
    let hubs = Query::<Station>::new().filter(is_hub(&StationPath::root()));
    let from_a_hub = Query::<Journey>::new().filter(is_hub(&Journey::origin()));
    let by_a_hub =
        Query::<Journey>::new().filter(Journey::stops().any(|stop| is_hub(&stop.station())));
    // ANCHOR_END: either-used
    ids!(db, "relations-either", Station, hubs);
    ids!(db, "relations-either-origin", Journey, from_a_hub);
    ids!(db, "relations-either-any", Journey, by_a_hub);
    // ANCHOR: nested
    // Stations from which a journey leaves that stops at Rennes.
    let leaving = Station::departures().any(|j| j.stops().any(|s| s.station_id().eq(2)));
    // ANCHOR_END: nested
    ids!(
        db,
        "relations-nested",
        Station,
        Query::<Station>::new().filter(leaving)
    );
    // ANCHOR: m2m
    let drivers = Query::<User>::new().filter(User::groups().any(|g| g.slug().eq("drivers")));
    // ANCHOR_END: m2m
    ids!(db, "relations-m2m", User, drivers);

    // ANCHOR: exclude
    let sams = || Station::manager().username().eq("sam");

    let excluded = Query::<Station>::new().exclude(sams());
    let negated = Query::<Station>::new().filter(!sams());
    // ANCHOR_END: exclude
    ids!(db, "relations-exclude", Station, excluded);
    ids!(db, "relations-negated", Station, negated);
    // ANCHOR: exclude-twice
    let twice = Query::<Station>::new()
        .exclude(Station::opened().is_null())
        .exclude(Station::platforms().lt(10));
    // ANCHOR_END: exclude-twice
    ids!(db, "relations-exclude-twice", Station, twice);
    // ANCHOR: exclude-many
    let not_at_rennes = Query::<Journey>::new().exclude(Journey::stops().station_id().eq(2));
    // ANCHOR_END: exclude-many
    ids!(db, "relations-exclude-many", Journey, not_at_rennes);
    Ok(())
}
