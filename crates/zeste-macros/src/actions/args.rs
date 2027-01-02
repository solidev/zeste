//! `#[action(..)]` read: its keys (`parse_key`, shared with the views'
//! `#[endpoint(..)]`), checked into an `ActionArgs`, and its path cut into
//! parts (`path_parts`), texts and `{segments}`.

use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::{Error, Ident, LitStr, Result};

/// `#[action(GET)]`, `#[action(POST, name = "…")]`, `#[action(GET, cached)]`,
/// `#[action(GET, cached(Line))]`, `#[action(POST, status = 201)]`,
/// `#[action(GET, path = "lines/{line}")]`, `#[action(GET, sse)]`.
pub struct ActionArgs {
    /// `GET`, `POST`, `PUT`, `PATCH` or `DELETE`.
    pub method: Ident,
    /// `name = "…"`: its name, when it is not its function's.
    pub name: Option<LitStr>,
    /// Its part of the URL, when it is not its name.
    pub path: Option<LitStr>,
    /// Its answers kept by the cache and tagged by `ETags`, as a list's:
    /// a GET only.
    pub cached: bool,
    /// The models whose tables a `cached` answer reads (`cached(Line)`).
    pub reads: Vec<syn::Path>,
    /// `touches(Invoice)`: the models of other resources it writes.
    pub touches: Option<Vec<syn::Path>>,
    /// The status of its answer: 200 unless said.
    pub status: u16,
    /// `throttle(..)`: a budget of its own.
    pub throttle: Option<crate::throttle::Throttle>,
    /// `sse`: it answers events as they come (`Sse<T>`), a GET only.
    pub sse: bool,
    /// `file = "application/pdf"`: the type of the file it answers
    /// (`Download`), for the document.
    pub file: Option<LitStr>,
    /// `body_limit = "2 GiB"`: the largest body it reads, in bytes.
    pub body_limit: Option<u64>,
    /// `parts(scans = "files", note = "text")`, `parts(*)`: the parts
    /// its `Uploads` reads, and where it is written.
    pub parts: Option<(crate::actions::parts::Parts, Span)>,
    /// `answers(409, 422 = CompileErrors)`: the refusals it may answer
    /// besides zeste's, for the document.
    pub answers: Vec<crate::actions::answers::Declared>,
}

/// The methods an action may have.
const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];

/// Reads one key of `#[action(..)]` or `#[endpoint(..)]` into `args`;
/// `false` when the key is not one of an action's.
pub fn parse_key(meta: &syn::meta::ParseNestedMeta, args: &mut PartialArgs) -> Result<bool> {
    if METHODS.iter().any(|m| meta.path.is_ident(m)) {
        if args.method.is_some() {
            return Err(meta.error("an action has one method"));
        }
        args.method = meta.path.get_ident().cloned();
    } else if meta.path.is_ident("name") {
        args.name = Some(meta.value()?.parse()?);
    } else if meta.path.is_ident("path") {
        args.path = Some(meta.value()?.parse()?);
    } else if meta.path.is_ident("cached") {
        args.cached = Some(meta.path.span());
        if meta.input.peek(syn::token::Paren) {
            args.reads.extend(models(meta)?);
        }
    } else if meta.path.is_ident("touches") {
        args.touches = Some((meta.path.span(), models(meta)?));
    } else if meta.path.is_ident("status") {
        let lit: syn::LitInt = meta.value()?.parse()?;
        let status: u16 = lit.base10_parse()?;
        if !(200..300).contains(&status) || status == 204 {
            return Err(Error::new(
                lit.span(),
                "an action answers a body: a status of 2xx, not 204",
            ));
        }
        args.status = Some(status);
    } else if meta.path.is_ident("throttle") {
        args.throttle = Some(crate::throttle::parse(meta)?);
    } else if meta.path.is_ident("sse") {
        args.sse = Some(meta.path.span());
    } else if meta.path.is_ident("body_limit") {
        args.body_limit = Some(crate::body_limit::parse(&meta.value()?.parse()?)?);
    } else if meta.path.is_ident("parts") {
        args.parts = Some((crate::actions::parts::parse(meta)?, meta.path.span()));
    } else if meta.path.is_ident("answers") {
        args.answers = crate::actions::answers::parse(meta, crate::actions::answers::Of::Action)?;
    } else if meta.path.is_ident("file") {
        args.file = Some(media_type(meta.value()?.parse()?)?);
    } else {
        return Ok(false);
    }
    Ok(true)
}

/// `(Invoice, Subscription)`: models, by their paths.
pub fn models(meta: &syn::meta::ParseNestedMeta) -> Result<Vec<syn::Path>> {
    let content;
    syn::parenthesized!(content in meta.input);
    let models = content.parse_terminated(syn::Path::parse_mod_style, syn::Token![,])?;
    Ok(models.into_iter().collect())
}

/// `Option<&'static [&'static str]>`: the tables of the models `touches`
/// names.
pub fn touched(models: Option<&[syn::Path]>) -> proc_macro2::TokenStream {
    match models {
        None => quote::quote!(::core::option::Option::None),
        Some(models) => quote::quote!(::core::option::Option::Some(
            const { &[#(<#models as ::zeste::query::Model>::TABLE),*] as &[&str] }
        )),
    }
}

/// `#[action(..)]` as it is read, before what it must have is checked.
#[derive(Default)]
pub struct PartialArgs {
    /// Its method: required (`finish`).
    pub method: Option<Ident>,
    pub name: Option<LitStr>,
    pub path: Option<LitStr>,
    /// Where `cached` is written: refused there on another method than
    /// GET.
    pub cached: Option<Span>,
    pub reads: Vec<syn::Path>,
    /// Where `touches` is written, and its models: refused on a GET.
    pub touches: Option<(Span, Vec<syn::Path>)>,
    /// A 2xx but 204, 200 unless said.
    pub status: Option<u16>,
    pub throttle: Option<crate::throttle::Throttle>,
    /// Where `sse` is written: a GET only, not `cached`.
    pub sse: Option<Span>,
    pub file: Option<LitStr>,
    pub body_limit: Option<u64>,
    pub parts: Option<(crate::actions::parts::Parts, Span)>,
    pub answers: Vec<crate::actions::answers::Declared>,
}

impl PartialArgs {
    /// The arguments, checked: a method, `cached` on a GET only.
    pub fn finish(self, span: Span) -> Result<ActionArgs> {
        let method = self.method.ok_or_else(|| {
            Error::new(
                span,
                "an action says its method: GET, POST, PUT, PATCH or DELETE",
            )
        })?;
        if let Some(span) = self.cached
            && method != "GET"
        {
            return Err(Error::new(
                span,
                format!(
                    "`cached` is for a GET action: a {method} changes something, its answer \
                     is not kept"
                ),
            ));
        }
        if let Some((span, _)) = &self.touches
            && method == "GET"
        {
            return Err(Error::new(
                *span,
                "`touches` says what an action writes: a GET changes nothing",
            ));
        }
        if let Some(span) = self.sse {
            if method != "GET" {
                return Err(Error::new(
                    span,
                    format!(
                        "`sse` is for a GET action: a browser's `EventSource` sends a GET, not a {method}"
                    ),
                ));
            }
            if self.cached.is_some() {
                return Err(Error::new(
                    span,
                    "an `sse` action is not `cached`: its events are sent as they come, never kept",
                ));
            }
        }
        Ok(ActionArgs {
            sse: self.sse.is_some(),
            method,
            name: self.name,
            path: self.path,
            cached: self.cached.is_some(),
            reads: self.reads,
            touches: self.touches.map(|(_, models)| models),
            status: self.status.unwrap_or(200),
            throttle: self.throttle,
            file: self.file,
            body_limit: self.body_limit,
            parts: self.parts,
            answers: self.answers,
        })
    }
}

/// `file = "…"`'s value, checked: a media type (`application/pdf`), or
/// a range of them (`image/*`).
fn media_type(lit: LitStr) -> Result<LitStr> {
    let value = lit.value();
    let fits = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "!#$&-^_.+*".contains(c))
    };
    match value.split_once('/') {
        Some((kind, sub)) if fits(kind) && fits(sub) => Ok(lit),
        _ => Err(Error::new(
            lit.span(),
            format!(
                "`file = \"{value}\"` is not a media type: write it `type/subtype` \
                 (`application/pdf`, `text/csv`, `image/*`)"
            ),
        )),
    }
}

pub(super) fn parse_args(attr: &syn::Attribute) -> Result<ActionArgs> {
    let mut args = PartialArgs::default();
    attr.parse_nested_meta(|meta| {
        if parse_key(&meta, &mut args)? {
            return Ok(());
        }
        Err(meta.error(
            "expected `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `name = \"…\"`, \
             `path = \"…\"`, `cached`, `touches(..)`, `status = …`, `throttle(..)`, `sse`, \
             `file = \"…\"`, `body_limit = \"…\"`, `parts(..)` or `answers(..)`",
        ))
    })?;
    args.finish(attr.span())
}

/// The parts of a path (`lines/{line}/delays`): each a text, or a segment
/// by its name. An empty path has none. What is not a path is refused,
/// at `lit`.
pub fn path_parts(lit: &LitStr) -> Result<Vec<PathPart>> {
    let path = lit.value();
    let refused = |why: &str| {
        Error::new(
            lit.span(),
            format!(
                "`{path}` is not a path: {why}. A path is its parts joined by `/`, without a \
                 leading or a trailing one, a segment written `{{name}}` (`lines/{{line}}`)"
            ),
        )
    };
    if path.is_empty() {
        return Ok(Vec::new());
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        if part.is_empty() {
            return Err(refused("it has an empty part"));
        }
        match part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) {
            Some(name) => {
                if syn::parse_str::<Ident>(name).is_err() || name.starts_with('*') {
                    return Err(refused(&format!("`{{{name}}}` does not name a segment")));
                }
                if parts
                    .iter()
                    .any(|p| matches!(p, PathPart::Segment(n) if n == name))
                {
                    return Err(refused(&format!("it has the segment `{{{name}}}` twice")));
                }
                parts.push(PathPart::Segment(name.to_owned()));
            }
            None if part.contains(['{', '}']) => {
                return Err(refused(&format!(
                    "`{part}` is half a segment: a segment is a whole part, `{{name}}`"
                )));
            }
            None => parts.push(PathPart::Text(part.to_owned())),
        }
    }
    Ok(parts)
}

/// A part of a path.
#[derive(Debug, Clone, PartialEq)]
pub enum PathPart {
    /// A text, matched as it is: `lines`.
    Text(String),
    /// A segment, by its name: `{line}` is `line`.
    Segment(String),
}

/// The names of the segments of `parts`.
pub fn segments(parts: &[PathPart]) -> Vec<String> {
    parts
        .iter()
        .filter_map(|p| match p {
            PathPart::Segment(name) => Some(name.clone()),
            PathPart::Text(_) => None,
        })
        .collect()
}
