//! What the layout of every page shows (`templates/base.html`): the
//! page's language (its `<html lang>`, its texts) and the home page's URL
//! in that language.

use zeste::pages::PageCall;
use zeste::translate::HasLanguage;

use crate::Lang;

// ANCHOR: layout
/// The layout's values, a field of each page's template (`layout`):
/// `tr!(self.layout, ..)` in a template (`HasLanguage` by its `lang`).
#[derive(HasLanguage)]
pub struct Layout {
    pub lang: Lang,
    pub home: String,
}

impl Layout {
    /// The layout of a page: its language, its home page.
    pub fn of(page: &PageCall<Lang>) -> Layout {
        Layout {
            lang: page.lang(),
            home: page.url("home", &[]),
        }
    }
}
// ANCHOR_END: layout
