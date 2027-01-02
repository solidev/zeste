//! The lines resource, its behaviours' settings and its action.

use network_models::{Line, LineId, LineLevel};
use zeste::Resource;
use zeste::api::{ApiError, Ctx};
use zeste::behaviours::{Flags, HiddenFlags};
use zeste::images::{Gallery, Images, Logo, LogoField};
use zeste::prelude::*;

use super::serializers::{LineIn, LineOut};
use crate::images::{ImageChanges, ImageResource};

/// The images of each line, in the order they were added.
/// A line's gallery: `network_line_images`.
pub struct LineImages;

impl Gallery for LineImages {
    type Images = ImageResource;
    type Changes = ImageChanges;
    const LINK: &'static str = "network_line_images";
    const FROM: &'static str = "line_id";
    const TO: &'static str = "image_id";
}

/// A line's logo: `logo_id`.
pub struct LineLogo;

impl LogoField for LineLogo {
    type Images = ImageResource;
    type Changes = ImageChanges;
    const COLUMN: &'static str = "logo_id";
}

/// The flags a job leaves on a line (`check:…`): on the lines, but not in
/// `get_flags`' counts, unless the request says `?full_flags`.
pub struct LineFlags;

impl HiddenFlags for LineFlags {
    const PREFIXES: &'static [&'static str] = &["check:"];
}

/// Everyone reads the lines; the staff writes them, sets their flags,
/// their logo and the images of their gallery.
#[derive(Resource)]
#[resource(
    model = Line,
    path = "lines",
    main,
    out = LineOut,
    input = LineIn,
    delete,
    actions,
    // `Tracking` and `Content` are the model's: they run on every write.
    behaviours(Flags<LineFlags>, Images<LineImages>, Logo<LineLogo>)
)]
#[rule(superuser)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve, get_flags, get_image, get_logo))]
#[rule(authenticated, actions(editable))]
// A code by a regular expression (`?search=^L[0-9]+$`), a description
// by its words, whatever their accents.
#[search(Line::code(), regex)]
#[search(Line::content_src(), unaccent_full_text)]
#[ordering(by(id, code, name), default("code"))]
pub struct LineResource;

#[zeste::actions]
impl LineResource {
    // ANCHOR: editable
    /// The lines the user may edit: a grant of `Edit` or `Manage`, theirs
    /// or one of their groups' (`Line::granted`).
    #[action(GET)]
    pub async fn editable(ctx: &Ctx) -> Result<Vec<LineId>, ApiError> {
        let Some(user) = ctx.user.as_ref() else {
            return Ok(Vec::new());
        };
        let query = Query::<Line>::new()
            .filter(Line::granted(user, LineLevel::Edit))
            .order_by([Line::id().asc()])
            .select((Line::id(),));
        let rows = ctx.db.rows(&query).await?;
        Ok(rows.into_iter().map(|(id,)| id).collect())
    }
    // ANCHOR_END: editable
}
