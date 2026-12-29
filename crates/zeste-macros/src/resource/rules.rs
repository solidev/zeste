//! `#[rule(..)]`: who may call a resource or a view, which of its
//! actions, in which mode. Read here for both derives (`view.rs` reuses
//! `Rule` and `parse_rule`), with `spanned_idents`, the names of a list
//! and where each is written.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::parse::Parse;
use syn::spanned::Spanned;
use syn::{Error, Expr, Result, Token};

/// `#[rule(who, actions(..), mode = ..)]`.
pub(crate) struct Rule {
    /// Who it lets in, as a `Who`: `Who::Staff`, `Who::Group(&[…])`.
    pub(crate) who: TokenStream,
    /// `actions(list, retrieve, publish)`: the actions it gives; all of
    /// them when not said.
    pub(crate) actions: Option<Vec<String>>,
    /// Where each of `actions` is written: the compile error of a name no
    /// action has points there.
    pub(crate) spans: Vec<proc_macro2::Span>,
    /// `mode = …`: the mode a request it lets in is served in.
    pub(crate) mode: Option<Expr>,
    /// Where the rule is written.
    pub(crate) span: proc_macro2::Span,
}

/// `#[rule(who, actions(..), mode = ..)]`: a resource's, a view's.
pub(crate) fn parse_rule(attr: &syn::Attribute) -> Result<Rule> {
    let mut rule = Rule::new(attr.span());
    attr.parse_nested_meta(|meta| rule.key(&meta))?;
    rule.finish()
}

impl Rule {
    /// A rule being read, written at `span`: it says nothing yet.
    pub(crate) fn new(span: proc_macro2::Span) -> Rule {
        Rule {
            who: TokenStream::new(),
            actions: None,
            spans: Vec::new(),
            mode: None,
            span,
        }
    }

    /// One key of the rule: who it lets in, its actions, its mode.
    pub(crate) fn key(&mut self, meta: &syn::meta::ParseNestedMeta) -> Result<()> {
        let api = quote!(::zeste::api);
        let key = |k: &str| meta.path.is_ident(k);
        let who = if key("anyone") {
            quote!(#api::Who::Anyone)
        } else if key("authenticated") {
            quote!(#api::Who::Authenticated)
        } else if key("staff") {
            quote!(#api::Who::Staff)
        } else if key("superuser") {
            quote!(#api::Who::Superuser)
        } else if key("group") {
            // Slugs as text, or as constants of the application.
            let content;
            syn::parenthesized!(content in meta.input);
            let patterns = content.parse_terminated(<Expr as Parse>::parse, Token![,])?;
            let patterns = patterns.iter();
            quote!(#api::Who::Group(&[#(#patterns),*]))
        } else if key("actions") {
            let (names, spans) = spanned_idents(meta)?;
            self.actions = Some(names);
            self.spans = spans;
            return Ok(());
        } else if key("mode") {
            self.mode = Some(meta.value()?.parse()?);
            return Ok(());
        } else {
            return Err(meta.error(
                "unknown key: expected `anyone`, `authenticated`, `staff`, \
                 `superuser`, `group(\"…\")`, `actions(..)` or `mode = …`",
            ));
        };
        if !self.who.is_empty() {
            return Err(meta.error("a rule names one kind of user"));
        }
        self.who = who;
        Ok(())
    }

    /// The rule, once it says who it lets in.
    pub(crate) fn finish(self) -> Result<Rule> {
        if self.who.is_empty() {
            return Err(Error::new(self.span, "a rule says who it applies to"));
        }
        Ok(self)
    }
}

/// Names, and where each is written.
pub(crate) fn spanned_idents(
    meta: &syn::meta::ParseNestedMeta,
) -> Result<(Vec<String>, Vec<proc_macro2::Span>)> {
    let (mut names, mut spans) = (Vec::new(), Vec::new());
    meta.parse_nested_meta(|item| {
        let ident = item
            .path
            .get_ident()
            .ok_or_else(|| item.error("expected a name"))?;
        names.push(ident.unraw().to_string());
        spans.push(ident.span());
        Ok(())
    })?;
    Ok((names, spans))
}
