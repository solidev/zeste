//! What the stations read from the query string besides their filters.

use zeste::api::Ctx;
use zeste::prelude::*;
use zeste::{ParamValue, Parameters};

use super::{StationOut, StationResource};
use crate::models::Station;

// ANCHOR: parameters
#[derive(Debug, Parameters)]
#[parameters(read_by(StationResource, StationOut), on(list, retrieve))]
pub struct StationParams {
    /// `all` adds the stations that are closed.
    #[parameter(default)]
    pub show: Show,
    /// `false` leaves out the halts, of one platform at most.
    #[parameter(default = true)]
    pub with_halts: bool,
    /// `lng,lat`: adds `distance`, in metres from there.
    pub near: Option<Vec<f64>>,
}
// ANCHOR_END: parameters

/// [`StationParams::show`]'s values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ParamValue)]
pub enum Show {
    /// The stations that are open.
    #[default]
    Open,
    /// Every one.
    All,
}

/// The stations a request sees: its list leaves out those closed, unless
/// it says `show=all`; an address of one always answers it.
pub fn shown(ctx: &Ctx) -> Query<Station> {
    let mut query = Query::new();
    if zeste::action_is!(ctx, StationResource, "list") {
        let params = ctx.parameters::<StationParams>();
        if params.show == Show::Open {
            query = query.filter(Station::status().eq("open"));
        }
        if !params.with_halts {
            query = query.filter(Station::platforms().gt(1));
        }
    }
    query
}
