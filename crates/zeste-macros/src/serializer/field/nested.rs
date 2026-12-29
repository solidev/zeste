//! `#[nested(..)]`: a field sending another serializer's rows, those its
//! foreign key points to (`key = …`), those pointing to it (`many, by =
//! …`) or linked to it (`many, m2m = …`), with the selection inside and,
//! for a list, the filters, ordering and search a request may give it.
//!
//! Its keys are read into a [`NestedArgs`], then checked together into a
//! [`Kind::Nested`]: which source they say, and what only a list takes.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Attribute, Error, Expr, Ident, Path, Result, Token, Type};

use super::default_from;
use crate::serializer::args::{name_spans, names};
use crate::serializer::{Allow, Kind, Selection, Source};
use crate::util::inner;

/// Reads `#[nested(..)]` on the field `ident`, of type `Option<ty>`.
pub(super) fn parse(
    attr: &Attribute,
    ident: &Ident,
    ty: &Type,
    selection: &mut Selection,
) -> Result<Kind> {
    let mut args = NestedArgs::new(ident);
    attr.parse_nested_meta(|meta| {
        if selection.parse(&meta)? {
            Ok(())
        } else {
            args.key(&meta, ty)
        }
    })?;
    args.kind(attr)
}

/// The keys of `#[nested(..)]` as written, before they are checked together.
struct NestedArgs {
    many: bool,
    key: Option<Ident>,
    via: Option<(Path, Ident)>,
    by: Option<Expr>,
    hop: Option<Path>,
    /// `query = …`: the rows a list is read from.
    base: Option<Expr>,
    from: Ident,
    fields: Option<Vec<String>>,
    allow: Option<Allow>,
    named: Vec<(&'static str, String, Span)>,
    filters: Option<Type>,
    ordering: Option<Expr>,
    /// `search = function`.
    search_fn: Option<Expr>,
    /// `search(path, mode)`, repeated.
    searches: Vec<crate::sorting::Search>,
}

impl NestedArgs {
    /// No key read yet: the key read from the row is `id` by default.
    fn new(ident: &Ident) -> NestedArgs {
        NestedArgs {
            many: false,
            key: None,
            via: None,
            by: None,
            hop: None,
            base: None,
            from: default_from(ident),
            fields: None,
            allow: None,
            named: Vec::new(),
            filters: None,
            ordering: None,
            search_fn: None,
            searches: Vec::new(),
        }
    }

    /// One key that is not of the selection; `ty` is the field's type in
    /// its `Option`, whose model a bare name of `ordering(by(..))` is a
    /// column of.
    fn key(&mut self, meta: &ParseNestedMeta, ty: &Type) -> Result<()> {
        if meta.path.is_ident("many") {
            self.many = true;
        } else if meta.path.is_ident("key") {
            self.key = Some(meta.value()?.parse::<Ident>()?);
        } else if meta.path.is_ident("via") {
            let content;
            syn::parenthesized!(content in meta.input);
            let model: Path = content.parse()?;
            content.parse::<Token![,]>()?;
            self.via = Some((model, content.parse::<Ident>()?));
        } else if meta.path.is_ident("by") {
            self.by = Some(meta.value()?.parse::<Expr>()?);
        } else if meta.path.is_ident("m2m") {
            self.hop = Some(meta.value()?.parse::<Path>()?);
        } else if meta.path.is_ident("query") {
            self.base = Some(meta.value()?.parse::<Expr>()?);
        } else if meta.path.is_ident("from") {
            self.from = meta.value()?.parse()?;
        } else if meta.path.is_ident("fields") {
            self.named.extend(name_spans(meta, "fields")?);
            self.fields = Some(names(meta)?);
        } else if meta.path.is_ident("allow") {
            self.named.extend(name_spans(meta, "allow")?);
            self.allow = Some(Allow::parse(meta)?);
        } else if meta.path.is_ident("filters") {
            self.filters = Some(meta.value()?.parse::<Type>()?);
        } else if meta.path.is_ident("ordering") {
            self.ordering = Some(ordering(meta, ty)?);
        } else if meta.path.is_ident("search") {
            // `search(path, mode)`, repeated, as a resource's; or
            // `search = function`.
            if meta.input.peek(Token![=]) {
                self.search_fn = Some(meta.value()?.parse::<Expr>()?);
            } else {
                let content;
                syn::parenthesized!(content in meta.input);
                self.searches
                    .extend(content.parse::<crate::sorting::Searches>()?.0);
            }
        } else {
            return Err(meta.error(
                "unknown key: expected `key`, `via(..)`, `many`, `by`, `m2m`, `from`, \
                 `query`, `fields(..)`, `allow(..)`, `filters`, `ordering`, `search`, \
                 `name`, `mandatory`, `on_request`, `default_with`, `skip_null`, `implies(..)` or `readable(..)`",
            ));
        }
        Ok(())
    }

    /// The keys checked together: one source, and what only a list takes
    /// (`query`, `filters`, `ordering`, `search`) on a list.
    fn kind(self, attr: &Attribute) -> Result<Kind> {
        let source = match (self.many, self.key, self.by, self.hop) {
            (false, Some(key), None, None) => Source::One { key, via: self.via },
            (true, None, Some(by), None) if self.via.is_none() => Source::Many { by },
            (true, None, None, Some(hop)) if self.via.is_none() => Source::M2m { hop },
            _ => {
                return Err(Error::new(
                    attr.span(),
                    "a nested field is `key = <foreign key field>` (optionally with \
                     `via(Model, field)`), or `many` with `by = <path>` or `m2m = <hop>`",
                ));
            }
        };
        if self.base.is_some() && matches!(source, Source::One { .. }) {
            return Err(Error::new(
                attr.span(),
                "`query` is for `many` relations: the target of a foreign key is read \
                 whatever its scope",
            ));
        }
        let search = search(attr, self.search_fn, &self.searches)?;
        if matches!(source, Source::One { .. })
            && (self.filters.is_some() || self.ordering.is_some() || search.is_some())
        {
            return Err(Error::new(
                attr.span(),
                "`filters`, `ordering` and `search` are for `many` relations: a foreign \
                 key's target filtered out could not be told from no target",
            ));
        }
        Ok(Kind::Nested {
            source,
            query: self.base,
            from: self.from,
            fields: self.fields,
            allow: self.allow,
            named: self.named,
            filters: self.filters,
            ordering: self.ordering,
            search,
        })
    }
}

/// `ordering(by(..), default(..))`, as a resource's, into a function; or
/// `ordering = function` (a resource's, or one of `ctx`).
fn ordering(meta: &ParseNestedMeta, ty: &Type) -> Result<Expr> {
    Ok(match meta.input.peek(Token![=]) {
        true => meta.value()?.parse::<Expr>()?,
        false => {
            let spec = crate::sorting::OrderingSpec::parse(meta)?;
            let tokens = spec.tokens(&quote!(::zeste::api), &child_model(ty));
            syn::parse2(quote! {{
                fn ordering() -> ::zeste::api::Ordering { #tokens }
                ordering
            }})?
        }
    })
}

/// `search = function`, or the `search(..)` keys into a function; not both.
fn search(
    attr: &Attribute,
    function: Option<Expr>,
    searches: &[crate::sorting::Search],
) -> Result<Option<Expr>> {
    Ok(match (function, searches.is_empty()) {
        (Some(_), false) => {
            return Err(Error::new(
                attr.span(),
                "`search = function` or `search(..)`, not both",
            ));
        }
        (Some(function), true) => Some(function),
        (None, true) => None,
        (None, false) => {
            let fields = crate::sorting::search_tokens(&quote!(::zeste::api), searches)?;
            Some(syn::parse2(quote! {{
                fn search() -> ::std::vec::Vec<::zeste::api::SearchField> {
                    ::std::vec![#(#fields),*]
                }
                search
            }})?)
        }
    })
}

/// The model of a nested field's child serializer: what a bare name of its
/// `ordering(by(..))` is a column of.
fn child_model(ty: &Type) -> TokenStream {
    let child = inner(ty, "Vec").unwrap_or(ty);
    let child = inner(child, "Option").unwrap_or(child);
    quote!(<#child as ::zeste::api::Serializer>::Model)
}
