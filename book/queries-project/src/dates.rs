//! queries/dates.md

use network_models::Station;
use timetable_models::{Journey, Stop};
use zeste::db::Db;
use zeste::db::types::Interval;
use zeste::prelude::*;
use zeste::query::{Unit, func, jiff};

use crate::show;

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: parts
    // Django: Journey.objects.filter(departs_at__year=2030, departs_at__month__gte=5)
    let query = Query::<Journey>::new()
        .filter(Journey::departs_at().year().eq(2030) & Journey::departs_at().month().ge(5))
        .select((
            Journey::code(),
            Journey::departs_at().day(),
            Journey::departs_at().hour(),
        ))
        .order_by([Journey::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: parts
    show::sql("dates-parts", query.to_sql());
    show::rows("dates-parts", rows);

    // ANCHOR: zone
    let paris = || Journey::departs_at().in_zone(jiff::tz::get!("Europe/Paris"));
    let query = Query::<Journey>::new()
        .filter(paris().hour().lt(6)) // the night trains, in Paris' time
        .select((Journey::code(), paris().date(), paris().week_day()));
    let rows = db.rows(&query).await?;
    // ANCHOR_END: zone
    show::sql("dates-zone", query.to_sql());
    show::rows("dates-zone", rows);

    // ANCHOR: trunc
    // Django: .annotate(month=TruncMonth("departs_at")).values("month").annotate(n=Count("id"))
    let month = || Journey::departs_at().trunc(Unit::Month);
    let query = Query::<Journey>::new()
        .group_by(month())
        .select((month(), func::count()))
        .order_by([month().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: trunc
    show::sql("dates-trunc", query.to_sql());
    show::rows("dates-trunc", rows);

    // ANCHOR: grouper
    // A unit chosen by the request (`?grouper=week`): a `Unit` read from its name.
    let unit: Unit = "week".parse()?;
    let per = || Journey::departs_at().trunc(unit);
    let query = Query::<Journey>::new()
        .group_by(per())
        .select((per(), func::count()));
    // ANCHOR_END: grouper
    show::sql("dates-grouper", query.to_sql());

    // ANCHOR: date
    let query = Query::<Station>::new()
        .filter(Station::opened().is_not_null())
        .select((
            Station::code(),
            Station::opened().year(),
            Station::opened().trunc(Unit::Year),
            Station::opens_at(),
        ))
        .order_by([Station::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: date
    show::sql("dates-date", query.to_sql());
    show::rows("dates-date", rows);

    // ANCHOR: arithmetic
    let length = || Journey::arrives_at() - Journey::departs_at(); // an Interval
    let query = Query::<Journey>::new()
        .filter(length().gt(Interval::hours(5)))
        .select((
            Journey::code(),
            length(),
            length().epoch() / 3600.0,
            Journey::arrives_at() + Interval::minutes(15),
        ))
        .order_by([Journey::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: arithmetic
    show::sql("dates-arithmetic", query.to_sql());
    show::rows("dates-arithmetic", rows);

    // ANCHOR: intervals
    let query = Query::<Stop>::new().select((
        func::sum(Stop::dwell()),
        func::avg(Stop::dwell()),
        func::max(Stop::dwell()),
    ));
    let rows = db.rows(&query).await?;
    // ANCHOR_END: intervals
    show::sql("dates-intervals", query.to_sql());
    show::rows("dates-intervals", rows);
    Ok(())
}
