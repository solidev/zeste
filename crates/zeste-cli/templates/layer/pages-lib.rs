//! {domain}: the pages.
//!
//! One module per page set (`zeste add pages`), a folder with its templates
//! beside its Rust; `templates/` holds what every page shares
//! (`base.html`). The application's site merges these pages with the other
//! domains' (`site()` in the application crate).

/// The pages of this domain, merged into the application's site.
pub fn pages() -> zeste::pages::Pages {{
    zeste::pages::Pages::new()
}}
