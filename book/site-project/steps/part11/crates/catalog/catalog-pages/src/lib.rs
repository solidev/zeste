//! catalog: the pages.
//!
//! One module per page set (`zeste add pages`), a folder with its templates
//! beside its Rust; `templates/` holds what every page shares
//! (`base.html`). The application's site merges these pages with the other
//! domains' (`site()` in the application crate).

pub mod account;
pub mod authors;
pub mod books;
pub mod contact;
pub mod feeds;
pub mod home;
mod lang;
mod layout;

pub use lang::Lang;
pub use layout::Layout;

use std::time::Duration;

use zeste::api::Who;
use zeste::pages::{Page, Pages};

/// The pages of this domain, merged into the application's site.
pub fn pages() -> Pages<Lang> {
    Pages::new()
        // ANCHOR: home
        .page(
            Page::get("home")
                .every_path("")
                .cached(Duration::from_secs(60))
                .to(home::home),
        )
        // ANCHOR_END: home
        .set::<books::BookPages>()
        .set::<authors::AuthorPages>()
        // ANCHOR: pages
        .page(
            Page::get("sign_in")
                .path(Lang::En, "sign-in")
                .path(Lang::Fr, "connexion")
                .to(account::sign_in),
        )
        .page(
            Page::get("account")
                .path(Lang::En, "account")
                .path(Lang::Fr, "compte")
                .allow(Who::Authenticated)
                .personal()
                .to(account::account),
        )
        // ANCHOR_END: pages
        // ANCHOR: contact
        .page(
            Page::post("contact")
                .every_path("contact")
                .throttle("3/hour")
                .to(contact::contact),
        )
        // ANCHOR_END: contact
        // ANCHOR: feeds
        .page(Page::get("feed").every_path("feed.xml").to(feeds::feed))
        .page(
            Page::get("sitemap")
                .every_path("sitemap.xml")
                .to(feeds::sitemap),
        )
    // ANCHOR_END: feeds
}
