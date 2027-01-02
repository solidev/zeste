//! What a resource and a nested field share: an ordering written
//! `ordering(by(a, b = expr), default("-a"), hidden(c = expr))` and searches
//! written `search(path, mode)`, parsed, checked, and turned into the
//! `Ordering` and the `SearchField`s of `zeste::api`.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{Error, Expr, Ident, LitStr, Result, Token};

/// The names an ordering takes, and its default.
#[derive(Default)]
pub struct OrderingSpec {
    /// A name, its expression (the model's column of that name without
    /// one), and whether only the default may use it (`hidden(..)`).
    pub fields: Vec<(Ident, Option<Expr>, bool)>,
    /// `default("-a", "b")`: the names a request without `ordering` sorts
    /// by, `-` for descending.
    pub default: Vec<LitStr>,
}

impl OrderingSpec {
    /// One key of the ordering: `by(..)`, `default(..)` or `hidden(..)`.
    pub fn parse_key(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        if meta.path.is_ident("by") {
            meta.parse_nested_meta(|item| {
                // `i18n(title)`: a translated name, in the request's language.
                if item.path.is_ident("i18n") {
                    crate::i18n::featured(item.path.span())?;
                    let content;
                    syn::parenthesized!(content in item.input);
                    let name: Ident = content.parse()?;
                    let expr = syn::parse_quote!(__zeste_i18n_order!(#name));
                    self.fields.push((name, Some(expr), false));
                    return Ok(());
                }
                let name = item
                    .path
                    .get_ident()
                    .ok_or_else(|| item.error("expected an ordering name"))?
                    .clone();
                let expr = match item.input.peek(Token![=]) {
                    true => Some(item.value()?.parse::<Expr>()?),
                    false => None,
                };
                self.fields.push((name, expr, false));
                Ok(())
            })
        } else if meta.path.is_ident("default") {
            let content;
            syn::parenthesized!(content in meta.input);
            self.default = content
                .parse_terminated(<LitStr as Parse>::parse, Token![,])?
                .into_iter()
                .collect();
            Ok(())
        } else if meta.path.is_ident("hidden") {
            // Names for the default only: `hidden(country__code = …)`.
            meta.parse_nested_meta(|item| {
                let name = item
                    .path
                    .get_ident()
                    .ok_or_else(|| item.error("expected an ordering name"))?
                    .clone();
                let expr = item.value()?.parse::<Expr>()?;
                self.fields.push((name, Some(expr), true));
                Ok(())
            })
        } else {
            Err(meta.error("unknown key: expected `by(..)`, `default(..)` or `hidden(..)`"))
        }
    }

    /// `ordering(by(..), default(..), hidden(..))`, its parentheses read.
    pub fn parse(meta: &ParseNestedMeta) -> Result<OrderingSpec> {
        let mut spec = OrderingSpec::default();
        meta.parse_nested_meta(|key| spec.parse_key(&key))?;
        spec.check()?;
        Ok(spec)
    }

    /// Each name of the default is one of `by(..)` or `hidden(..)`.
    pub fn check(&self) -> Result<()> {
        for term in &self.default {
            let value = term.value();
            let name = value.strip_prefix('-').unwrap_or(&value);
            if !self.fields.iter().any(|(field, _, _)| field == name) {
                let known: Vec<String> =
                    self.fields.iter().map(|(f, _, _)| f.to_string()).collect();
                return Err(Error::new(
                    term.span(),
                    format!(
                        "`{name}` is not an ordering name: the default orders by names of \
                         `by(..)` or `hidden(..)` ({})",
                        known.join(", ")
                    ),
                ));
            }
        }
        Ok(())
    }

    /// The `zeste::api::Ordering`, a bare name being `model`'s column.
    /// `ctx` is in scope for an ordering that depends on the request.
    pub fn tokens(&self, api: &TokenStream, model: &TokenStream) -> TokenStream {
        let fields = self.fields.iter().map(|(field, expr, hidden)| {
            let name = field.unraw().to_string();
            let expr = expr_of(field, expr.as_ref(), model);
            quote! {
                #api::OrderField {
                    name: #name,
                    item: ::std::sync::Arc::new(|ctx| {
                        let _ = ctx;
                        #api::ordering::IntoOrder::into_order(#expr)
                    }),
                    hidden: #hidden,
                }
            }
        });
        let default = &self.default;
        quote! {
            #api::Ordering {
                fields: ::std::vec![#(#fields),*],
                default: ::std::vec![#(#default),*],
            }
        }
    }
}

impl OrderingSpec {
    /// `Resource::cursor_held`: whether a cursor holds each name's column
    /// type, probed where the type is known (what `zeste check` says of a
    /// resource whose cursor is the application's default).
    pub fn held_tokens(&self, api: &TokenStream, model: &TokenStream) -> TokenStream {
        let probes = self.fields.iter().map(|(field, expr, _)| {
            let name = field.unraw().to_string();
            let expr = expr_of(field, expr.as_ref(), model);
            quote! {
                (#name, {
                    let expr = #expr;
                    (&&#api::ordering::probe::Probe(&expr)).held()
                })
            }
        });
        quote! {
            #[allow(unused_variables, clippy::all)]
            fn cursor_held(
                ctx: &#api::Ctx,
            ) -> ::std::vec::Vec<(&'static str, #api::ordering::probe::Held)> {
                #[allow(unused_imports)]
                use #api::ordering::probe::{Known as _, Unknown as _};
                ::std::vec![#(#probes),*]
            }
        }
    }

    /// For a cursor resource: each name's expression is one a cursor can
    /// follow (a column), checked where it is written.
    pub fn cursor_checks(&self, api: &TokenStream, model: &TokenStream) -> TokenStream {
        let checks = self.fields.iter().map(|(field, expr, _)| {
            let span = expr.as_ref().map_or(field.span(), Spanned::span);
            let expr = expr_of(field, expr.as_ref(), model);
            let expr = quote::quote_spanned!(span=> #api::ordering::follows_cursor(&(#expr)));
            quote!(#expr;)
        });
        quote! {
            const _: () = {
                #[allow(unused_variables, clippy::all)]
                fn __zeste_cursor_follows(ctx: &#api::Ctx) {
                    #(#checks)*
                }
            };
        }
    }
}

/// A name's expression: its own, the model's column of that name, or a
/// translated name's (`i18n(title)`: its first language and the master,
/// `ctx` in scope).
fn expr_of(field: &Ident, expr: Option<&Expr>, model: &TokenStream) -> TokenStream {
    match expr {
        Some(Expr::Macro(m)) if m.mac.path.is_ident("__zeste_i18n_order") => {
            let order = quote::format_ident!("__zeste_i18n_{}_order", field.unraw());
            quote!(<#model>::i18n().#order(&ctx.lang_order()))
        }
        Some(expr) => quote!(#expr),
        None => quote!(<#model>::#field()),
    }
}

/// `search(<path>, mode)`, or `search(tree(<key>, <tree column>), mode)`.
pub struct Search {
    /// The searched path (`Station::name()`), or the tree's column.
    pub expr: Expr,
    /// How it is searched (`exact`, `starts_with`, `full_text`…);
    /// `contains` without one.
    pub mode: Option<Ident>,
    /// `full_text("french")`, `stored("french")`: the text search
    /// configuration.
    pub config: Option<syn::LitStr>,
    /// `tree(Article::family_id(), Family::name())`: the row's key to the
    /// tree, and the tree model (`Family`, from the column's path).
    pub tree: Option<(Expr, syn::Path)>,
}

/// `i18n(Product::name())`: the translated field's column in each
/// language (`Product::name_fr()`, `Product::name_en()`…), from
/// `[workspace.metadata.zeste] languages`.
fn translated(input: ParseStream) -> Result<Vec<Expr>> {
    let keyword: Ident = input.parse()?;
    crate::i18n::featured(keyword.span())?;
    let content;
    syn::parenthesized!(content in input);
    let column: Expr = content.parse()?;
    let (codes, _) = crate::metadata::languages().map_err(|why| Error::new(column.span(), why))?;
    let named = |code: &str| -> Result<Expr> {
        let mut call = match &column {
            Expr::Call(call) if call.args.is_empty() => call.clone(),
            _ => {
                return Err(Error::new(
                    column.span(),
                    "expected a translated field: `i18n(Product::name())`",
                ));
            }
        };
        let Expr::Path(path) = &mut *call.func else {
            return Err(Error::new(
                column.span(),
                "expected a translated field: `i18n(Product::name())`",
            ));
        };
        let last = path
            .path
            .segments
            .last_mut()
            .ok_or_else(|| Error::new(column.span(), "expected `Model::field()`"))?;
        last.ident = quote::format_ident!("{}_{code}", last.ident, span = last.ident.span());
        Ok(Expr::Call(call))
    };
    codes.iter().map(|code| named(code)).collect()
}

/// `, mode` or `, mode("config")` after a search's column, if any.
#[allow(clippy::type_complexity)]
fn mode_and_config(input: ParseStream) -> Result<(Option<Ident>, Option<syn::LitStr>)> {
    let (mut mode, mut config) = (None, None);
    if input.peek(Token![,]) {
        input.parse::<Token![,]>()?;
        if !input.is_empty() {
            mode = Some(input.parse()?);
            // `full_text("french")`, `stored("french")`: the text
            // search configuration.
            if input.peek(syn::token::Paren) {
                let content;
                syn::parenthesized!(content in input);
                config = Some(content.parse()?);
            }
        }
    }
    Ok((mode, config))
}

/// A `search(..)`, its translated field (`i18n(..)`) one per language.
pub struct Searches(pub Vec<Search>);

impl Parse for Searches {
    fn parse(input: ParseStream) -> Result<Self> {
        let i18n = input.peek(Ident)
            && input.peek2(syn::token::Paren)
            && input.fork().parse::<Ident>()? == "i18n";
        if !i18n {
            return Ok(Searches(vec![input.parse()?]));
        }
        let columns = translated(input)?;
        let (mode, config) = mode_and_config(input)?;
        Ok(Searches(
            columns
                .into_iter()
                .map(|expr| Search {
                    expr,
                    mode: mode.clone(),
                    config: config.clone(),
                    tree: None,
                })
                .collect(),
        ))
    }
}

/// `Family::name()`: `Family`.
fn tree_model(column: &Expr) -> Result<syn::Path> {
    let Expr::Call(call) = column else {
        return Err(Error::new(
            column.span(),
            "expected the tree model's column: `Family::name()`",
        ));
    };
    let Expr::Path(path) = &*call.func else {
        return Err(Error::new(
            column.span(),
            "expected the tree model's column: `Family::name()`",
        ));
    };
    let mut model = path.path.clone();
    if model.segments.len() < 2 {
        return Err(Error::new(column.span(), "expected `Model::column()`"));
    }
    model.segments.pop();
    model.segments.pop_punct();
    Ok(model)
}

impl Parse for Search {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut tree = None;
        let expr = if input.peek(Ident)
            && input.peek2(syn::token::Paren)
            && input.fork().parse::<Ident>()? == "tree"
        {
            input.parse::<Ident>()?;
            let content;
            syn::parenthesized!(content in input);
            let key: Expr = content.parse()?;
            content.parse::<Token![,]>()?;
            let column: Expr = content.parse()?;
            tree = Some((key, tree_model(&column)?));
            column
        } else {
            input.parse()?
        };
        let (mode, config) = mode_and_config(input)?;
        Ok(Search {
            expr,
            mode,
            config,
            tree,
        })
    }
}

/// The `zeste::api::SearchField` of each search.
pub fn search_tokens(api: &TokenStream, searches: &[Search]) -> Result<Vec<TokenStream>> {
    searches
        .iter()
        .map(|field| {
            let expr = &field.expr;
            let name = field.mode.as_ref().map(|m| m.to_string());
            let configured = matches!(name.as_deref(), Some("full_text" | "unaccent_full_text" | "stored"));
            if let Some(config) = &field.config
                && !configured
            {
                return Err(Error::new(
                    config.span(),
                    "a text search configuration is for `full_text`, `unaccent_full_text` and `stored`",
                ));
            }
            let config = match &field.config {
                Some(config) => quote!(::core::option::Option::Some(#config)),
                None => quote!(::core::option::Option::None),
            };
            let mode = match name.as_deref() {
                None | Some("contains") => quote!(Contains),
                Some("starts_with") => quote!(StartsWith),
                Some("exact") => quote!(Exact),
                Some("unaccent") => quote!(UnaccentContains),
                Some("full_text") => quote!(FullText(#config)),
                Some("regex") => quote!(Regex),
                Some("unaccent_full_text") => quote!(UnaccentFullText(#config)),
                Some("stored") => quote!(Stored(#config)),
                Some(other) => {
                    return Err(Error::new(
                        field.mode.span(),
                        format!(
                            "unknown search mode `{other}`: expected contains, starts_with, \
                             exact, unaccent, full_text, regex, unaccent_full_text or stored"
                        ),
                    ));
                }
            };
            let tree = match &field.tree {
                Some((key, model)) => quote! {
                    ::core::option::Option::Some(|cond: ::zeste::query::Cond| {
                        (#key).in_sub(#model::subtree_where(cond))
                    })
                },
                None => quote!(::core::option::Option::None),
            };
            // A stored mode reads a `tsvector` column: checked here.
            let stored = (name.as_deref() == Some("stored")).then(|| {
                quote!(::zeste::query::text_search::stored_column(&(#expr));)
            });
            // The other modes read a text: checked here too.
            let read = match &stored {
                Some(_) => quote!(::zeste::query::Typed::new((#expr).expr().into_expr())),
                None => quote_spanned!(expr.span()=> ::zeste::query::text_search::searched((#expr).expr())),
            };
            Ok(quote!(#api::SearchField { expr: ::std::sync::Arc::new(|| { #stored #read }), mode: #api::Match::#mode, tree: #tree }))
        })
        .collect()
}
