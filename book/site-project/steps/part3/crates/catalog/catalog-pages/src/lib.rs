//! catalog: the pages.
//!
//! One module per page set (`zeste add pages`), a folder with its templates
//! beside its Rust; `templates/` holds what every page shares
//! (`base.html`). The application's site merges these pages with the other
//! domains' (`site()` in the application crate).

pub mod authors;
pub mod books;
pub mod home;

use zeste::pages::{Page, Pages};

/// The pages of this domain, merged into the application's site.
pub fn pages() -> Pages {
    Pages::new()
        .page(Page::get("home").every_path("").to(home::home))
        .set::<books::BookPages>()
        .set::<authors::AuthorPages>()
}
