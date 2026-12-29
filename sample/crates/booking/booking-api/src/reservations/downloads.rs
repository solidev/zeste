//! A reservation's files read: its ticket, its scans. A set of the
//! resource's actions; the files themselves are made in `files.rs`.

use booking_models::Reservation;
use zeste::actions;
use zeste::api::{ApiError, Cache, Download};

use super::views::ReservationResource;

#[actions(set = Downloads)]
impl ReservationResource {
    // ANCHOR: ticket
    /// The reservation's ticket, a text file made as it is sent. Another
    /// user's reservation is a 404, as its retrieve: the mode is checked
    /// before the action runs. Not for search engines.
    #[action(GET, file = "text/plain")]
    pub async fn ticket(reservation: Reservation) -> Result<Download, ApiError> {
        Ok(super::files::ticket(&reservation).header("x-robots-tag", "noindex"))
    }

    /// A scan sent with the reservation, by its name: the stored file,
    /// its ranges, `ETag` and `304`s answered by the storage; kept an hour
    /// by the user's browser alone.
    #[action(GET, path = "scans/{name}", file = "application/pdf")]
    pub async fn scan(
        reservation: Reservation,
        #[path] name: String,
    ) -> Result<Download, ApiError> {
        let key = super::files::scan_key(&reservation, &name)?;
        let hour = std::time::Duration::from_secs(3600);
        Ok(Download::stored(key)
            .named(&name)
            .cache(Cache::private(hour)))
    }
    // ANCHOR_END: ticket
}
