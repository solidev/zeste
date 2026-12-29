//! queries/expressions.md

use fleet_models::Wagon;
use network_models::Station;
use zeste::db::Db;
use zeste::db::jiff::civil::date;
use zeste::prelude::*;
use zeste::query::func;

use crate::show;

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: arithmetic
    let query = Query::<Station>::new()
        .select((
            Station::code(),
            Station::platforms() + 1,
            Station::platforms() * 2,
            Station::platforms() / 3,
            -Station::id().raw(),
        ))
        .order_by([Station::id().asc()])
        .limit(3);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: arithmetic
    show::sql("expressions-arithmetic", query.to_sql());
    show::rows("expressions-arithmetic", rows);

    // ANCHOR: sum
    let query = Query::<Station>::new().select((
        func::sum(Station::platforms()),
        func::max(Station::platforms()),
    ));
    let rows = db.rows(&query).await?;
    // ANCHOR_END: sum
    show::sql("expressions-sum", query.to_sql());
    show::rows("expressions-sum", rows);

    // ANCHOR: coalesce
    let since = date(2000, 1, 1);
    let query = Query::<Station>::new()
        .select((Station::code(), func::coalesce((Station::opened(), since))))
        .order_by([Station::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: coalesce
    show::sql("expressions-coalesce", query.to_sql());
    show::rows("expressions-coalesce", rows);

    // ANCHOR: several
    let query = Query::<Station>::new()
        .select((
            func::concat((Station::code(), " – ", Station::name())),
            func::greatest((Station::platforms(), 10)),
            func::null_if(Station::city(), "Paris"),
        ))
        .order_by([Station::id().asc()])
        .limit(3);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: several
    show::sql("expressions-several", query.to_sql());
    show::rows("expressions-several", rows);

    // ANCHOR: texts-numbers
    let query = Query::<Station>::new()
        .select((
            Station::name().lower().left(5),
            Station::name().length(),
            (Station::platforms().cast::<f64>() / 3.0).round(),
            func::concat((Station::code(), "/", Station::platforms().cast::<String>())),
        ))
        .order_by([Station::id().asc()])
        .limit(2);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: texts-numbers
    show::sql("expressions-texts-numbers", query.to_sql());
    show::rows("expressions-texts-numbers", rows);

    // ANCHOR: case
    // Django: Case(When(kind="seats", then=F("capacity")),
    //              When(kind="sleeper", then=F("capacity") / 2), default=Value(0))
    let seats = || {
        func::case()
            .when(Wagon::kind().eq("seats"), Wagon::capacity())
            .when(Wagon::kind().eq("sleeper"), Wagon::capacity() / 2)
            .default(0)
    };
    let query = Query::<Wagon>::new()
        .select((Wagon::id().raw(), Wagon::kind(), seats()))
        .order_by([seats().desc(), Wagon::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: case
    show::sql("expressions-case", query.to_sql());
    show::rows("expressions-case", rows);

    // ANCHOR: case-values
    let state = func::case::<String>()
        .when(Station::opened().is_null(), "planned")
        .default("open");
    let first = func::case()
        .when(Station::opened().is_not_null(), Station::opened())
        .end(); // no default: NULL, read as an Option
    let query = Query::<Station>::new()
        .select((Station::code(), state, first))
        .order_by([Station::id().asc()])
        .limit(3);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: case-values
    show::sql("expressions-case-values", query.to_sql());
    show::rows("expressions-case-values", rows);

    // ANCHOR: constants
    let query = Query::<Station>::new()
        .select((func::int(5), func::text("a"), func::now()))
        .limit(1);
    // ANCHOR_END: constants
    show::sql("expressions-constants", query.to_sql());

    // ANCHOR: call
    let query = Query::<Station>::new()
        .select((
            Station::code(),
            func::call::<i32, String>("length", Station::name()),
        ))
        .order_by([Station::id().asc()])
        .limit(2);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: call
    show::sql("expressions-call", query.to_sql());
    show::rows("expressions-call", rows);

    // ANCHOR: wrap
    let query = Query::<Station>::new()
        .select((
            Station::code(),
            Station::platforms()
                .expr()
                .wrap::<String>("CAST({} AS text) || ' platforms'"),
        ))
        .order_by([Station::id().asc()])
        .limit(2);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: wrap
    show::sql("expressions-wrap", query.to_sql());
    show::rows("expressions-wrap", rows);
    Ok(())
}
