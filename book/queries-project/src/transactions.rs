//! queries/transactions.md

use booking_models::seed::reservation;
use booking_models::{Reservation, ReservationId, ReservationStatus};
use zeste::db::{Db, Error};
use zeste::prelude::*;

use crate::show;

// ANCHOR: atomic
/// Cancels a reservation: in a transaction of its own when `db` is a
/// pool's, in the caller's when it is a transaction's.
async fn cancel(db: &Db, id: ReservationId) -> Result<u64, Error> {
    zeste::db::hooks::atomic(db, true, async |db: &Db| {
        db.first(
            &Query::<Reservation>::new()
                .filter(Reservation::id().eq(id))
                .for_update(),
        )
        .await?;
        db.execute(
            &Update::<Reservation>::new()
                .set(Reservation::status(), ReservationStatus::Cancelled)
                .filter(Reservation::id().eq(id)),
        )
        .await
    })
    .await
}
// ANCHOR_END: atomic

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    let id = reservation(1);
    // ANCHOR: transaction
    let tx = db.begin().await?;
    let current = tx
        .db()
        .first(
            &Query::<Reservation>::new()
                .filter(Reservation::id().eq(id))
                .for_update(),
        )
        .await?;
    // … what must not be done twice at the same time …
    tx.db()
        .execute(
            &Update::<Reservation>::new()
                .set(Reservation::status(), ReservationStatus::Cancelled)
                .filter(Reservation::id().eq(id)),
        )
        .await?;
    tx.commit().await?;
    // ANCHOR_END: transaction
    show::value("transactions-transaction", current.map(|r| r.status));
    // Back as it was, for the examples after this one.
    db.execute(
        &Update::<Reservation>::new()
            .set(Reservation::status(), ReservationStatus::Booked)
            .filter(Reservation::id().eq(id)),
    )
    .await?;

    // ANCHOR: drop
    let tx = db.begin().await?;
    tx.db()
        .execute(
            &Update::<Reservation>::new()
                .set(Reservation::status(), ReservationStatus::Cancelled)
                .filter(Reservation::id().eq(reservation(1))),
        )
        .await?;
    drop(tx);
    let after = db
        .first(&Query::<Reservation>::new().filter(Reservation::id().eq(reservation(1))))
        .await?;
    // ANCHOR_END: drop
    show::value("transactions-drop", after.map(|r| r.status));

    // ANCHOR: in-transaction
    let tx = db.begin().await?;
    let kinds = (db.in_transaction(), tx.db().in_transaction());
    // ANCHOR_END: in-transaction
    show::value("transactions-in-transaction", kinds);
    // ANCHOR: nested
    let inner = tx.db().begin().await?; // a savepoint in `tx`
    inner
        .db()
        .execute(
            &Update::<Reservation>::new()
                .set(Reservation::status(), ReservationStatus::Cancelled)
                .filter(Reservation::id().eq(reservation(1))),
        )
        .await?;
    inner.rollback().await?; // back to the savepoint: `tx` goes on
    let first = tx
        .db()
        .first(&Query::<Reservation>::new().filter(Reservation::id().eq(reservation(1))))
        .await?;
    // ANCHOR_END: nested
    show::value("transactions-nested", first.map(|r| r.status));
    // ANCHOR: atomic-joined
    cancel(tx.db(), reservation(2)).await?; // in this transaction
    tx.rollback().await?; // and dropped with it
    // ANCHOR_END: atomic-joined
    let after = db
        .first(&Query::<Reservation>::new().filter(Reservation::id().eq(reservation(2))))
        .await?;
    show::value("transactions-atomic-joined", after.map(|r| r.status));

    // ANCHOR: for-update
    let locked = Query::<Reservation>::new()
        .filter(Reservation::id().eq(reservation(1)))
        .for_update();
    // ANCHOR_END: for-update
    show::sql("transactions-for-update", locked.to_sql());
    // ANCHOR: for-update-join
    let locked = Query::<Reservation>::new()
        .filter(Reservation::journey().code().eq("J100"))
        .for_update();
    // ANCHOR_END: for-update-join
    show::from("transactions-for-update-join", locked.to_sql());
    // ANCHOR: skip-locked
    // a queue: each worker takes the next reservation no other one holds
    let next = Query::<Reservation>::new()
        .filter(Reservation::status().eq(ReservationStatus::Booked))
        .order_by([Reservation::id().asc()])
        .limit(1)
        .skip_locked();
    // ANCHOR_END: skip-locked
    show::sql("transactions-skip-locked", next.to_sql());
    Ok(())
}
