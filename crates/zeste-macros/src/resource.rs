//! `#[derive(Resource)]`: a model served as a REST resource, its
//! operations, rules, modes, listing and nested forms.
//!
//! [`expand`] parses, checks, then writes:
//!
//! - `def.rs`: the struct's attributes into a [`ResourceDef`], through
//!   `args.rs` (`#[resource(..)]`'s keys, `#[mode(..)]`) and `rules.rs`
//!   (`#[rule(..)]`, shared with the views);
//! - `check.rs`: the mistakes that need the whole resource (a rule that
//!   names an operation taken away, a mode without its query…), with
//!   `operations.rs` (`without(..)`) and `nest.rs` (`nested(..)`, each
//!   resolved into a [`Form`](nest::Form));
//! - `emit.rs`: the generated items, in order, one file each in `emit/`.

mod args;
mod check;
mod def;
mod emit;
mod nest;
mod operations;
mod rules;
mod similar;

use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Error, Expr, Ident, LitInt, LitStr, Path, Result};

use crate::sorting::{OrderingSpec, Search};
pub(crate) use rules::{Rule, parse_rule, spanned_idents};

/// `#[derive(Resource)]`: the attributes parsed, checked, then the
/// resource's items written.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let resource = ResourceDef::parse(&input)?;
    let checked = check::all(&resource)?;
    Ok(emit::all(&resource, &checked))
}

/// A resource, as its derive reads it: what every generated item is
/// written from.
struct ResourceDef {
    /// The struct's name.
    name: Ident,
    /// `model = …`, `path = "…"`, `out = …`: required, taken out of
    /// `args`.
    model: Path,
    path: LitStr,
    out: Path,
    args: ResourceArgs,
    rules: Vec<Rule>,
    modes: Vec<Mode>,
    /// The `#[search(..)]` fields, in order.
    search: Vec<Search>,
    /// `#[ordering(..)]`: the names a list is ordered by.
    ordering: OrderingSpec,
    /// The struct's doc comment.
    description: Option<String>,
}

impl ResourceDef {
    /// Its filter set's type: `()` when it has none.
    fn filters(&self) -> TokenStream {
        self.args
            .filters
            .as_ref()
            .map_or_else(|| quote!(()), |f| quote!(#f))
    }

    /// `pagination = cursor`: its lists go by a cursor, not counted.
    fn cursor(&self) -> bool {
        self.paginated_by("cursor")
    }

    /// It says `pagination = <mode>`.
    fn paginated_by(&self, mode: &str) -> bool {
        self.args
            .pagination
            .as_ref()
            .is_some_and(|said| said == mode)
    }
}

/// What checking finds out, that the items are written from: the search
/// fields (their modes read) and the nested forms (their names given).
struct Checked<'a> {
    /// Each `#[search(..)]`, as a `SearchField`.
    search: Vec<TokenStream>,
    forms: Vec<nest::Form<'a>>,
}

/// `#[resource(...)]`.
#[derive(Default)]
struct ResourceArgs {
    /// `model = …`, `path = "…"`, `out = …`: required, taken out by
    /// `ResourceDef::parse`.
    model: Option<Path>,
    path: Option<LitStr>,
    out: Option<Path>,
    /// `filters = …`: its filter set.
    filters: Option<Path>,
    /// `input = …`: what its writes read; without one, it has none.
    input: Option<Path>,
    /// `delete`: it has a destroy.
    delete: bool,
    /// `delete(answer = T)`: what a deletion answers.
    delete_answer: Option<syn::Type>,
    /// `without(create, ..)`: the operations taken away, with where each
    /// is named.
    without: Vec<(String, proc_macro2::Span)>,
    /// `hooks`: the application writes `impl Writes`.
    hooks: bool,
    /// `hooks_write(borrower)`: the columns the hooks write on a creation,
    /// by their names as sent, with where each is named.
    hooks_write: Vec<(String, proc_macro2::Span)>,
    /// `mode = …`: the type of its modes, each a `#[mode(..)]`.
    mode: Option<Path>,
    /// `query = …`: its base query, without modes.
    query: Option<Expr>,
    /// `actions`: it has an `#[actions]` block.
    actions: bool,
    /// `actions(Scans, Options)`: its action sets.
    action_sets: Option<crate::actions::sets::Sets>,
    /// `actions` and `actions(..)` both: its error, told beside the
    /// resource written with its sets.
    actions_twice: Option<Error>,
    /// `page_size = …`, `max_page_size = …`.
    page_size: Option<LitInt>,
    max_page_size: Option<LitInt>,
    /// `pagination = pages | limit_offset | cursor | none`, and where it
    /// is said.
    pagination: Option<syn::Ident>,
    /// `max_rows = …`: the most rows a list without pagination answers.
    max_rows: Option<LitInt>,
    /// `walk = "300ms"`: how long a page may be looked for along the
    /// index of its order, in milliseconds, and where it is said.
    walk: Option<(u64, proc_macro2::Span)>,
    /// `count = exact | estimate | none`.
    count: Option<syn::Ident>,
    /// `ignore_unknown_fields`: a name of `fields`, `omit` or `include`
    /// its output does not have is ignored (as Django does), not a 400.
    ignore_unknown_fields: bool,
    /// `lookup = slug`: the field its URLs name an object by.
    lookup: Option<syn::Ident>,
    /// `options(name = value, flag)`: kept for the plugins.
    options: Vec<(String, TokenStream)>,
    /// `behaviours(Tracking, Flags, Compiled<Pandoc>)`.
    behaviours: Vec<syn::Type>,
    /// `exports(StationXlsx)`.
    exports: Vec<syn::Type>,
    /// `parameters(StationParams, SafeDelete)`: the typed parameters it
    /// reads.
    parameters: Vec<syn::Type>,
    /// `title = "…"`: its name for readers.
    title: Option<LitStr>,
    /// `one = "…"`: one of its objects, with its article.
    one: Option<LitStr>,
    /// The models of other resources its writes change.
    touches: Option<Vec<syn::Path>>,
    /// `answers(409)`: what its writes may refuse with, in its hooks.
    answers: Vec<crate::actions::answers::Declared>,
    /// The one of its table's resources that its keys name.
    main: bool,
    /// `throttle(..)`.
    throttle: Option<crate::throttle::Throttle>,
    /// `body_limit = "64 MiB"`: its writes' largest body, in bytes.
    body_limit: Option<u64>,
    /// `nested(..)`, each a form of its own.
    nested: Vec<Nest>,
    /// `flat = false`: its own routes are not served.
    flat: Option<syn::LitBool>,
    /// `nested(..)` or `flat` without zeste's feature `nested-routes`.
    unfeatured: Option<Error>,
    /// `similar(column, distance, ..)`: the action `similar`.
    similar: Option<similar::SimilarArgs>,
    /// `semantic(column, distance, ..)`: the action `semantic`.
    semantic: Option<similar::SimilarArgs>,
}

/// `nested(under = Parent, by = column, name = "…", flat = false)`.
struct Nest {
    /// The parent resource, or one of its forms (`StationResource::in_region`).
    under: Path,
    /// The column that holds the parent's key.
    by: syn::Ident,
    /// `name = "…"`: its name, when not the one made of `under` and `by`.
    name: Option<LitStr>,
    /// `flat = false`: the resource's own routes are not served for it.
    flat: Option<syn::LitBool>,
    /// Where `nested` is written.
    span: proc_macro2::Span,
}

/// `#[mode(Mode::Variant, query = .., hide(..))]`.
struct Mode {
    /// Its value, the `match` arm's pattern: `Mode::Read`.
    pattern: Path,
    /// `query = …`: its base query, required.
    query: Option<Expr>,
    /// `hide(..)`: the fields of the output it leaves out, `a.b` inside a
    /// nested one.
    hide: Vec<String>,
    /// Where each path of `hide` is written.
    hide_spans: Vec<proc_macro2::Span>,
}
