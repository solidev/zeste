//! The copies offered with an image in a page's `srcset`
//! (`Storage::srcset`): their widths, their keys.

use super::Sizes;

/// The widths offered when [`Sizes::only`] names none.
const WIDTHS: [u32; 7] = [160, 320, 480, 640, 960, 1280, 1920];

/// An image narrower than this is offered as it is too, besides its
/// copies: it is light, and the copy below may be much narrower. A wider
/// one is left out: an original is heavy, its copies are why it has any.
const LIGHT: u32 = 640;

/// The types whose copies are offered. Not a GIF: a copy would lose its
/// movement.
const TYPES: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

impl Sizes {
    /// Each width offered of the image `key`, `width` wide, with the key
    /// asked for: the narrowest first, none wider than the image. None for
    /// an image narrower than all of them.
    pub(super) fn offered_of(&self, key: &str, width: u32) -> Vec<(u32, String)> {
        let Some((stem, kind)) = key.rsplit_once('.') else {
            return Vec::new();
        };
        if !TYPES.contains(&kind.to_ascii_lowercase().as_str()) {
            return Vec::new();
        }
        let mut widths = self.only.clone().unwrap_or_else(|| WIDTHS.to_vec());
        widths.retain(|w| (1..=self.max.min(width)).contains(w));
        widths.sort_unstable();
        widths.dedup();
        if widths.is_empty() {
            return Vec::new();
        }
        let own = width < LIGHT && !widths.contains(&width);
        let copy = |w| (w, format!("{stem}--resize_{w}.webp"));
        let mut offered: Vec<(u32, String)> = widths.into_iter().map(copy).collect();
        offered.extend(own.then(|| (width, key.to_owned())));
        offered
    }
}
