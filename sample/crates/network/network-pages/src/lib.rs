//! network: the pages. The railway's site shows its stations to
//! travellers: a page set (`#[derive(PageSet)]`), beside the API's
//! `StationResource`, which serves the same rows as JSON.

pub mod stations;

use zeste::pages::Pages;

/// The pages of this domain, merged into the railway's site.
pub fn pages() -> Pages {
    Pages::new().set::<stations::StationPages>()
}
