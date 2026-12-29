//! Delay: the table `railway_delay`.

use super::{Journey, JourneyId};
use jiff::Timestamp;
use zeste::prelude::*;

/// A journey said to be late, by so many minutes.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_delay")]
pub struct Delay {
    pub id: DelayId,
    #[fk(Journey, on_delete = cascade)]
    pub journey_id: JourneyId,
    pub minutes: i32,
    #[column(db_default = "now()", index)]
    pub reported: Timestamp,
}
