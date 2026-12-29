//! The attribute's arguments (`#[zeste::serializer(..)]`,
//! `#[zeste::input(..)]`) into a [`Spec`]: the keys about the columns, read
//! here; the derive's own keys (`alias(..)`, `validate`…) kept to be
//! written in its `#[serializer(..)]` or `#[input(..)]`.

use proc_macro2::{Span, TokenStream};
use quote::ToTokens;
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Error, Expr, Ident, Meta, Path, Result, Token};

/// Which columns the attribute generates.
pub(super) enum Columns {
    /// No `fields`: only the fields written, overrides typed by the model.
    Written,
    /// `fields = all`.
    All,
    /// `fields(a, b)`.
    List(Vec<Ident>),
}

/// The attribute's arguments.
pub(super) struct Spec {
    pub(super) model: Path,
    pub(super) columns: Columns,
    pub(super) exclude: Vec<Ident>,
    /// `keys = columns`: keys sent and read under the column's name.
    pub(super) keys_as_columns: bool,
    /// `mandatory(..)` (a serializer's).
    pub(super) mandatory: Vec<Ident>,
    /// `times = local` (a serializer's): where it is written.
    pub(super) times: Option<Span>,
    /// `fk = false` (an input's): its key fields are not checked.
    pub(super) fk_off: bool,
    /// `i18n = one` (a serializer's): each translated field once, in the
    /// request's languages.
    pub(super) i18n_one: bool,
    /// The derive's own keys, in order.
    pub(super) rest: Vec<Meta>,
}

/// The model path an attribute names, for the call of its macro.
pub(super) fn model_of(args: &TokenStream) -> Result<Path> {
    let metas = metas(args.clone())?;
    metas
        .iter()
        .find_map(|meta| match meta {
            Meta::NameValue(nv) if nv.path.is_ident("model") => Some(expr_path(&nv.value)),
            _ => None,
        })
        .unwrap_or_else(|| Err(Error::new(Span::call_site(), "missing `model = …`")))
}

/// The arguments as `Meta`s.
fn metas(args: TokenStream) -> Result<Punctuated<Meta, Token![,]>> {
    syn::parse::Parser::parse2(Punctuated::parse_terminated, args)
}

/// A path written as a value (`model = Brand`, `fields = all`).
fn expr_path(expr: &Expr) -> Result<Path> {
    match expr {
        Expr::Path(p) if p.qself.is_none() => Ok(p.path.clone()),
        _ => Err(Error::new(expr.span(), "expected a name")),
    }
}

impl Spec {
    /// Reads the arguments; `own` are the keys of the target this reads
    /// (`mandatory`, `times`), `passed` the derive's, both for the
    /// sentence of an unknown key.
    pub(super) fn parse(args: TokenStream, own: &[&str], passed: &[&str]) -> Result<Spec> {
        let mut spec = Spec {
            model: model_of(&args)?,
            columns: Columns::Written,
            exclude: Vec::new(),
            keys_as_columns: false,
            mandatory: Vec::new(),
            times: None,
            fk_off: false,
            i18n_one: false,
            rest: Vec::new(),
        };
        let mut fields_seen = None;
        for meta in metas(args)? {
            let key = meta
                .path()
                .get_ident()
                .map(Ident::to_string)
                .unwrap_or_default();
            match key.as_str() {
                "model" => {}
                "fields" => {
                    if fields_seen.replace(meta.path().span()).is_some() {
                        return Err(Error::new(
                            meta.path().span(),
                            "`fields` is said twice: `fields = all`, or `fields(..)`",
                        ));
                    }
                    spec.columns = columns(&meta)?;
                }
                "exclude" => spec.exclude.extend(names(&meta)?),
                "keys" => spec.keys_as_columns = value_is(&meta, "columns", "`keys = columns`")?,
                "mandatory" if own.contains(&"mandatory") => spec.mandatory.extend(names(&meta)?),
                "times" if own.contains(&"times") => {
                    value_is(&meta, "local", "`times = local`")?;
                    spec.times = Some(meta.path().span());
                }
                "fk" if own.contains(&"fk") => spec.fk_off = is_false(&meta)?,
                "i18n" if own.contains(&"i18n") => {
                    crate::i18n::featured(meta.path().span())?;
                    spec.i18n_one = value_is(&meta, "one", "`i18n = one`")?;
                }
                _ if passed.contains(&key.as_str()) => spec.rest.push(meta),
                _ => return Err(unknown(&meta, own, passed)),
            }
        }
        if !spec.exclude.is_empty() && !matches!(spec.columns, Columns::All) {
            return Err(Error::new(
                spec.exclude[0].span(),
                "`exclude(..)` goes with `fields = all`",
            ));
        }
        Ok(spec)
    }
}

/// `fields = all` or `fields(a, b)`.
fn columns(meta: &Meta) -> Result<Columns> {
    match meta {
        Meta::List(_) => Ok(Columns::List(names(meta)?)),
        _ => {
            value_is(meta, "all", "`fields = all` or `fields(a, b)`")?;
            Ok(Columns::All)
        }
    }
}

/// `key = value`, `value` the only word it takes.
fn value_is(meta: &Meta, value: &str, expected: &str) -> Result<bool> {
    match meta {
        Meta::NameValue(nv) if expr_path(&nv.value).is_ok_and(|p| p.is_ident(value)) => Ok(true),
        _ => Err(Error::new(meta.span(), format!("expected {expected}"))),
    }
}

/// `key = false`, the only value it takes.
fn is_false(meta: &Meta) -> Result<bool> {
    match meta {
        Meta::NameValue(syn::MetaNameValue {
            value:
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(b),
                    ..
                }),
            ..
        }) if !b.value => Ok(true),
        _ => Err(Error::new(
            meta.span(),
            "expected `fk = false`: the input's keys are not checked (a field says `fk` to \
             check its own)",
        )),
    }
}

/// The names of `key(a, b)`, raw identifiers taken (`type`).
fn names(meta: &Meta) -> Result<Vec<Ident>> {
    let list = meta.require_list()?;
    let names = list.parse_args_with(|input: syn::parse::ParseStream| {
        Punctuated::<Ident, Token![,]>::parse_terminated_with(input, Ident::parse_any)
    })?;
    Ok(names.into_iter().collect())
}

/// An unknown key: the sentence lists those the attribute takes.
fn unknown(meta: &Meta, own: &[&str], passed: &[&str]) -> Error {
    let mut keys = vec!["`model`", "`fields`", "`exclude(..)`", "`keys`"];
    let quoted: Vec<String> = own.iter().chain(passed).map(|k| format!("`{k}`")).collect();
    keys.extend(quoted.iter().map(String::as_str));
    let (last, first) = keys.split_last().expect("keys");
    Error::new(
        meta.path().span(),
        format!("unknown key: expected {} or {last}", first.join(", ")),
    )
}

impl Spec {
    /// The derive's keys, for its attribute: `model = …` first.
    pub(super) fn derive_args(&self) -> TokenStream {
        let model = &self.model;
        let mut out = quote::quote!(model = #model);
        for meta in &self.rest {
            out.extend(quote::quote!(,));
            meta.to_tokens(&mut out);
        }
        out
    }
}
