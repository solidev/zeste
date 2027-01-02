//! HTML pages (feature `pages`): a site's pages, each named, with a path
//! per language, rendered by templates (askama's, or anything that is
//! `Display`), and its error pages (HTML, or JSON for a client that asks
//! JSON). Book: "Pages".
//!
//! ```ignore
//! # // from: examples/site/src/lib.rs#pages
//! /// The site's pages.
//! pub fn pages() -> Pages<Lang> {
//!     Pages::<Lang>::new()
//!         .page(
//!             Page::get("home")
//!                 .every_path("")
//!                 .cached(Duration::from_secs(60))
//!                 .to(home::home),
//!         )
//!         .page(
//!             Page::get("shelves")
//!                 .path(Lang::Fr, "rayons/{shelf}")
//!                 .path(Lang::En, "shelves/{shelf}")
//!                 .path(Lang::Es, "estantes/{shelf}")
//!                 .to(shelves::shelf),
//!         )
//!         .set::<books::BookPages>() // /livres (books:list), /livres/{slug} (books:detail)
//!         .page(articles::article()) // the page `article`, at /article/{slug}
//!         .merge(service_pages())
//!         // A page that refuses an anonymous reader sends them there.
//!         .sign_in("sign_in")
//!         .not_found(home::not_found)
//!         // The site's address, before the paths of the feed.
//!         .origin("https://library.example")
//! }
//!
//! # // from: examples/site/src/lib.rs#with
//! .with(pages())
//! ```
//!
//! The master language lives at the root, another under its code
//! (`/en/shelves/romans`): a page's language is its URL's, and
//! its `ctx.langs()` that language then the master. The pages answer
//! what no other route serves (the application's fallback): a path no page
//! serves either is the 404 page.
//!
//! - `lang.rs`: [`SiteLanguage`], a site's languages; [`OneLanguage`],
//!   a site's that has one (the default);
//! - `page.rs`: [`Page`], a page's name, paths and handler;
//! - `site.rs`: the pages together, matching a path, the problems `zeste
//!   check` says;
//! - `call.rs`: [`PageCall`], what a handler is given (its context,
//!   segments, URLs);
//! - `html.rs`: [`Html`], [`PageError`];
//! - `errors.rs`: the error answers, HTML or JSON;
//! - `entry.rs`: a kept page or fragment, its tables recorded;
//! - `form.rs`: [`Form`], a form posted to a page;
//! - `fragment.rs`: [`Fragment`], a piece of a page kept on its own;
//! - `assets.rs`: [`Assets`], a folder of the front end's files;
//! - `redirects.rs`: [`Redirects`], old addresses moved or gone;
//! - `xml.rs`: [`Feed`] (RSS), [`Sitemap`], [`SitemapIndex`].

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

mod assets;
mod call;
mod common;
#[cfg(feature = "cache")]
mod entry;
mod errors;
mod form;
mod form_state;
mod fragment;
mod guard;
mod html;
mod kept;
mod lang;
mod links;
mod listed;
mod listing;
mod object;
mod page;
#[doc(hidden)]
pub mod page_fn_checks;
#[doc(hidden)]
pub mod page_set_checks;

mod redirects;
mod routing;
mod serve;
pub mod set;
mod site;
#[doc(hidden)]
pub mod template_checks;
mod writes;
mod xml;

pub use assets::Assets;
pub use call::{OfLanguage, PageCall};
pub use common::Common;
pub use form::Form;
pub use form_state::FormState;
pub use fragment::{Fragment, FragmentCall};
pub use html::{Html, PageError};
pub use lang::{OneLanguage, SiteLanguage};
pub use links::{LinkError, PageLink, SiteUrls};
pub use listed::Listed;
pub use listing::Listing;
pub use page::Page;
pub use redirects::{RedirectRow, Redirects};
#[cfg(feature = "embedded-assets")]
#[doc(hidden)]
pub use rust_embed;
pub use set::{
    DetailTemplate, FormTemplate, ListTemplate, NoPage, OwnPages, PageSet, SameModel, SetPath,
    own_detail_page, own_page,
};
pub use site::Pages;
pub use writes::{PageModel, Written};
pub use xml::{Feed, Item, SITEMAP_URLS, Sitemap, SitemapIndex, SitemapUrl, escape};
/// A front end's files built into the binary (`Assets::embedded`).
#[cfg(feature = "embedded-assets")]
pub use zeste_macros::embed;
/// An askama template beside the Rust file that names it:
/// `#[template("list.html")]` (book: "Where templates live").
pub use zeste_macros::template;
pub use zeste_macros::{PageSet, own_pages, page};
