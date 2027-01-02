//! pagination.md: the conditions a cursor's page is read with.

use network_models::Station;
use zeste::api::pagination::beyond;
use zeste::db::Db;
use zeste::prelude::*;
use zeste::query::OrderItem;

use crate::show;

/// The keys of the stations a query reads, in its order.
async fn keys(db: &Db, name: &str, page: Query<Station>) -> Result<(), Box<dyn std::error::Error>> {
    let ids = db.rows(&page.select(Station::id())).await?;
    show::value(name, ids.into_iter().map(|(id,)| id).collect::<Vec<_>>());
    Ok(())
}

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: found-first
    // The stations of a region, by key: found first, then sorted.
    let page = Query::<Station>::new()
        .filter(Station::region_id().eq(1))
        .order_by([Station::id().asc()])
        .limit(2)
        .found_first();
    // ANCHOR_END: found-first
    show::sql("pagination-found-first", page.to_sql());
    keys(db, "pagination-found-first", page).await?;

    // ANCHOR: one-way
    // After Brest (key 3), by name then key: one direction, a row
    // comparison.
    let terms = [Station::name().asc(), Station::id().asc()];
    let after = beyond(&terms, &[SqlValue::Text("Brest".into()), SqlValue::Int(3)]);
    let page = Query::<Station>::new()
        .filter(after)
        .order_by(terms)
        .limit(3);
    // ANCHOR_END: one-way
    show::sql("pagination-one-way", page.to_sql());
    keys(db, "pagination-one-way", page).await?;

    // ANCHOR: mixed
    // By platforms, the most first, then by name, then by key: two
    // directions, the condition spelt out. After Toulouse Matabiau (13
    // platforms, key 5).
    let terms = [
        Station::platforms().desc(),
        Station::name().asc(),
        Station::id().asc(),
    ];
    let position = [
        SqlValue::Int(13),
        SqlValue::Text("Toulouse Matabiau".into()),
        SqlValue::Int(5),
    ];
    let page = Query::<Station>::new()
        .filter(beyond(&terms, &position))
        .order_by(terms)
        .limit(3);
    // ANCHOR_END: mixed
    show::sql("pagination-mixed", page.to_sql());
    keys(db, "pagination-mixed", page).await?;

    // ANCHOR: null
    // By opening date, the newest first: a nullable column, its nulls
    // first. After Brest, never opened (a null): the other stations never
    // opened, then every station that has a date.
    let terms = [
        Station::opened().desc().nulls_explicit(),
        Station::name().asc(),
        Station::id().asc(),
    ];
    let position = [
        SqlValue::Null,
        SqlValue::Text("Brest".into()),
        SqlValue::Int(3),
    ];
    let page = Query::<Station>::new()
        .filter(beyond(&terms, &position))
        .order_by(terms.clone());
    // ANCHOR_END: null
    show::sql("pagination-null", page.to_sql());
    keys(db, "pagination-null", page).await?;

    // ANCHOR: before
    // The page before Toulouse Matabiau (never opened, key 5): every term
    // reversed, the rows read backwards (and turned back by the list).
    let position = [
        SqlValue::Null,
        SqlValue::Text("Toulouse Matabiau".into()),
        SqlValue::Int(5),
    ];
    let reversed: Vec<OrderItem> = terms.iter().cloned().map(OrderItem::reversed).collect();
    let page = Query::<Station>::new()
        .filter(beyond(&reversed, &position))
        .order_by(reversed)
        .limit(3);
    // ANCHOR_END: before
    show::sql("pagination-before", page.to_sql());
    keys(db, "pagination-before", page).await?;
    Ok(())
}
