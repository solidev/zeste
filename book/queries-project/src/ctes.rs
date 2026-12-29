//! queries/ctes-and-unions.md

use network_models::{Region, RegionId, Station, StationId};
use timetable_models::{Journey, StationDepartures as _, StationStops as _};
use zeste::db::Db;
use zeste::prelude::*;
use zeste::query::func;

use crate::show;

macro_rules! ids {
    ($db:expr, $name:expr, $q:expr) => {{
        let q: Query<Station> = $q;
        show::sql($name, q.to_sql());
        let ids = $db.rows(&q.clone().select(Station::id())).await?;
        show::value($name, ids.into_iter().map(|(id,)| id).collect::<Vec<_>>());
    }};
}

// ANCHOR: row
/// The stations journeys leave from.
#[derive(Debug, Row)]
#[row(of = Journey)]
pub struct Busy {
    #[row(from = origin_id)]
    pub station: StationId,
}
// ANCHOR_END: row

// ANCHOR: below
/// A region below another, and how deep: a row without a model, whose
/// columns the queries give.
#[derive(Debug, Row)]
#[row(cte)]
pub struct Below {
    pub id: RegionId,
    pub name: String,
    pub depth: i64,
}
// ANCHOR_END: below

// ANCHOR: named
/// A name, and what it is the name of: the columns of a union.
#[derive(Debug, Row)]
#[row(cte)]
pub struct Named {
    pub name: String,
    pub kind: String,
}
// ANCHOR_END: named

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: cte-row
    let busy = Cte::of("busy", Query::<Journey>::new().select(Busy::columns()));

    let stations = Query::<Station>::new()
        .with(&busy)
        .filter(Station::id().in_sub(busy.values(|c| c.station())))
        .order_by([Station::id().asc()]);
    // ANCHOR_END: cte-row
    ids!(db, "ctes-cte-row", stations);

    // ANCHOR: cte-join
    let query = Query::<Station>::new()
        .with(&busy)
        .join_cte(&busy.r(), Station::id().eq(busy.c().station()))
        .group_by(Station::name())
        .select((Station::name(), func::count()))
        .order_by([Station::name().asc()]);
    let rows = db.rows(&query).await?; // a Vec<(String, i64)>
    // ANCHOR_END: cte-join
    show::sql("ctes-cte-join", query.to_sql());
    show::value("ctes-cte-join", rows);

    // ANCHOR: cte
    let busy = Cte::new(
        "busy",
        &["station"],
        Query::<Journey>::new().select(Journey::origin_id()),
    );

    let stations = Query::<Station>::new()
        .with(&busy)
        .filter(Station::id().in_sub(busy.select("station")))
        .order_by([Station::id().asc()]);
    // ANCHOR_END: cte
    ids!(db, "ctes-cte", stations);

    // ANCHOR: recursive
    // The regions under France, by hand.
    let below = Cte::recursive_of(
        "below",
        Query::<Region>::new()
            .filter(Region::id().eq(1))
            .select(Below::columns((Region::id(), Region::name(), func::int(0)))),
        |below| {
            Query::<Region>::new()
                .join_cte(below, Region::parent_id().eq(below.c().id()))
                .select(Below::columns((
                    Region::id(),
                    Region::name(),
                    below.c().depth() + 1,
                )))
        },
    );
    let rows = db.rows(&below.rows()).await?; // a Vec<Below>
    // ANCHOR_END: recursive
    show::sql("ctes-recursive", below.rows().to_sql());
    show::value(
        "ctes-recursive",
        rows.iter()
            .map(|r| (r.id, r.name.as_str(), r.depth))
            .collect::<Vec<_>>(),
    );

    // ANCHOR: recursive-join
    let stations = Query::<Station>::new()
        .with(&below)
        .join_cte(&below.r(), Station::region_id().eq(below.c().id()))
        .filter(below.c().depth().ge(1))
        .order_by([Station::id().asc()]);
    // ANCHOR_END: recursive-join
    ids!(db, "ctes-recursive-join", stations);

    // ANCHOR: wrong-column
    let misspelt = Query::<Station>::new()
        .with(&busy)
        .filter(Station::id().in_sub(busy.select("staton")));
    // ANCHOR_END: wrong-column
    let refused = db
        .all(&misspelt)
        .await
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    show::refused("ctes-wrong-column", refused);

    // ANCHOR: union
    let paris_or_big = Query::<Station>::new()
        .filter(Station::city().eq("Paris"))
        .union(Query::<Station>::new().filter(Station::platforms().ge(20)));
    // ANCHOR_END: union
    ids!(db, "ctes-union", paris_or_big.clone());
    show::value("ctes-union-count", db.count(&paris_or_big).await?);
    let all = Query::<Station>::new()
        .filter(Station::city().eq("Paris"))
        .union_all(Query::<Station>::new().filter(Station::platforms().ge(20)));
    show::value("ctes-union-all-count", db.count(&all).await?);

    // ANCHOR: union-query
    let italian = paris_or_big
        .filter(Station::region().name().eq("Italia"))
        .order_by([Station::id().asc()])
        .limit(5);
    // ANCHOR_END: union-query
    ids!(db, "ctes-union-query", italian);

    // ANCHOR: extra
    const SCORE: Extra<i64> = Extra::new("score");

    let found = SCORE.union([
        (
            Query::<Station>::new().filter(Station::departures().count().ge(1)),
            func::int(10),
        ),
        (
            Query::<Station>::new().filter(Station::stops().count().ge(1)),
            func::int(0),
        ),
    ]);
    let query = found
        .order_by([SCORE.value().desc(), Station::id().asc()])
        .select((Station::id(), SCORE.value()));
    let rows = db.rows(&query).await?;
    // ANCHOR_END: extra
    show::sql("ctes-extra", query.to_sql());
    show::value("ctes-extra", rows);

    // ANCHOR: union-rows
    // The cities of the stations, and the regions' names, in one list.
    let names = Query::<Station>::new()
        .select(Station::city())
        .union(Query::<Region>::new().select(Region::name()));
    let rows = db.rows(&names).await?; // a Vec<(String,)>
    // ANCHOR_END: union-rows
    show::sql("ctes-union-rows", names.to_sql());
    let mut rows: Vec<String> = rows.into_iter().map(|(name,)| name).collect();
    rows.sort();
    show::value("ctes-union-rows", rows);

    // ANCHOR: union-named
    let named = Query::<Station>::new()
        .select(Named::columns((Station::name(), func::text("station"))))
        .union_all(
            Query::<Region>::new().select(Named::columns((Region::name(), func::text("region")))),
        );
    let named = named
        .clone()
        .filter(named.c().name().like("B%"))
        .order_by([named.c().kind().asc(), named.c().name().asc()]);
    let rows = db.rows(&named).await?; // a Vec<Named>
    // ANCHOR_END: union-named
    show::sql("ctes-union-named", named.to_sql());
    show::value("ctes-union-named", rows);

    // ANCHOR: extra-by-hand
    let by_hand = Query::<Station>::new()
        .extra(SCORE, func::int(10))
        .union(Query::<Station>::new().filter(Station::stops().count().ge(1)));
    // ANCHOR_END: extra-by-hand
    show::refused(
        "ctes-extra-by-hand",
        by_hand
            .to_sql()
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default(),
    );
    Ok(())
}
