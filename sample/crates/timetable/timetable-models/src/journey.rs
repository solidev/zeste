//! Journey: the table `timetable_journey`.

use crate::Stop;
use fleet_models::{Driver, DriverId, Train, TrainId};
use jiff::Timestamp;
use network_models::{Station, StationId};
use zeste::prelude::*;

/// A train going from a station to another, once.
///
/// It points twice to the stations: each key gives the stations a
/// relation back under its own name (`Station::departures()`,
/// `Station::arrivals()`).
///
/// When its departure moves, its stops move with it ([`MoveStops`]): a
/// model hook, run by every write of a journey as an object.
#[derive(Debug, Clone, Model)]
#[model(table = "timetable_journey", hooks(MoveStops))]
#[reverse(name = stops, model = Stop, fk = "journey_id")]
#[index(on(origin_id, departs_at))]
// A train leaves once at a time, but for a journey cancelled: a partial
// unique index (a constraint cannot have a condition), and the target of
// an upsert, `JourneyUnique::TrainIdDepartsAt`.
#[unique(
    on(train_id, departs_at),
    where = "status <> 'cancelled'",
    index,
    name = "timetable_journey_one_departure"
)]
#[check(
    name = "timetable_journey_times_check",
    sql = "arrives_at > departs_at"
)]
pub struct Journey {
    pub id: JourneyId,
    #[column(max_length = 12, unique)]
    pub code: String,
    /// `planned`, `running`, `arrived` or `cancelled`.
    #[column(max_length = 10, db_default = "'planned'", index)]
    pub status: String,
    #[fk(Train, on_delete = restrict, reverse = journeys)]
    pub train_id: TrainId,
    #[fk(Driver, on_delete = set_null, reverse = journeys)]
    pub driver_id: Option<DriverId>,
    #[fk(Station, on_delete = restrict, reverse = departures)]
    pub origin_id: StationId,
    #[fk(Station, on_delete = restrict, reverse = arrivals)]
    pub destination_id: StationId,
    pub departs_at: Timestamp,
    pub arrives_at: Timestamp,
}

/// A journey's hook: when its departure moves, the times of its stops move
/// by as much, in the same transaction as the journey's own update.
///
/// It runs for `journey.save(&db)`, `journey.update(&db, …)` and a `PATCH
/// /journeys/{id}`; not for an `Update` query, which is about rows, not a
/// journey.
pub struct MoveStops;

impl zeste::db::hooks::ModelHook<Journey> for MoveStops {
    /// `updated` compares the departure before and after.
    const OLD: bool = true;

    async fn updated(
        db: &Db,
        old: Option<&Journey>,
        new: &Journey,
    ) -> Result<(), zeste::db::Error> {
        let Some(old) = old else {
            return Ok(());
        };
        let by = new.departs_at - old.departs_at;
        if by.is_zero() {
            return Ok(());
        }
        // One statement for every stop: the database adds the seconds.
        db.execute_sql(
            "UPDATE timetable_stop SET arrives_at = arrives_at + make_interval(secs => $1::float8) \
             WHERE journey_id = $2",
            &[
                SqlValue::Float(by.as_secs() as f64),
                SqlValue::Int(new.id.into_raw()),
            ],
        )
        .await?;
        Ok(())
    }
}

impl Journey {
    /// Marks `arrived` the journeys whose arrival time has passed: what the
    /// jobs do every minute, and the dashboard on request. How many.
    pub async fn mark_arrived(db: &Db) -> Result<u64, zeste::db::Error> {
        let changed = db
            .execute_sql(
                "UPDATE timetable_journey SET status = 'arrived' \
                 WHERE status IN ('planned', 'running') AND arrives_at < now()",
                &[],
            )
            .await?;
        // Raw SQL: the cache is told what it wrote.
        db.wrote("timetable_journey");
        Ok(changed)
    }
}

pub mod journey_status {
    pub const PLANNED: &str = "planned";
    pub const RUNNING: &str = "running";
    pub const ARRIVED: &str = "arrived";
    pub const CANCELLED: &str = "cancelled";
}
