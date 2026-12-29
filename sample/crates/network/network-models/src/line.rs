//! Line: the table `network_line`.

use crate::{Image, ImageId};
use zeste::prelude::*;

/// A line of the network, as the timetables name it. Its columns come
/// with the behaviours of its resource: when it was created and changed,
/// its flags, its description in markdown and that description in HTML.
#[zeste::with_fields(
    zeste::behaviours::tracking,
    zeste::behaviours::flags,
    zeste::behaviours::content
)]
///
/// Its logo is an image, and so is each image of its gallery, through
/// `network_line_images`.
#[derive(Debug, Clone, Model)]
// When a line was created and changed, and its description in HTML, are
// the model's: every write sets them, the API's and the code's
// (`line.save(&db)`).
#[model(
    table = "network_line",
    behaviours(zeste::behaviours::Tracking, zeste::behaviours::Content)
)]
#[index(name = "network_line_flags_idx", sql = "USING gin (flags)")]
#[m2m(name = images, model = Image, through = "network_line_images", from = "line_id", to = "image_id")]
pub struct Line {
    pub id: LineId,
    #[column(max_length = 10, unique)]
    pub code: String,
    #[column(max_length = 200)]
    pub name: String,
    #[fk(Image, on_delete = set_null, name = logo)]
    pub logo_id: Option<ImageId>,
}
