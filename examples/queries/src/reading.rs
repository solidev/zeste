//! Models read in part, in chunks, as they come; a read given a limit of
//! time.

use std::io::Write;
use std::time::Duration;

use zeste::db::Error;
use zeste::prelude::*;

use crate::models::{Reservation, Station, StationColumn, StationId};

/// Gives a station another name, reading its name only; the station whole.
pub async fn renamed(db: &Db, station: StationId, name: &str) -> Result<Option<Station>, Error> {
    let query = Query::<Station>::new().filter(Station::id().eq(station));
    // ANCHOR: partial
    let light = db
        .all_partial(&query, (Station::id(), Station::name()))
        .await?;
    // ANCHOR_END: partial
    // ANCHOR: partial-use
    // Each is a Partial<Station>: read as a station, written by the
    // columns it read, or completed.
    let Some(mut station) = light.into_iter().next() else {
        return Ok(None);
    };
    println!("{} becomes {name}", station.name);
    station.change(|s| s.name = name.into());
    station.update(db, &[StationColumn::Name]).await?;
    let whole: Station = station.complete(db).await?;
    // ANCHOR_END: partial-use
    Ok(Some(whole))
}

/// Gives another seat to each passenger whose journey changed trains, ten
/// seats further.
pub async fn reseat(db: &Db) -> Result<u64, Error> {
    let query = Query::<Reservation>::new().filter(Reservation::to_reseat().eq(true));
    let mut count = 0;
    // ANCHOR: chunks
    let mut chunks = db.chunks(&query, 2_000);
    while let Some(reservations) = chunks.next().await? {
        // The database is free: write here.
        for reservation in &reservations {
            let update = Update::<Reservation>::new()
                .filter(Reservation::id().eq(reservation.id))
                .set(Reservation::seat(), reservation.seat + 10)
                .set(Reservation::to_reseat(), false);
            count += db.execute(&update).await?;
        }
    }
    // ANCHOR_END: chunks
    Ok(count)
}

/// Writes the passengers, a line each, never all of them in memory.
pub async fn passengers(db: &Db, out: &mut impl Write) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: stream
    let query = Query::<Reservation>::new().order_by([Reservation::seat().asc()]);
    let mut rows = db.stream(&query);
    while let Some(batch) = rows.batch(1_000).await? {
        // What goes with the batch may be read from `db` here.
        for reservation in batch {
            writeln!(out, "{},{}", reservation.seat, reservation.passenger)?;
        }
    }
    // ANCHOR_END: stream
    Ok(())
}

/// How many passengers bear a name like this one, when it is quick to say.
pub async fn homonyms(db: &Db, name: &str) -> Result<Option<i64>, Error> {
    let query = Query::<Reservation>::new().filter(Reservation::passenger().icontains(name));
    // ANCHOR: within
    let quick = db.within(Duration::from_millis(300));
    let counted = match quick.count(&query).await {
        Err(e) if e.is_timeout() => None,
        count => Some(count?),
    };
    // ANCHOR_END: within
    Ok(counted)
}

/// The reservations, each with the length of its passenger's name.
pub async fn name_lengths(db: &Db) -> Result<Vec<(Reservation, i32)>, Error> {
    // ANCHOR: also
    let query = Query::<Reservation>::new()
        .order_by([Reservation::id().asc()])
        .also(Reservation::passenger().length());
    let rows: Vec<(Reservation, i32)> = db.rows(&query).await?;
    // ANCHOR_END: also
    Ok(rows)
}
