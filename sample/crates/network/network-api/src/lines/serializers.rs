//! What goes out of the lines resource, and what comes in.

use jiff::Timestamp;
use network_models::{ImageId, Line, LineId, LineLevel};
use zeste::Serializer;
use zeste::prelude::*;

use crate::images::ImageOut;

/// A line as it goes out.
#[derive(Debug, Clone, Serializer)]
#[serializer(model = Line)]
pub struct LineOut {
    #[field(mandatory)]
    pub id: Option<LineId>,
    #[field(mandatory)]
    pub code: Option<String>,
    pub name: Option<String>,
    pub flags: Option<Vec<String>>,
    pub content_src: Option<String>,
    /// Written by `Content`, from `content_src`.
    pub content_html: Option<String>,
    /// Written by `Tracking`.
    pub created: Option<Timestamp>,
    pub updated: Option<Timestamp>,
    /// Written by the input, or by the actions of `Logo`.
    #[field(name = "logo")]
    pub logo_id: Option<Option<ImageId>>,
    #[nested(key = logo_id, on_request)]
    pub logo_details: Option<Option<ImageOut>>,
    /// The images of its gallery, added and removed by the actions of
    /// `Images`.
    #[m2m_ids(hop = network_models::LINE_IMAGES, link_order)]
    pub images: Option<Vec<ImageId>>,
    /// The same images, by title.
    // `query`: the ids read through a query on the images, in its order
    // (DRF's `Meta.ordering` of the target).
    #[m2m_ids(
        hop = network_models::LINE_IMAGES,
        query = zeste::query::Query::<network_models::Image>::new().order_by([network_models::Image::title().asc()]),
        on_request
    )]
    pub images_by_title: Option<Vec<ImageId>>,
    // ANCHOR: user-level
    /// The levels the user holds on the line (`["edit", "read"]`), from
    /// its grants: sent when asked (`?fields=id,user_level`).
    #[computed(levels = Line, on_request)]
    pub user_level: Option<LevelSet<LineLevel>>,
    // ANCHOR_END: user-level
}

/// What can be written on a line: every column, as the model says it
/// (`code` unique, `content_src` blank by default), but those its
/// behaviours write on a creation: `created` and `updated` (`Tracking`),
/// `content_html` (`Content`, from `content_src`). The flags and the logo
/// are written too, as DRF's `"__all__"` does: `Flags` and `Logo` need
/// those columns but leave them to the client (their actions change them
/// one by one).
#[zeste::input(model = Line, fields = all, exclude(created, updated, content_html))]
pub struct LineIn {
    /// The images of its gallery, all at once: the ids of existing
    /// images (the gallery's actions add and remove them one by one).
    #[input(m2m = network_models::LINE_IMAGES)]
    pub images: Option<Vec<ImageId>>,
}
