//! The serializer's attributes but a field's kind: `#[serializer(..)]` on
//! the struct ([`SerializerArgs`]), with its `alias(..)` and `prefix(..)`;
//! the keys every field takes about its selection (`name`, `mandatory`,
//! `on_request`, `readable(..)`…, a [`Selection`]); the lists a nested
//! field takes (`fields(..)`, `allow(..)`).
//!
//! Read by `def.rs` (the struct's attribute) and `field.rs` (a field's).

use proc_macro2::Span;
use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Ident, Result, Token};

use super::{AliasDef, Allow, Readable, Selection, SerializerArgs};

impl SerializerArgs {
    /// Reads every `#[serializer(..)]` on the struct.
    pub(super) fn parse(attrs: &[syn::Attribute]) -> Result<SerializerArgs> {
        let mut args = SerializerArgs::default();
        for attr in attrs.iter().filter(|a| a.path().is_ident("serializer")) {
            attr.parse_nested_meta(|meta| args.key(&meta))?;
        }
        Ok(args)
    }

    /// One key of `#[serializer(..)]`.
    fn key(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        if meta.path.is_ident("model") {
            self.model = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("alias") {
            self.aliases.extend(alias_defs(meta, false)?);
        } else if meta.path.is_ident("prefix") {
            self.aliases.extend(alias_defs(meta, true)?);
        } else if meta.path.is_ident("skip_nulls") {
            self.skip_nulls = true;
        } else if meta.path.is_ident("parameters") {
            let content;
            syn::parenthesized!(content in meta.input);
            let types = content
                .parse_terminated(<syn::Type as syn::parse::Parse>::parse, syn::Token![,])?;
            self.parameters.extend(types);
        } else {
            return Err(meta.error(
                "unknown key: expected `model`, `alias(..)`, `prefix(..)`, `skip_nulls` or \
                 `parameters(..)`",
            ));
        }
        Ok(())
    }
}

impl Readable {
    pub(super) fn parse(meta: &ParseNestedMeta) -> Result<Readable> {
        let mut out = Readable::default();
        meta.parse_nested_meta(|item| {
            if item.path.is_ident("staff") {
                out.staff = true;
            } else if item.path.is_ident("superuser") {
                out.superuser = true;
            } else if item.path.is_ident("authenticated") {
                out.authenticated = true;
            } else if item.path.is_ident("group") {
                // `group("drivers_*", "managers")`, as in a rule.
                if item.input.peek(Token![=]) {
                    return Err(
                        item.error("`group = \"…\"` is now `group(\"…\", …)`, as in a rule")
                    );
                }
                let content;
                syn::parenthesized!(content in item.input);
                // Slugs as text, or as constants of the application.
                out.groups.extend(
                    content.parse_terminated(<syn::Expr as syn::parse::Parse>::parse, Token![,])?,
                );
            } else if item.path.is_ident("with") {
                out.with.push(item.value()?.parse()?);
            } else {
                return Err(item.error(
                    "expected `staff`, `superuser`, `authenticated`, `group(\"…\", …)` or \
                     `with = function`",
                ));
            }
            Ok(())
        })?;
        Ok(out)
    }
}

impl Allow {
    pub(super) fn parse(meta: &ParseNestedMeta) -> Result<Allow> {
        let content;
        syn::parenthesized!(content in meta.input);
        if content.peek(Token![*]) {
            content.parse::<Token![*]>()?;
            return Ok(Allow::All);
        }
        let names = content.parse_terminated(Ident::parse_any, Token![,])?;
        Ok(Allow::Names(
            names.iter().map(|n| n.unraw().to_string()).collect(),
        ))
    }
}

/// `alias(a = x, b = (x, y))`, or the same in `prefix(..)`.
fn alias_defs(meta: &ParseNestedMeta, prefix: bool) -> Result<Vec<AliasDef>> {
    let mut out = Vec::new();
    meta.parse_nested_meta(|item| {
        let name = item
            .path
            .get_ident()
            .ok_or_else(|| item.error("expected a name"))?
            .clone();
        let value = item.value()?;
        let brings = if value.peek(syn::token::Paren) {
            let content;
            syn::parenthesized!(content in value);
            content
                .parse_terminated(Ident::parse_any, Token![,])?
                .into_iter()
                .collect()
        } else {
            vec![Ident::parse_any(value)?]
        };
        if brings.is_empty() {
            return Err(item.error("an alias brings at least one field"));
        }
        out.push(AliasDef {
            name,
            prefix,
            brings,
        });
        Ok(())
    })?;
    Ok(out)
}

/// The names a `key(a, b)` is about to give, and where each is written,
/// without reading them: for an error at the name.
pub(super) fn name_spans(
    meta: &ParseNestedMeta,
    key: &'static str,
) -> Result<Vec<(&'static str, String, Span)>> {
    let fork = meta.input.fork();
    let content;
    syn::parenthesized!(content in fork);
    let mut out = Vec::new();
    while !content.is_empty() {
        if content.peek(Token![*]) {
            content.parse::<Token![*]>()?;
        } else {
            let name = Ident::parse_any(&content)?;
            out.push((key, name.unraw().to_string(), name.span()));
        }
        if !content.is_empty() {
            content.parse::<Token![,]>()?;
        }
    }
    Ok(out)
}

/// A list of field names, written as identifiers or strings.
pub(super) fn names(meta: &ParseNestedMeta) -> Result<Vec<String>> {
    let mut out = Vec::new();
    meta.parse_nested_meta(|item| {
        let ident = item
            .path
            .get_ident()
            .ok_or_else(|| item.error("expected a field name"))?;
        out.push(ident.unraw().to_string());
        Ok(())
    })?;
    Ok(out)
}

impl Selection {
    /// Reads a key if it is one of the selection keys.
    pub(super) fn parse(&mut self, meta: &ParseNestedMeta) -> Result<bool> {
        if meta.path.is_ident("name") {
            self.name = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("description") {
            self.description = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("format") {
            self.format = Some(crate::limits::Format::parse(meta)?);
        } else if meta.path.is_ident("mandatory") {
            self.mandatory = true;
        } else if meta.path.is_ident("on_request") {
            self.on_request = true;
        } else if meta.path.is_ident("default_with") {
            self.default_with = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("skip_null") {
            self.skip_null = Some(meta.path.span());
        } else if meta.path.is_ident("implies") {
            self.implies = names(meta)?;
        } else if meta.path.is_ident("readable") {
            self.readable = Some(Readable::parse(meta)?);
        } else {
            return Ok(false);
        }
        Ok(true)
    }
}
