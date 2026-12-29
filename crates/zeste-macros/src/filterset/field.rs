//! One field into a [`Filter`]: its `#[filter(..)]`, read a key at a time
//! (`FilterAttrs`), then held to what a filter can be, in this order: a
//! name the cache keeps (`no_cache`), `filters` or `ctx` without a
//! method, neither or both of `path` and `method`, a lookup that is no
//! comparison, a tree walk's direction and options.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Attribute, Error, Expr, Ident, LitStr, Path, Result, Type};

use super::{Filter, Target};
use crate::util::inner;

/// The options `under(..)` takes.
const UNDER: &[&str] = &["max_down", "down_to_level", "at_level", "include_self"];
/// The options `above(..)` takes.
const ABOVE: &[&str] = &["max_up", "up_to_level", "at_level", "include_self"];

impl Filter {
    /// Reads one field: every field is a filter, an `Option`.
    pub(super) fn parse(field: &syn::Field) -> Result<Self> {
        let ident = field.ident.clone().expect("named field");
        let Some(attr) = field.attrs.iter().find(|a| a.path().is_ident("filter")) else {
            return Err(Error::new(
                ident.span(),
                "every field of a FilterSet is a filter: add #[filter(path = …)] or \
                 #[filter(method = …)]",
            ));
        };
        let Some(value) = inner(&field.ty, "Option") else {
            return Err(Error::new(
                field.ty.span(),
                "a filter field is an Option: None when the request does not use the filter",
            ));
        };
        let mut attrs = FilterAttrs {
            path: None,
            lookup: None,
            tree: None,
            method: None,
            filters: false,
            ctx: false,
            names: vec![LitStr::new(&ident.unraw().to_string(), ident.span())],
            description: crate::util::doc(&field.attrs),
        };
        attr.parse_nested_meta(|meta| attrs.key(&meta))?;
        attrs.check(attr)?;
        // Without a doc comment, a filter on a path says what it keeps.
        if attrs.description.is_none()
            && attrs.tree.is_none()
            && let Some(path) = &attrs.path
        {
            attrs.description = described(path, attrs.lookup.as_ref(), value);
        }
        let names = std::mem::take(&mut attrs.names);
        let description = attrs.description.take();
        Ok(Filter {
            target: attrs.target(attr, value)?,
            ident,
            value: value.clone(),
            names,
            description,
        })
    }
}

/// What a field's `#[filter(..)]` says, as it is read.
struct FilterAttrs {
    path: Option<Expr>,
    lookup: Option<Ident>,
    /// `lookup = under(Model, option = value, …)`: the model and options.
    tree: Option<(Path, Vec<(Ident, Expr)>)>,
    method: Option<Path>,
    /// `filters`: the method also takes the filterset.
    filters: bool,
    /// `ctx`: the method also takes the request.
    ctx: bool,
    names: Vec<LitStr>,
    description: Option<String>,
}

impl FilterAttrs {
    /// One key of `#[filter(..)]`.
    fn key(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        if meta.path.is_ident("path") {
            self.path = Some(meta.value()?.parse::<Expr>()?);
        } else if meta.path.is_ident("lookup") {
            // `in` is a keyword: any identifier is accepted here.
            let value = meta.value()?;
            let name = value.call(Ident::parse_any)?;
            // `under(Model, option = value, …)`, `above(…)`.
            if value.peek(syn::token::Paren) {
                let content;
                syn::parenthesized!(content in value);
                let model: Path = content.parse()?;
                let mut options = Vec::new();
                while content.parse::<Option<syn::Token![,]>>()?.is_some() {
                    if content.is_empty() {
                        break;
                    }
                    let key: Ident = content.parse()?;
                    content.parse::<syn::Token![=]>()?;
                    options.push((key, content.parse::<Expr>()?));
                }
                self.tree = Some((model, options));
            }
            self.lookup = Some(name);
        } else if meta.path.is_ident("method") {
            self.method = Some(meta.value()?.parse::<Path>()?);
        } else if meta.path.is_ident("filters") {
            self.filters = true;
        } else if meta.path.is_ident("params") {
            return Err(meta.error(
                "`params` is gone: a filter reads no parameter by name. `filters` gives \
                 the method the whole filterset, read (`&Self`): the other filters' values",
            ));
        } else if meta.path.is_ident("ctx") {
            self.ctx = true;
        } else if meta.path.is_ident("name") {
            self.names[0] = meta.value()?.parse()?;
        } else if meta.path.is_ident("param") {
            return Err(meta.error("`param = \"…\"` is now `name = \"…\"`, as everywhere else"));
        } else if meta.path.is_ident("alias") {
            self.names.push(meta.value()?.parse()?);
        } else if meta.path.is_ident("description") {
            self.description = Some(meta.value()?.parse::<LitStr>()?.value());
        } else {
            return Err(meta.error(
                "unknown key: expected `path`, `lookup`, `method`, `filters`, `ctx`, \
                 `name`, `alias` or `description`",
            ));
        }
        Ok(())
    }

    /// The cache's names, and what goes with `method` only.
    fn check(&self, attr: &Attribute) -> Result<()> {
        // The cache's: `?no_cache=1` asks for a fresh answer, never filters.
        for name in &self.names {
            if matches!(name.value().as_str(), "no_cache" | "nocache") {
                return Err(Error::new(
                    name.span(),
                    "`no_cache` and `nocache` are the cache's (a fresh answer): \
                     give the filter another name",
                ));
            }
        }
        if self.filters && self.method.is_none() {
            return Err(Error::new(
                attr.span(),
                "`filters` goes with `method`: the function then also takes the filterset \
                 (`&Self`)",
            ));
        }
        if self.ctx && self.method.is_none() {
            return Err(Error::new(
                attr.span(),
                "`ctx` goes with `method`: the function then also takes the request \
                 (`&Ctx`: the user, the action)",
            ));
        }
        Ok(())
    }

    /// What the filter does: a path or a method, not both; a lookup goes
    /// with a path.
    fn target(self, attr: &Attribute, value: &Type) -> Result<Target> {
        match (self.path, self.method) {
            (Some(path), None) => match self.tree {
                Some((model, options)) => tree(attr, path, self.lookup, model, options),
                None => {
                    let plain = self.lookup.is_none();
                    let lookup = self
                        .lookup
                        .map(|l| l.unraw().to_string())
                        .unwrap_or_else(|| {
                            if inner(value, "Vec").is_some() {
                                "in"
                            } else {
                                "eq"
                            }
                            .to_owned()
                        });
                    let call = comparison(&lookup).ok_or_else(|| {
                        Error::new(
                            attr.span(),
                            format!(
                                "unknown lookup `{lookup}`: expected eq, ne, lt, le, gt, ge, in, \
                                 contains, overlap, startswith, endswith, iexact, icontains, \
                                 istartswith, iendswith, under(Model, ..) or above(Model, ..)"
                            ),
                        )
                    })?;
                    Ok(Target::Compare { path, call, plain })
                }
            },
            (None, Some(method)) if self.lookup.is_none() => Ok(Target::Method {
                method,
                filters: self.filters,
                ctx: self.ctx,
            }),
            (None, Some(_)) => Err(Error::new(
                attr.span(),
                "`lookup` goes with `path`, not `method`",
            )),
            _ => Err(Error::new(
                attr.span(),
                "a filter has either `path = …` or `method = …`",
            )),
        }
    }
}

/// `lookup = under(Model, ..)` or `above(Model, ..)`: the walk, each
/// option one the direction takes.
fn tree(
    attr: &Attribute,
    path: Expr,
    lookup: Option<Ident>,
    model: Path,
    options: Vec<(Ident, Expr)>,
) -> Result<Target> {
    let direction = lookup.as_ref().map(|l| l.to_string()).unwrap_or_default();
    let (walk, allowed) = match direction.as_str() {
        "under" => (quote!(subtree), UNDER),
        "above" => (quote!(ancestry), ABOVE),
        other => {
            return Err(Error::new(
                attr.span(),
                format!(
                    "`{other}(..)`: a lookup on a tree is `under(Model, ..)` or `above(Model, ..)`"
                ),
            ));
        }
    };
    let options = options
        .iter()
        .map(|(key, value)| {
            if !allowed.contains(&key.to_string().as_str()) {
                return Err(Error::new(
                    key.span(),
                    format!("`{direction}` takes {}", allowed.join(", ")),
                ));
            }
            Ok(quote!(.#key(#value)))
        })
        .collect::<Result<_>>()?;
    Ok(Target::Tree {
        path,
        model,
        walk,
        options,
    })
}

/// A lookup's method on a path (`in` is `in_`, `overlap` is `overlaps`).
fn comparison(lookup: &str) -> Option<TokenStream> {
    Some(match lookup {
        "eq" => quote!(eq),
        "ne" => quote!(ne),
        "lt" => quote!(lt),
        "le" => quote!(le),
        "gt" => quote!(gt),
        "ge" => quote!(ge),
        "in" => quote!(in_),
        "contains" => quote!(contains),
        "overlap" | "overlaps" => quote!(overlaps),
        // Django's text lookups, as it writes them (`contains` on a text is
        // `LIKE`, on an array "holds every one": the path's type chooses).
        "startswith" => quote!(startswith),
        "endswith" => quote!(endswith),
        "iexact" => quote!(iexact),
        "icontains" => quote!(icontains),
        "istartswith" => quote!(istartswith),
        "iendswith" => quote!(iendswith),
        _ => return None,
    })
}

/// What a filter on a path keeps, said from its path and lookup ("The
/// objects whose `region.code` is one of these values."); `None` for a
/// lookup it cannot say.
fn described(path: &Expr, lookup: Option<&Ident>, value: &Type) -> Option<String> {
    let text = quote!(#path).to_string().replace(' ', "");
    let column = text
        .split("::")
        .skip(1)
        .collect::<Vec<_>>()
        .join("::")
        .replace("()", "")
        .replace("::", ".");
    let lookup = lookup.map(|l| l.unraw().to_string()).unwrap_or_else(|| {
        match inner(value, "Vec") {
            Some(_) => "in",
            None => "eq",
        }
        .to_owned()
    });
    let what = match lookup.as_str() {
        "eq" => "is this value",
        "ne" => "is not this value",
        "lt" => "is below this value",
        "le" => "is at most this value",
        "gt" => "is above this value",
        "ge" => "is at least this value",
        "in" => "is one of these values",
        "contains" if inner(value, "Vec").is_some() => "holds every one of these values",
        "contains" => "contains this text",
        "startswith" => "starts with this text",
        "endswith" => "ends with this text",
        "overlap" => "holds at least one of these values",
        "iexact" => "is this text, whatever the case",
        "icontains" => "contains this text, whatever the case",
        "istartswith" => "starts with this text, whatever the case",
        "iendswith" => "ends with this text, whatever the case",
        _ => "",
    };
    (!column.is_empty() && !what.is_empty())
        .then(|| format!("The objects whose `{column}` {what}."))
}
