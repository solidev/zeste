//! The compile errors of `#[page(..)]` (typed function pages), as
//! doctests: a baseline that compiles, then each mistake. Hidden from the
//! documentation; `tests/errors.rs` holds each to its `// error:` comment.
//!
//! ```
//! # use zeste::pages::{Html, PageCall, PageError, Pages, page};
//! #[page(GET, "pain/{slug}")]
//! async fn bread(page: PageCall, slug: String) -> Result<Html, PageError> {
//!     Html::of(slug)
//! }
//! let site: Pages = Pages::new().page(bread());
//! ```
//!
//! A segment no argument takes:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::pages::{Html, PageCall, PageError, page};
//! #[page(GET, "pain/{slug}")]
//! async fn bread(page: PageCall) -> Result<Html, PageError> {
//!     Html::of("bread")
//! }
//! // error: the path `pain/{slug}` has the segment `{slug}`, which no argument takes
//! ```
//!
//! An argument that is no segment (a typo):
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::pages::{Html, PageCall, PageError, page};
//! #[page(GET, "pain/{slug}")]
//! async fn bread(page: PageCall, slg: String) -> Result<Html, PageError> {
//!     Html::of(slg)
//! }
//! // error: `slg` is no segment of the path `pain/{slug}`
//! ```
//!
//! A page without its method:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::pages::{Html, PageCall, PageError, page};
//! #[page("pain/{slug}")]
//! async fn bread(page: PageCall, slug: String) -> Result<Html, PageError> {
//!     Html::of(slug)
//! }
//! // error: expected identifier
//! ```
//!
//! A function that is not `async`:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::pages::{Html, PageCall, PageError, page};
//! #[page(GET, "pain")]
//! fn bread(page: PageCall) -> Result<Html, PageError> {
//!     Html::of("bread")
//! }
//! // error: a page is an `async fn`
//! ```
//!
//! A language the site does not have:
//!
//! ```compile_fail
//! // features: pages, i18n
//! # use zeste::pages::{Html, PageCall, PageError, page};
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! #[page(GET, path(Fr = "pain", De = "brot"))]
//! async fn bread(page: PageCall<Lang>) -> Result<Html, PageError> {
//!     Html::of("bread")
//! }
//! // error: no variant, associated function, or constant named `De` found for enum `Lang`
//! ```
