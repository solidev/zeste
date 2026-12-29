//! The fields written in the struct: an override of a column (a field of
//! a column's name, without a kind of its own), or a field of its own
//! kind, left as it is. And the merge of an override's keys with those
//! the model gives: one attribute, the developer's keys winning.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Attribute, Error, Field, Ident, Meta, Result, Token, Type};

use super::data::ModelColumns;

/// A field of the struct.
pub(super) enum Written {
    /// A field of a column's name: the column's index.
    Override(Field, usize),
    /// A field of another kind, or reading a column under another name.
    Other(Field),
}

/// The struct's fields, each an override or another kind. `kinds` are the
/// attributes that give a field a kind of its own (`nested`…), `own` the
/// target's attribute (`field`, `input`), where `column = …` and
/// `skip`-like keys (`others`) say the field is no override; `sentence`
/// is what a field of neither sort is told.
pub(super) fn classify(
    fields: Vec<Field>,
    model: &ModelColumns,
    kinds: &[&str],
    own: &str,
    others: &[&str],
    sentence: impl Fn(&Ident) -> String,
) -> Result<Vec<Written>> {
    fields
        .into_iter()
        .map(|field| {
            let ident = field.ident.clone().expect("named field");
            let of_kind = field
                .attrs
                .iter()
                .any(|a| kinds.iter().any(|k| a.path().is_ident(k)));
            let elsewhere = own_keys(&field.attrs, own)?.iter().any(|m| {
                m.path().is_ident("column") || others.iter().any(|k| m.path().is_ident(k))
            });
            if of_kind || elsewhere {
                return Ok(Written::Other(field));
            }
            let name = ident.unraw().to_string();
            match model.columns.iter().position(|c| c.name() == name) {
                Some(index) => Ok(Written::Override(field, index)),
                None => Err(Error::new(ident.span(), sentence(&ident))),
            }
        })
        .collect()
}

/// The keys of the field's `#[own(..)]` attributes.
pub(super) fn own_keys(attrs: &[Attribute], own: &str) -> Result<Vec<Meta>> {
    let mut out = Vec::new();
    for attr in attrs.iter().filter(|a| a.path().is_ident(own)) {
        if matches!(attr.meta, Meta::Path(_)) {
            continue;
        }
        out.extend(attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?);
    }
    Ok(out)
}

/// The field's attributes with its `#[own(..)]` merged into one, the
/// model's `given` keys added where the developer said nothing of them.
pub(super) fn merged(attrs: &[Attribute], own: &str, given: Vec<Meta>) -> Result<Vec<Attribute>> {
    let mut keys = own_keys(attrs, own)?;
    for meta in given {
        if !keys.iter().any(|k| same_key(k, &meta)) {
            keys.push(meta);
        }
    }
    let mut out: Vec<Attribute> = attrs
        .iter()
        .filter(|a| !a.path().is_ident(own))
        .cloned()
        .collect();
    if !keys.is_empty() {
        let own = Ident::new(own, proc_macro2::Span::call_site());
        out.push(syn::parse_quote!(#[#own(#(#keys),*)]));
    }
    Ok(out)
}

/// Two keys of the same name.
fn same_key(a: &Meta, b: &Meta) -> bool {
    a.path().get_ident().is_some() && a.path().get_ident() == b.path().get_ident()
}

/// `_`: the field takes the model's type.
pub(super) fn infers(ty: &Type) -> bool {
    matches!(ty, Type::Infer(_))
}

/// A field written `_` that cannot take the model's type.
pub(super) fn no_inference(field: &Field, why: &str) -> Result<()> {
    match infers(&field.ty) {
        true => Err(Error::new(field.ty.span(), why)),
        false => Ok(()),
    }
}

/// Adds `key` to the attribute that gives the field its kind (the last of
/// `kinds` written), or to a new `#[own(key)]`.
pub(super) fn add_key(field: &mut Field, kinds: &[&str], own: &str, key: TokenStream) {
    let at = field
        .attrs
        .iter()
        .rposition(|a| kinds.iter().chain([&own]).any(|k| a.path().is_ident(k)));
    match at.map(|i| &mut field.attrs[i].meta) {
        Some(Meta::List(list)) => {
            let tokens = &list.tokens;
            list.tokens = quote!(#tokens, #key);
        }
        _ => {
            let own = Ident::new(own, proc_macro2::Span::call_site());
            field.attrs.push(syn::parse_quote!(#[#own(#key)]));
        }
    }
}

/// The name a field is sent under: its `name = "…"`, or its own.
pub(super) fn sent_name(field: &Field, kinds: &[&str], own: &str) -> String {
    let named = field
        .attrs
        .iter()
        .filter(|a| kinds.iter().chain([&own]).any(|k| a.path().is_ident(k)))
        .filter_map(|a| {
            a.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                .ok()
        })
        .flatten()
        .find_map(|m| match m {
            Meta::NameValue(nv) if nv.path.is_ident("name") => match nv.value {
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(s),
                    ..
                }) => Some(s.value()),
                _ => None,
            },
            _ => None,
        });
    named.unwrap_or_else(|| field.ident.as_ref().expect("named").unraw().to_string())
}
