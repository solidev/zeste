//! Queries put together: unions, a value beside the models, a recursive
//! CTE.

use zeste::db::Error;
use zeste::prelude::*;
use zeste::query::func;

use crate::models::{Region, RegionId, Station, StationId};

/// The names of the stations and of the regions, in one list.
pub async fn names(db: &Db) -> Result<Vec<(String,)>, Error> {
    // ANCHOR: union
    let names = Query::<Station>::new()
        .select(Station::name())
        .union(Query::<Region>::new().select(Region::name()));
    let rows = db.rows(&names).await?; // a Vec<(String,)>
    // ANCHOR_END: union
    Ok(rows)
}

/// The stations of that name, then those of which it is a part.
pub async fn scored(db: &Db, name: &str) -> Result<Vec<(StationId, i64)>, Error> {
    let exact = Query::<Station>::new().filter(Station::name().eq(name));
    let near = Query::<Station>::new()
        .filter(Station::name().icontains(name))
        .filter(Station::name().ne(name));
    // ANCHOR: extra
    const SCORE: Extra<i64> = Extra::new("score");

    let found = SCORE.union([(exact, func::int(2)), (near, func::int(1))]);
    let best = found.order_by([SCORE.value().desc(), Station::id().asc()]);
    // ANCHOR_END: extra
    db.rows(&best.select((Station::id(), SCORE.value()))).await
}

/// A region below another, and how deep: columns the queries give.
#[derive(Debug, Row)]
#[row(cte)]
pub struct Below {
    pub id: RegionId,
    pub name: String,
    pub depth: i64,
}

/// A region and all those within it, at any depth.
pub async fn tree(db: &Db, region: RegionId) -> Result<Vec<Below>, Error> {
    let first = Query::<Region>::new()
        .filter(Region::id().eq(region))
        .select(Below::columns((Region::id(), Region::name(), func::int(0))));
    let below = Cte::recursive_of("below", first, |below| {
        let depth = below.c().depth() + 1;
        Query::<Region>::new()
            .join_cte(below, Region::parent_id().eq(below.c().id()))
            .select(Below::columns((Region::id(), Region::name(), depth)))
    });
    db.rows(&below.rows()).await
}
