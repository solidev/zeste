//! The models of the unit tests, written by hand with the raw API (what
//! the derive emits): a journey from a station, its stops, a wagon. Each
//! column is a function, as a derive's paths are.

#![allow(
    dead_code,
    reason = "each test uses the models it needs, none all of them"
)]

use jiff::{
    Timestamp,
    civil::{Date, DateTime},
};

use crate::meta::{Hop, HopKind, Model};
use crate::path::{NotNull, Null, Path, Prefix};
use crate::query::Query;

/// A journey: `departs_at` a moment, `origin` a station.
pub(crate) struct Journey;
/// A station: `opened` a date, `city` a text.
pub(crate) struct Station;
/// A stop of a journey: `arrives_at` a nullable moment.
pub(crate) struct Stop;
/// A wagon: `kind`, `capacity`.
pub(crate) struct Wagon;

macro_rules! models {
    ($($model:ident => $table:literal [$($col:literal),*];)*) => {$(
        impl crate::meta::Unscoped for $model {}
        impl Model for $model {
            const TABLE: &'static str = $table;
            const PK: &'static str = "id";
            const COLUMNS: &'static [&'static str] = &[$($col),*];
        }
    )*};
}

models!(
    Journey => "journey" ["id", "code", "departs_at", "arrives_at", "local", "origin_id", "diverted_id"];
    Station => "station" ["id", "name", "city", "opened", "platforms"];
    Stop => "stop" ["id", "journey_id", "rank", "arrives_at"];
    Wagon => "wagon" ["id", "kind", "capacity"];
);

static JOURNEY_ORIGIN: Hop = Hop {
    name: "origin",
    from_col: "origin_id",
    to_table: "station",
    to_col: "id",
    kind: HopKind::Fk { nullable: false },
};

/// A nullable key: the station a journey may be diverted to.
static JOURNEY_DIVERTED: Hop = Hop {
    name: "diverted",
    from_col: "diverted_id",
    to_table: "station",
    to_col: "id",
    kind: HopKind::Fk { nullable: true },
};

static JOURNEY_STOPS: Hop = Hop {
    name: "stops",
    from_col: "id",
    to_table: "stop",
    to_col: "journey_id",
    kind: HopKind::Reverse,
};

impl Journey {
    pub(crate) fn code() -> Path<String> {
        Prefix::root::<Journey>().col("code")
    }
    pub(crate) fn departs_at() -> Path<Timestamp> {
        Prefix::root::<Journey>().col("departs_at")
    }
    pub(crate) fn arrives_at() -> Path<Timestamp> {
        Prefix::root::<Journey>().col("arrives_at")
    }
    /// A `timestamp without time zone`.
    pub(crate) fn local() -> Path<DateTime> {
        Prefix::root::<Journey>().col("local")
    }
    pub(crate) fn origin() -> Prefix {
        Prefix::root::<Journey>().hop(&JOURNEY_ORIGIN)
    }
    pub(crate) fn diverted() -> Prefix {
        Prefix::root::<Journey>().hop(&JOURNEY_DIVERTED)
    }
    pub(crate) fn stops() -> Prefix {
        Prefix::root::<Journey>().hop(&JOURNEY_STOPS)
    }
}

impl Station {
    pub(crate) fn name() -> Path<String> {
        Prefix::root::<Station>().col("name")
    }
    pub(crate) fn city() -> Path<String> {
        Prefix::root::<Station>().col("city")
    }
    pub(crate) fn opened() -> Path<Date, Null> {
        Prefix::root::<Station>().col_as("opened")
    }
    pub(crate) fn platforms() -> Path<i32> {
        Prefix::root::<Station>().col("platforms")
    }
}

impl Stop {
    pub(crate) fn rank() -> Path<i32> {
        Prefix::root::<Stop>().col("rank")
    }
    pub(crate) fn arrives_at() -> Path<Timestamp, Null> {
        Prefix::root::<Stop>().col_as("arrives_at")
    }
}

impl Wagon {
    pub(crate) fn kind() -> Path<String> {
        Prefix::root::<Wagon>().col("kind")
    }
    pub(crate) fn capacity() -> Path<i32, NotNull> {
        Prefix::root::<Wagon>().col("capacity")
    }
}

/// The SQL of a query, its parameters after it.
pub(crate) fn sql<M: Model, Out>(query: Query<M, Out>) -> String {
    query.to_sql().expect("the query renders").to_string()
}
