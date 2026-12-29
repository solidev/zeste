//! What booking does: finding room on a journey, taking it, giving it back.
//!
//! No HTTP here: these functions take a `Db` and plain values, and are
//! called by the resources (or by anything else).

mod statements;

pub use statements::{BOOKED_BY_JOURNEY, statements};

use std::collections::HashMap;
use std::fmt;

use booking_models::{Goods, GoodsId, PassengerId, Reservation, ReservationId, ReservationStatus};
use fleet_models::{Wagon, WagonId, wagon_kind};
use timetable_models::{Journey, JourneyId, journey_status};
use zeste::prelude::*;
use zeste::query::func;

/// A wagon of a journey, and what is left in it.
// Read as the wagons' rows (`Row`): the first four fields are the wagon's
// columns; `taken` and `free` depend on the journey, and are computed
// after (`skip`). As `rooms`' answer, the OpenAPI document describes it.
#[derive(Debug, Clone, PartialEq, Eq, Row)]
#[row(of = Wagon)]
pub struct Room {
    /// The wagon's key.
    #[row(from = id)]
    pub wagon: WagonId,
    pub position: i32,
    pub kind: String,
    pub capacity: i32,
    /// What the journey's reservations take: seats, or kilograms.
    #[row(skip)]
    pub taken: i64,
    /// What is left.
    #[row(skip)]
    pub free: i64,
}

/// The booked reservations whose seat is beyond their wagon's capacity:
/// a check over every reservation, read in chunks of `size` (Django's
/// `.iterator(chunk_size=…)`), so that a table that grows is never read
/// whole. Each chunk is one query; between two, nothing is held.
pub async fn seats_beyond_capacity(
    db: &Db,
    size: u32,
) -> Result<Vec<ReservationId>, zeste::db::Error> {
    let booked = Query::<Reservation>::new()
        .filter(Reservation::status().eq(ReservationStatus::Booked))
        .filter(Reservation::seat().is_not_null())
        .select((
            Reservation::id(),
            Reservation::seat(),
            Reservation::wagon().capacity(),
        ));
    let mut chunks = db.chunks(&booked, size);
    let mut beyond = Vec::new();
    while let Some(rows) = chunks.next().await? {
        let over = rows
            .into_iter()
            .filter(|(_, seat, capacity)| *seat > Some(*capacity));
        beyond.extend(over.map(|(id, ..)| id));
    }
    Ok(beyond)
}

/// What each wagon of the journey's train has left: seats for the
/// passenger wagons, kilograms for the freight ones.
pub async fn rooms(db: &Db, journey: &Journey) -> Result<Vec<Room>, zeste::db::Error> {
    let rooms = db
        .rows(
            &Query::<Wagon>::new()
                .filter(Wagon::train_id().eq(journey.train_id))
                .order_by([Wagon::position().asc()])
                .select(Room::columns()),
        )
        .await?;
    let booked = || {
        Query::<Reservation>::new()
            .filter(Reservation::journey_id().eq(journey.id))
            .filter(Reservation::status().eq(ReservationStatus::Booked))
    };
    // Two grouped queries, whatever the number of wagons.
    let seats = db
        .rows(
            &booked()
                .filter(Reservation::passenger_id().is_not_null())
                .group_by(Reservation::wagon_id())
                .select((Reservation::wagon_id(), func::count())),
        )
        .await?;
    let weights = db
        .rows(
            &booked()
                .filter(Reservation::goods_id().is_not_null())
                .group_by(Reservation::wagon_id())
                .select((
                    Reservation::wagon_id(),
                    func::sum(Reservation::goods().weight_kg()),
                )),
        )
        .await?;
    let seats: HashMap<WagonId, i64> = seats.into_iter().collect();
    let weights: HashMap<WagonId, i64> = weights
        .into_iter()
        .map(|(wagon, weight)| (wagon, weight.unwrap_or(0)))
        .collect();
    Ok(rooms
        .into_iter()
        .map(|room| {
            let taken = match room.kind.as_str() {
                wagon_kind::FREIGHT => weights.get(&room.wagon),
                _ => seats.get(&room.wagon),
            };
            let taken = taken.copied().unwrap_or(0);
            Room {
                taken,
                free: i64::from(room.capacity) - taken,
                ..room
            }
        })
        .collect())
}

/// What is asked for: a seat for a passenger, or room for goods.
#[derive(Debug, Clone, Copy)]
pub struct Request {
    pub journey: JourneyId,
    pub wagon: WagonId,
    pub passenger: Option<PassengerId>,
    pub goods: Option<GoodsId>,
    pub seat: Option<i32>,
}

/// Why a reservation is not made, or not cancelled.
#[derive(Debug)]
pub enum Refused {
    NotFound,
    /// The journey no longer takes reservations; holds its status.
    Closed(String),
    /// Neither a passenger nor goods, or both.
    Subject,
    /// The wagon is not one of the journey's train.
    Wagon,
    /// Passengers do not travel in freight wagons, nor goods on seats.
    Kind,
    /// A passenger needs a seat the wagon has.
    Seat,
    SeatTaken,
    /// Not enough room: holds what is left, in kilograms.
    Full(i64),
    AlreadyCancelled,
    Database(zeste::db::Error),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::NotFound => f.write_str("Not found."),
            Refused::Closed(status) => write!(f, "The journey is {status}: it cannot be booked."),
            Refused::Subject => f.write_str("A reservation is for a passenger or for goods."),
            Refused::Wagon => f.write_str("This wagon is not part of the journey's train."),
            Refused::Kind => f.write_str("This wagon does not take that."),
            Refused::Seat => f.write_str("Choose a seat the wagon has."),
            Refused::SeatTaken => f.write_str("This seat is taken."),
            Refused::Full(left) => write!(f, "Not enough room: {left} kg left."),
            Refused::AlreadyCancelled => f.write_str("The reservation is already cancelled."),
            Refused::Database(e) => write!(f, "{e}"),
        }
    }
}

impl From<zeste::db::Error> for Refused {
    fn from(e: zeste::db::Error) -> Self {
        Refused::Database(e)
    }
}

/// Checks that the request can be granted, and keeps it so until the end
/// of the transaction `db` is in: the journey's row is locked, so two
/// requests for the last seat are answered one after the other.
pub async fn check(db: &Db, request: Request) -> Result<(), Refused> {
    let journey = db
        .first(
            &Query::<Journey>::new()
                .filter(Journey::id().eq(request.journey))
                .for_update(),
        )
        .await?
        .ok_or(Refused::NotFound)?;
    if journey.status != journey_status::PLANNED {
        return Err(Refused::Closed(journey.status));
    }
    let room = rooms(db, &journey)
        .await?
        .into_iter()
        .find(|room| room.wagon == request.wagon)
        .ok_or(Refused::Wagon)?;
    let freight = room.kind == wagon_kind::FREIGHT;
    match (request.passenger, request.goods) {
        (Some(_), None) if freight => Err(Refused::Kind),
        (Some(_), None) => {
            let seat = request.seat.ok_or(Refused::Seat)?;
            if seat < 1 || seat > room.capacity {
                return Err(Refused::Seat);
            }
            let taken = Query::<Reservation>::new()
                .filter(Reservation::journey_id().eq(request.journey))
                .filter(Reservation::wagon_id().eq(request.wagon))
                .filter(Reservation::seat().eq(seat))
                .filter(Reservation::status().eq(ReservationStatus::Booked));
            match db.count(&taken).await? {
                0 => Ok(()),
                _ => Err(Refused::SeatTaken),
            }
        }
        (None, Some(_)) if !freight => Err(Refused::Kind),
        (None, Some(goods)) => {
            let goods = db
                .first(&Query::<Goods>::new().filter(Goods::id().eq(goods)))
                .await?
                .ok_or(Refused::NotFound)?;
            match i64::from(goods.weight_kg) <= room.free {
                true => Ok(()),
                false => Err(Refused::Full(room.free)),
            }
        }
        _ => Err(Refused::Subject),
    }
}

/// Cancels a reservation: its place is free again. The reservation's row
/// is locked for the duration; returns it as it is after the change.
pub async fn cancel(db: &Db, reservation: ReservationId) -> Result<Reservation, Refused> {
    let tx = db.begin().await?;
    let by_id = || Reservation::id().eq(reservation);
    let current = tx
        .db()
        .first(&Query::<Reservation>::new().filter(by_id()).for_update())
        .await?
        .ok_or(Refused::NotFound)?;
    if current.status == ReservationStatus::Cancelled {
        return Err(Refused::AlreadyCancelled);
    }
    tx.db()
        .execute(
            &Update::<Reservation>::new()
                .set(Reservation::status(), ReservationStatus::Cancelled)
                .filter(by_id()),
        )
        .await?;
    let cancelled = tx
        .db()
        .first(&Query::<Reservation>::new().filter(by_id()))
        .await?
        .ok_or(Refused::NotFound)?;
    tx.commit().await?;
    Ok(cancelled)
}
