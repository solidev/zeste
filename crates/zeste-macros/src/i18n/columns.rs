//! Each `#[i18n]` field written as its languages' columns: a text's (the
//! master's of the declared type, the others `Option<String>`), or a
//! stored full-text vector's, each generated in its language's
//! configuration from its language's columns. A model's index on a
//! translated field is one per language.

use proc_macro2::{Literal, TokenStream, TokenTree};
use quote::{ToTokens, format_ident, quote};
use syn::spanned::Spanned;
use syn::{Error, Fields, Ident, ItemStruct, Result};

use super::Translated;

/// The struct's translated fields replaced by their columns, its indexes
/// on them by one per language; the translated fields, in order.
pub fn rewrite(
    item: &mut ItemStruct,
    codes: &[String],
    configs: &[String],
) -> Result<Vec<Translated>> {
    let Fields::Named(named) = &mut item.fields else {
        return Err(Error::new(item.span(), "a model has named fields"));
    };
    let translated = named
        .named
        .iter()
        .filter(|f| f.attrs.iter().any(|a| a.path().is_ident("i18n")))
        .map(|f| {
            let name = f
                .ident
                .clone()
                .ok_or_else(|| Error::new(f.span(), "a named field"))?;
            let (optional, vector) = kind(&f.ty, &name)?;
            Ok(Translated {
                name,
                optional,
                vector,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let names: Vec<String> = translated.iter().map(|t| t.name.to_string()).collect();
    let mut fields = syn::punctuated::Punctuated::new();
    for field in std::mem::take(&mut named.named) {
        let Some(t) = translated
            .iter()
            .find(|t| Some(&t.name) == field.ident.as_ref())
        else {
            fields.push(field);
            continue;
        };
        for (at, code) in codes.iter().enumerate() {
            let mut column = field.clone();
            column.attrs.retain(|a| !a.path().is_ident("i18n"));
            column.ident = Some(format_ident!("{}_{code}", t.name, span = t.name.span()));
            let language = Language {
                code,
                config: &configs[at],
                names: &names,
            };
            for attr in column
                .attrs
                .iter_mut()
                .filter(|a| a.path().is_ident("column"))
            {
                let filled = language.fill(attr.to_token_stream());
                let parsed = syn::parse::Parser::parse2(syn::Attribute::parse_outer, filled)?;
                if let Some(new) = parsed.into_iter().next() {
                    *attr = new;
                }
            }
            if at > 0 && !t.vector {
                column.ty = syn::parse_quote!(::core::option::Option<::std::string::String>);
                let doc = format!(" Its `{code}` translation: `None` until it is written.");
                column.attrs.push(syn::parse_quote!(#[doc = ""]));
                column.attrs.push(syn::parse_quote!(#[doc = #doc]));
            }
            fields.push(column);
        }
    }
    named.named = fields;
    // The ordering indexes first, kept aside: their own keys (`name =`)
    // could be a translated field's name, which the split renames.
    let ordered = order_indexes(item, codes, &names)?;
    split_indexes(item, codes, &names);
    item.attrs.extend(ordered);
    Ok(translated)
}

/// One language, as a vector's `generated` SQL names it.
struct Language<'a> {
    code: &'a str,
    config: &'a str,
    names: &'a [String],
}

impl Language<'_> {
    /// `{config}`, `{lang}` and `{field}` (a translated field's name) in
    /// the strings of `tokens`: this language's configuration, code and
    /// column (`{title}` is `title_en`).
    fn fill(&self, tokens: TokenStream) -> TokenStream {
        tokens
            .into_iter()
            .map(|token| match token {
                TokenTree::Group(group) => {
                    let mut new =
                        proc_macro2::Group::new(group.delimiter(), self.fill(group.stream()));
                    new.set_span(group.span());
                    TokenTree::Group(new)
                }
                TokenTree::Literal(lit) => match syn::parse_str::<syn::LitStr>(&lit.to_string()) {
                    Ok(text) if text.value().contains('{') => {
                        let mut filled = text
                            .value()
                            .replace("{config}", self.config)
                            .replace("{lang}", self.code);
                        for name in self.names {
                            filled = filled
                                .replace(&format!("{{{name}}}"), &format!("{name}_{}", self.code));
                        }
                        let mut new = Literal::string(&filled);
                        new.set_span(lit.span());
                        TokenTree::Literal(new)
                    }
                    _ => TokenTree::Literal(lit),
                },
                other => other,
            })
            .collect()
    }
}

/// A model's `#[index(i18n_order(title))]`: one expression index per
/// language but the master, on `COALESCE(title_en, title_fr)`, what an
/// ordering by the translated name (`by(i18n(title))`) reads; named
/// `<table>_title_en_order_idx`.
fn order_indexes(
    item: &mut ItemStruct,
    codes: &[String],
    names: &[String],
) -> Result<Vec<syn::Attribute>> {
    let table = model_table(item);
    let (mut attrs, mut ordered) = (Vec::new(), Vec::new());
    for attr in std::mem::take(&mut item.attrs) {
        let Some(field) = ordered_field(&attr) else {
            attrs.push(attr);
            continue;
        };
        if !names.iter().any(|n| field == n) {
            return Err(Error::new(
                field.span(),
                format!("`i18n_order({field})`: `{field}` is not a translated field (`#[i18n]`)"),
            ));
        }
        let Some(table) = &table else {
            return Err(Error::new(
                field.span(),
                "`i18n_order(..)` names its indexes after the table: `#[model(table = \"…\")]`",
            ));
        };
        let master = &codes[0];
        for code in &codes[1..] {
            let name = format!("{table}_{field}_{code}_order_idx");
            let sql = format!("(COALESCE({field}_{code}, {field}_{master}))");
            ordered.push(syn::parse_quote!(#[index(name = #name, sql = #sql)]));
        }
    }
    item.attrs = attrs;
    Ok(ordered)
}

/// `#[index(i18n_order(title))]`: `title`.
fn ordered_field(attr: &syn::Attribute) -> Option<Ident> {
    if !attr.path().is_ident("index") {
        return None;
    }
    let mut found = None;
    let _ = attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("i18n_order") {
            let content;
            syn::parenthesized!(content in meta.input);
            found = Some(content.parse::<Ident>()?);
        }
        Ok(())
    });
    found
}

/// The model's table, as `#[model(table = "…")]` says it: the literal
/// after `table =` at the attribute's first level.
fn model_table(item: &ItemStruct) -> Option<String> {
    item.attrs
        .iter()
        .filter(|a| a.path().is_ident("model"))
        .find_map(|attr| {
            let syn::Meta::List(list) = &attr.meta else {
                return None;
            };
            let tokens: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
            tokens.windows(3).find_map(|w| match w {
                [
                    TokenTree::Ident(key),
                    TokenTree::Punct(eq),
                    TokenTree::Literal(lit),
                ] if key == "table" && eq.as_char() == '=' => {
                    syn::parse_str::<syn::LitStr>(&lit.to_string())
                        .ok()
                        .map(|l| l.value())
                }
                _ => None,
            })
        })
}

/// A model's `#[index(..)]` that names a translated field: one per
/// language, the field's name its column's (`gin(search)` is
/// `gin(search_fr)`, `gin(search_en)`…).
fn split_indexes(item: &mut ItemStruct, codes: &[String], names: &[String]) {
    let mut attrs = Vec::new();
    for attr in std::mem::take(&mut item.attrs) {
        let tokens = attr.to_token_stream();
        if !attr.path().is_ident("index") || !mentions(tokens.clone(), names) {
            attrs.push(attr);
            continue;
        }
        for code in codes {
            let renamed = rename(tokens.clone(), names, code);
            attrs.extend(
                syn::parse::Parser::parse2(syn::Attribute::parse_outer, renamed)
                    .unwrap_or_default(),
            );
        }
    }
    item.attrs = attrs;
}

fn mentions(tokens: TokenStream, names: &[String]) -> bool {
    tokens.into_iter().any(|token| match token {
        TokenTree::Ident(ident) => names.iter().any(|n| ident == n),
        TokenTree::Group(group) => mentions(group.stream(), names),
        _ => false,
    })
}

fn rename(tokens: TokenStream, names: &[String], code: &str) -> TokenStream {
    tokens
        .into_iter()
        .map(|token| match token {
            TokenTree::Ident(ident) if names.iter().any(|n| ident == n) => {
                TokenTree::Ident(format_ident!("{ident}_{code}", span = ident.span()))
            }
            TokenTree::Group(group) => {
                let mut new =
                    proc_macro2::Group::new(group.delimiter(), rename(group.stream(), names, code));
                new.set_span(group.span());
                TokenTree::Group(new)
            }
            other => other,
        })
        .collect()
}

/// A translated field's kind: `(optional, vector)`. A text (`String`,
/// `Option<String>`) or a stored vector (`TsVector`); another type is
/// refused.
fn kind(ty: &syn::Type, name: &Ident) -> Result<(bool, bool)> {
    let last = |ty: &syn::Type| quote!(#ty).to_string().replace(' ', "");
    let written = last(ty);
    if written.ends_with("TsVector") {
        return Ok((false, true));
    }
    if written.ends_with("String") && !written.contains('<') {
        return Ok((false, false));
    }
    if let Some(inner) = crate::util::inner(ty, "Option")
        && last(inner).ends_with("String")
    {
        return Ok((true, false));
    }
    Err(Error::new(
        ty.span(),
        format!(
            "`#[i18n]` is for text fields: `{name}` is a `{written}`; a translated field is a \
             `String`, an `Option<String>`, or a stored vector (`TsVector`)"
        ),
    ))
}
