//! A reservation's scans sent, streamed into the storage: a set of the
//! resource's actions.

use booking_models::Reservation;
use zeste::actions;
use zeste::api::{ApiError, Ctx, Uploads};

use super::views::ReservationResource;

#[actions(set = ScanUploads)]
impl ReservationResource {
    // ANCHOR: scans
    /// Scans sent with the reservation (a signed form, a voucher): each
    /// file of the form's `scans` stored as it comes, never held whole,
    /// under the reservation's folder. Answers their names. Up to 256 MiB,
    /// past `ZESTE_BODY_LIMIT`; another user's reservation is a 404 before
    /// any of the body is read.
    #[action(POST, body_limit = "256 MiB", parts(scans = "files"))]
    pub async fn scans(
        ctx: &Ctx,
        reservation: Reservation,
        mut uploads: Uploads,
    ) -> Result<Vec<String>, ApiError> {
        let mut names = Vec::new();
        while let Some(part) = uploads.next().await? {
            let Some(name) = part.safe_file_name() else {
                continue;
            };
            let key = super::files::scan_key(&reservation, &name)?;
            part.save(super::files::storage(ctx)?, &key).await?;
            names.push(name);
        }
        Ok(names)
    }
    // ANCHOR_END: scans
}
