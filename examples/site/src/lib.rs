//! A library's site, in French (at the root), in English (`/en`) and in
//! Spanish (`/es`): HTML pages, no JSON API.
//!
//! ```text
//! src/
//!   models/        a file per table; an article's fields are translated
//!   lang.rs        the site's languages
//!   frame.rs       what every page shows: the menu, who is signed in
//!   home.rs        a page kept in the cache
//!   books/         a page set: its list, each book's page, a button
//!   articles/      a page as a function, its address in each language
//!   shelves.rs     a list made by hand
//!   account.rs     signing in
//!   contact.rs     a form of no model
//!   feeds.rs       a feed of the articles, a sitemap
//! templates/       the layout; a page's template is beside its Rust
//! locale/          the texts' translations, written with `zeste messages`
//! front/dist/      the front end's files, built into the binary
//! ```

pub mod account;
pub mod articles;
pub mod books;
pub mod contact;
pub mod feeds;
pub mod frame;
pub mod home;
mod lang;
pub mod models;
pub mod shelves;

pub use lang::Lang;

use std::time::Duration;

use zeste::cache::Cache;
use zeste::pages::{Assets, Page, Pages};
use zeste_auth::Auth;
use zeste_auth::models::User;

/// The front end's build, in the binary.
// ANCHOR: embed
#[zeste::pages::embed("front/dist/assets")] // from the crate's folder
struct Front;
// ANCHOR_END: embed

// ANCHOR: pages
/// The site's pages.
pub fn pages() -> Pages<Lang> {
    Pages::<Lang>::new()
        .page(
            Page::get("home")
                .every_path("")
                .cached(Duration::from_secs(60))
                .to(home::home),
        )
        .page(
            Page::get("shelves")
                .path(Lang::Fr, "rayons/{shelf}")
                .path(Lang::En, "shelves/{shelf}")
                .path(Lang::Es, "estantes/{shelf}")
                .to(shelves::shelf),
        )
        .set::<books::BookPages>() // /livres (books:list), /livres/{slug} (books:detail)
        .page(articles::article()) // the page `article`, at /article/{slug}
        .merge(service_pages())
        // A page that refuses an anonymous reader sends them there.
        .sign_in("sign_in")
        .not_found(home::not_found)
        // The site's address, before the paths of the feed.
        .origin("https://library.example")
}
// ANCHOR_END: pages

/// The pages besides: signing in, a form, what other programs read.
fn service_pages() -> Pages<Lang> {
    Pages::new()
        .page(
            Page::get("sign_in")
                .every_path("compte")
                .to(account::sign_in),
        )
        .page(
            Page::post("contact")
                .every_path("contact")
                .throttle("3/hour")
                .to(contact::contact),
        )
        .page(Page::get("feed").every_path("feed.xml").to(feeds::feed))
        .page(
            Page::get("sitemap")
                .every_path("sitemap.xml")
                .to(feeds::sitemap),
        )
}

/// How the readers sign in: zeste-auth's cookies.
fn auth() -> Auth<User> {
    Auth::from_env()
        // Without ZESTE_JWT_SECRET, a secret everyone knows: to try the
        // example, not to deploy it.
        .unwrap_or_else(|_| Auth::new("the example's secret, for development only"))
        // Over http in development; without `insecure`, https only.
        .cookies(zeste_auth::Cookies::new().insecure())
        .without_codes()
        .without_reset()
}

/// The application.
pub fn app() -> zeste::Application {
    zeste::Application::new("The library", env!("CARGO_PKG_VERSION"))
        .models(zeste_auth::models::migrations())
        .models(models::migrations())
        .with(auth())
        // What keeps the home page and the menu.
        .with(Cache::memory())
        // ANCHOR: assets
        .with(Assets::embedded::<Front>("/assets"))
        // ANCHOR_END: assets
        // ANCHOR: with
        .with(pages())
    // ANCHOR_END: with
}
