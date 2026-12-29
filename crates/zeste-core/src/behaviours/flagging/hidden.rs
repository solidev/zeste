//! [`HiddenFlags`]: the flags `get_flags` leaves out (a Django
//! application's `flags_exclude`), by their prefixes, and `?full_flags`,
//! which shows them. [`Flags`](super::Flags) reads them.

use crate::api::QueryParams;
use crate::api::openapi::Parameter;
use crate::api::params::RawParams as _;

/// The flags a resource's `get_flags` leaves out: those that start with
/// one of [`PREFIXES`](HiddenFlags::PREFIXES). They are still on the
/// objects, filtered by and changed as any other; only their counts are
/// hidden, unless the request says `?full_flags`.
///
/// ```ignore
/// # // from: examples/services/src/articles/views.rs#hidden-flags
/// /// The marks the checks leave, not for the users' lists.
/// pub struct ArticleFlags;
///
/// impl HiddenFlags for ArticleFlags {
///     const PREFIXES: &'static [&'static str] = &["check:", "import:"];
/// }
///
/// # // from: examples/services/src/articles/views.rs#resource
/// /// Everyone reads the articles; the staff writes them.
/// #[derive(Resource)]
/// #[resource(model = Article, path = "articles", out = ArticleOut, input = ArticleIn,
///            behaviours(Tracking, Flags<ArticleFlags>, Content),
///            similar(embedding, cosine, public, max_rows = 10))]
/// #[rule(staff)]
/// #[rule(anyone, actions(list, retrieve, get_flags, similar))]
/// #[ordering(by(id, name), default("name"))]
/// pub struct ArticleResource;
/// ```
pub trait HiddenFlags: 'static {
    /// The prefixes of the flags left out; a whole flag is its own
    /// prefix.
    const PREFIXES: &'static [&'static str];
}

/// No flag hidden: what `Flags` alone counts.
pub struct AllFlags;

impl HiddenFlags for AllFlags {
    const PREFIXES: &'static [&'static str] = &[];
}

/// The parameter that shows every flag, whatever its value.
const FULL_FLAGS: &str = "full_flags";

/// Whether `get_flags` shows a flag: every one when the request says
/// `?full_flags` (present, whatever its value, as that Django
/// application reads it), else those `H` does not hide.
pub(super) fn shown<H: HiddenFlags>(params: &QueryParams) -> impl Fn(&str) -> bool {
    let full = params.get(FULL_FLAGS).is_some();
    move |flag| full || !H::PREFIXES.iter().any(|prefix| flag.starts_with(prefix))
}

/// `get_flags`' parameter for the document: `full_flags`, when `H` hides
/// some flags.
pub(super) fn parameters<H: HiddenFlags>() -> Vec<Parameter> {
    if H::PREFIXES.is_empty() {
        return Vec::new();
    }
    let hidden = H::PREFIXES
        .iter()
        .map(|prefix| format!("`{prefix}`"))
        .collect::<Vec<_>>()
        .join(", ");
    vec![
        Parameter::new(FULL_FLAGS, serde_json::json!({ "type": "boolean" })).described(&format!(
            "Present (whatever its value): every flag, those that start with {hidden} included."
        )),
    ]
}
