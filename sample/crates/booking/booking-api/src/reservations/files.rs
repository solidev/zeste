//! A reservation's files: its ticket, made as it is sent, and the scans
//! sent with it (a signed form, a voucher), kept in the storage under the
//! reservation's folder. What the actions of `downloads.rs` and `uploads.rs` answer.

use booking_models::Reservation;
use zeste::api::files::{Files, FilesService};
use zeste::api::{ApiError, Bytes, Ctx, Download};

/// The ticket of `reservation`, a text file sent line by line as it is
/// made (`Download::streamed`): a long statement would be sent the same
/// way, never held whole.
pub fn ticket(reservation: &Reservation) -> Download {
    let lines = [
        "THE RAILWAY\n".to_owned(),
        format!("Reservation {}\n", reservation.code),
        format!(
            "Journey {}, wagon {}\n",
            reservation.journey_id, reservation.wagon_id
        ),
        match reservation.seat {
            Some(seat) => format!("Seat {seat}\n"),
            None => "Goods\n".to_owned(),
        },
    ];
    let pieces = futures_util::stream::iter(
        lines
            .into_iter()
            .map(|line| Ok::<_, std::io::Error>(Bytes::from(line))),
    );
    Download::streamed("text/plain; charset=utf-8", pieces)
        .named(&format!("ticket-{}.txt", reservation.code))
        .attachment()
}

/// The application's storage (the storage plugin's), where the scans go.
pub fn storage(ctx: &Ctx) -> Result<&dyn Files, ApiError> {
    match ctx.service::<FilesService>() {
        Some(FilesService(files)) => Ok(files.as_ref()),
        None => Err(ApiError::Internal("the railway has no storage".to_owned())),
    }
}

/// The folder of `reservation`'s scans in the storage.
pub fn scans_folder(reservation: &Reservation) -> String {
    format!("reservations/{}/scans", reservation.id)
}

/// The key of the scan `name` of `reservation`: a name of the folder's,
/// never a path out of it (a 404 otherwise).
pub fn scan_key(reservation: &Reservation, name: &str) -> Result<String, ApiError> {
    let plain = !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'));
    match plain {
        true => Ok(format!("{}/{name}", scans_folder(reservation))),
        false => Err(ApiError::NotFound),
    }
}
