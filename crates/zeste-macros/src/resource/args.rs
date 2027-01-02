//! The keys of `#[resource(..)]`, read one by one into [`ResourceArgs`]
//! (`key`, and a function for each key that reads more than a value),
//! and `#[mode(..)]` with the field paths of its `hide(..)`.
//!
//! Without zeste's feature `nested-routes`, `nested(..)` and `flat` are
//! read and set aside: the resource is written, and the sentence of
//! `unfeatured` with it.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::parse::Parse;
use syn::spanned::Spanned;
use syn::{Error, Expr, Result, Token};

use super::nest::{parse_nest, unfeatured};
use super::{Mode, ResourceArgs, spanned_idents};

impl ResourceArgs {
    /// One key of `#[resource(..)]`; an unknown one is refused with the
    /// list of those it may be.
    pub(super) fn key(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        let key = |k: &str| meta.path.is_ident(k);
        if key("model") {
            self.model = Some(meta.value()?.parse()?);
        } else if key("path") {
            self.path = Some(meta.value()?.parse()?);
        } else if key("title") {
            self.title = Some(crate::view::title(meta)?);
        } else if key("one") {
            self.one = Some(crate::view::title(meta)?);
        } else if key("main") {
            self.main = true;
        } else if key("touches") {
            self.touches = Some(crate::actions::models(meta)?);
        } else if key("answers") {
            use crate::actions::answers::{Of, parse};
            self.answers = parse(meta, Of::Resource)?;
        } else if key("out") {
            self.out = Some(meta.value()?.parse()?);
        } else if key("filters") {
            self.filters = Some(meta.value()?.parse()?);
        } else if key("input") {
            self.input = Some(meta.value()?.parse()?);
        } else if key("delete") {
            self.delete(meta)?;
        } else if key("without") {
            let (names, spans) = spanned_idents(meta)?;
            self.without.extend(names.into_iter().zip(spans));
        } else if key("hooks") {
            self.hooks = true;
        } else if key("hooks_write") {
            let (names, spans) = spanned_idents(meta)?;
            self.hooks_write.extend(names.into_iter().zip(spans));
        } else if key("mode") {
            self.mode = Some(meta.value()?.parse()?);
        } else if key("query") {
            self.query = Some(meta.value()?.parse()?);
        } else if key("actions") {
            self.actions(meta)?;
        } else if key("similar") {
            self.similar = Some(super::similar::parse(meta)?);
        } else if key("semantic") {
            self.semantic = Some(super::similar::parse(meta)?);
        } else if self.paging(meta)? {
            // Read: a key of the list's pages.
        } else if key("throttle") {
            self.throttle = Some(crate::throttle::parse(meta)?);
        } else if key("body_limit") {
            self.body_limit = Some(crate::body_limit::parse(&meta.value()?.parse()?)?);
        } else if key("nested") {
            self.nested(meta)?;
        } else if key("flat") {
            self.flat(meta)?;
        } else if key("ignore_unknown_fields") {
            self.ignore_unknown_fields = true;
        } else if key("lookup") {
            self.lookup = Some(meta.value()?.parse()?);
        } else if key("behaviours") {
            self.behaviours.extend(types(meta)?);
        } else if key("exports") {
            self.exports.extend(types(meta)?);
        } else if key("parameters") {
            self.parameters.extend(types(meta)?);
        } else if key("options") {
            meta.parse_nested_meta(|option| {
                self.options.push(parse_option(&option)?);
                Ok(())
            })?;
        } else {
            return Err(meta.error(
                "unknown key: expected `model`, `path`, `out`, `filters`, `input`, \
                 `delete`, `without(..)`, `hooks`, `hooks_write(..)`, `mode`, `query`, `actions`, `actions(..)`, `page_size`, `max_page_size`, \
                 `pagination`, `max_rows`, `walk`, `count`, `throttle(..)`, `body_limit`, `nested(..)`, `flat`, \
                 `ignore_unknown_fields`, `lookup`, `options`, `behaviours`, `exports`, `parameters`, \
                 `similar(..)`, `semantic(..)`, `title`, `one`, `main`, `touches(..)` or `answers(..)`",
            ));
        }
        Ok(())
    }

    /// A key of the list's pages: `true` when `meta` is one, read.
    fn paging(&mut self, meta: &ParseNestedMeta) -> Result<bool> {
        let key = |name: &str| meta.path.is_ident(name);
        if key("page_size") {
            self.page_size = Some(meta.value()?.parse()?);
        } else if key("max_page_size") {
            self.max_page_size = Some(meta.value()?.parse()?);
        } else if key("max_rows") {
            self.max_rows = Some(meta.value()?.parse()?);
        } else if key("walk") {
            let lit: syn::LitStr = meta.value()?.parse()?;
            self.walk = Some((crate::walk::parse(&lit)?, lit.span()));
        } else if key("pagination") {
            self.pagination = Some(one_of(meta, "pagination", &PAGINATIONS)?);
        } else if key("count") {
            self.count = Some(one_of(meta, "count", &COUNTS)?);
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// `actions`, its anonymous block, or `actions(Scans, ..)`, its
    /// action sets: one or the other.
    fn actions(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        let sets = match meta.input.peek(syn::token::Paren) {
            true => Some(crate::actions::sets::parse(meta)?),
            false => None,
        };
        if self.actions || self.action_sets.is_some() {
            // Told beside the resource, written with its sets (the
            // blocks they name are then used): one error.
            self.actions_twice = Some(meta.error(
                "`actions` is given twice: a resource has its anonymous `#[actions]` block \
                 (`actions`) or its action sets (`actions(Scans, Options)`), not both; name the \
                 block, `#[actions(set = Name)]`, and list it",
            ));
        }
        if self.action_sets.is_some() {
            return Ok(());
        }
        match sets {
            Some(sets) => (self.actions, self.action_sets) = (false, Some(sets)),
            None => self.actions = true,
        }
        Ok(())
    }

    /// `delete`, or `delete(answer = T)`.
    fn delete(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        self.delete = true;
        if meta.input.peek(syn::token::Paren) {
            meta.parse_nested_meta(|inner| {
                if inner.path.is_ident("answer") {
                    self.delete_answer = Some(inner.value()?.parse()?);
                    Ok(())
                } else {
                    Err(inner.error("expected `answer = Type`: what a deletion answers"))
                }
            })?;
        }
        Ok(())
    }

    /// `nested(..)`: a form, or, without the feature, its tokens skipped.
    fn nested(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        if cfg!(feature = "nested-routes") {
            self.nested.push(parse_nest(meta)?);
        } else {
            let skipped;
            syn::parenthesized!(skipped in meta.input);
            skipped.parse::<TokenStream>()?;
            self.unfeatured
                .get_or_insert_with(|| unfeatured(meta.path.span()));
        }
        Ok(())
    }

    /// `flat = false`, kept with the feature only.
    fn flat(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        let flat: syn::LitBool = meta.value()?.parse()?;
        match cfg!(feature = "nested-routes") {
            true => self.flat = Some(flat),
            false => {
                self.unfeatured
                    .get_or_insert_with(|| unfeatured(meta.path.span()));
            }
        }
        Ok(())
    }
}

/// The values of `pagination = …`.
const PAGINATIONS: [&str; 4] = ["pages", "limit_offset", "cursor", "none"];
/// The values of `count = …`.
const COUNTS: [&str; 3] = ["exact", "estimate", "none"];

/// `key = value`, `value` one of `values`: refused at it otherwise.
fn one_of(meta: &ParseNestedMeta, key: &str, values: &[&str]) -> Result<syn::Ident> {
    let value: syn::Ident = meta.value()?.parse()?;
    if !values.contains(&value.to_string().as_str()) {
        let quoted: Vec<String> = values.iter().map(|v| format!("`{v}`")).collect();
        let (last, first) = quoted.split_last().expect("values");
        return Err(Error::new(
            value.span(),
            format!(
                "unknown {key} `{value}`: expected {} or {last}",
                first.join(", ")
            ),
        ));
    }
    Ok(value)
}

/// `(A, B<C>)`: types, not paths, for a behaviour may be generic
/// (`Images<LineImages>`), which nested meta does not read.
fn types(meta: &ParseNestedMeta) -> Result<impl Iterator<Item = syn::Type>> {
    let content;
    syn::parenthesized!(content in meta.input);
    let types = content.parse_terminated(syn::Type::parse, syn::Token![,])?;
    Ok(types.into_iter())
}

/// One of `options(name = value, flag)`: its name, and its value as an
/// `OptionValue`'s variant (`Int(3)`, a flag `Bool(true)`).
fn parse_option(option: &ParseNestedMeta) -> Result<(String, TokenStream)> {
    let name = option
        .path
        .get_ident()
        .ok_or_else(|| option.error("expected a name"))?
        .unraw()
        .to_string();
    let value = if option.input.peek(Token![=]) {
        match option.value()?.parse::<syn::Lit>()? {
            syn::Lit::Int(i) => quote!(Int(#i)),
            syn::Lit::Str(s) => quote!(Str(#s)),
            syn::Lit::Bool(b) => quote!(Bool(#b)),
            other => {
                return Err(Error::new(
                    other.span(),
                    "an option is an integer, a string or a boolean",
                ));
            }
        }
    } else {
        quote!(Bool(true))
    };
    Ok((name, value))
}

/// `#[mode(Mode::Variant, query = …, hide(..))]`: its value first.
pub(super) fn parse_mode(attr: &syn::Attribute) -> Result<Mode> {
    let (mut pattern, mut mode_query, mut hide) = (None, None, Vec::new());
    let mut hide_spans = Vec::new();
    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("query") {
            mode_query = Some(meta.value()?.parse::<Expr>()?);
        } else if meta.path.is_ident("hide") {
            (hide, hide_spans) = paths(&meta)?.into_iter().unzip();
        } else if pattern.is_none() {
            pattern = Some(meta.path.clone());
        } else {
            return Err(meta.error("unknown key: expected `query = …` or `hide(..)`"));
        }
        Ok(())
    })?;
    Ok(Mode {
        pattern: pattern.ok_or_else(|| {
            Error::new(
                attr.span(),
                "a mode starts with its value: #[mode(Mode::Read, …)]",
            )
        })?,
        query: mode_query,
        hide,
        hide_spans,
    })
}

/// Field names, or paths inside nested fields: `hide(sales, client_details.siret)`.
fn paths(meta: &syn::meta::ParseNestedMeta) -> Result<Vec<(String, proc_macro2::Span)>> {
    let content;
    syn::parenthesized!(content in meta.input);
    let mut out = Vec::new();
    while !content.is_empty() {
        let first = content.call(syn::Ident::parse_any)?;
        let (mut path, mut span) = (first.unraw().to_string(), first.span());
        while content.peek(syn::Token![.]) {
            content.parse::<syn::Token![.]>()?;
            let next = content.call(syn::Ident::parse_any)?;
            path.push('.');
            path.push_str(&next.unraw().to_string());
            // The whole path, where the compiler can join the names.
            span = span.join(next.span()).unwrap_or(span);
        }
        out.push((path, span));
        if content.is_empty() {
            break;
        }
        content.parse::<syn::Token![,]>()?;
    }
    Ok(out)
}
