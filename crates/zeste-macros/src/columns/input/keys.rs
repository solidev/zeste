//! What a column gives an input's field: its type and its `#[input(..)]`
//! keys, for a generated field and for one written with the column's name;
//! the model's unique sets whose columns the input writes.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Field, Meta, Result};

use crate::columns::data::{ColumnData, ModelColumns};
use crate::columns::spec::Spec;
use crate::columns::written;
use crate::columns::{column_doc, column_type};

/// A column's field, generated.
pub(super) fn generated(model: &ModelColumns, spec: &Spec, index: usize) -> Result<Field> {
    let column = &model.columns[index];
    let (field, ty) = (column.field(), value_type(spec, column));
    let doc = column_doc(model, column);
    let keys = given(spec, column, true, false);
    Ok(syn::parse_quote! {
        #[doc = #doc]
        #[input(#(#keys),*)]
        pub #field: #ty
    })
}

/// A written field of a column's name: its keys merged with the model's,
/// `_` replaced by the model's type; `allow_blank = false` turns the rule
/// off.
pub(super) fn overridden(
    model: &ModelColumns,
    spec: &Spec,
    mut field: Field,
    index: usize,
) -> Result<Field> {
    let column = &model.columns[index];
    let own = written::own_keys(&field.attrs, "input")?;
    let blank_off = own.iter().any(is_blank_off);
    let own_doc = field.attrs.iter().any(|a| a.path().is_ident("doc"));
    let given = given(spec, column, !blank_off, own_doc);
    let mut attrs = written::merged(&field.attrs, "input", given)?;
    if blank_off {
        attrs = without_blank_off(attrs)?;
    }
    field.attrs = attrs;
    if !own_doc {
        let doc = column_doc(model, column);
        field.attrs.insert(0, syn::parse_quote!(#[doc = #doc]));
    }
    if written::infers(&field.ty) {
        field.ty = syn::parse2(value_type(spec, column))?;
    }
    Ok(field)
}

/// The keys a column gives its field.
fn given(spec: &Spec, column: &ColumnData, blank: bool, own_doc: bool) -> Vec<Meta> {
    let mut keys: Vec<Meta> = Vec::new();
    let sent = column.sent(spec.keys_as_columns);
    if sent != column.name() {
        keys.push(syn::parse_quote!(name = #sent));
    }
    if column.fk.is_some() && !spec.fk_off {
        keys.push(syn::parse_quote!(fk));
    }
    if let Some(n) = column
        .max_length
        .as_ref()
        .filter(|_| column.text || column.key)
    {
        keys.push(syn::parse_quote!(max_length = #n));
    }
    if let Some(format) = &column.format {
        keys.push(syn::parse_quote!(format = #format));
    }
    if blank && column.text && !column.key && (column.nullable || column.blank_default) {
        keys.push(syn::parse_quote!(allow_blank));
    }
    if column.default {
        let model = &spec.model;
        let function = format_ident!("__zeste_default_{}", column.name());
        keys.push(syn::parse_quote!(default = #model::#function()));
    } else if column.db_default {
        keys.push(syn::parse_quote!(optional));
    }
    if !own_doc {
        let description = column
            .doc
            .as_ref()
            .map(syn::LitStr::value)
            .unwrap_or_default();
        keys.push(syn::parse_quote!(description = #description));
    }
    keys
}

/// The field's type: `Option<T>`, `Option<Option<T>>` when nullable; a
/// file is sent as an `Upload`.
fn value_type(spec: &Spec, column: &ColumnData) -> TokenStream {
    let value = match column.file {
        true => quote!(::zeste::api::files::Upload),
        false => column_type(&spec.model, column),
    };
    match column.nullable {
        true => quote!(::core::option::Option<::core::option::Option<#value>>),
        false => quote!(::core::option::Option<#value>),
    }
}

/// `allow_blank = false`.
fn is_blank_off(meta: &Meta) -> bool {
    matches!(meta, Meta::NameValue(nv) if nv.path.is_ident("allow_blank")
        && matches!(&nv.value, syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Bool(b), .. }) if !b.value))
}

/// The attributes without `allow_blank = false`, which the derive does
/// not read.
fn without_blank_off(attrs: Vec<syn::Attribute>) -> Result<Vec<syn::Attribute>> {
    attrs
        .into_iter()
        .map(|mut attr| {
            if attr.path().is_ident("input") {
                let keys = written::own_keys(std::slice::from_ref(&attr), "input")?;
                let kept = keys.into_iter().filter(|k| !is_blank_off(k));
                attr = syn::parse_quote!(#[input(#(#kept),*)]);
            }
            Ok(attr)
        })
        .collect()
}

/// The model's unique sets whose columns are all written by fields of
/// the input, as `unique(a, b)` of their fields; a set the developer
/// wrote is not repeated.
pub(super) fn unique_sets(model: &ModelColumns, spec: &Spec, fields: &[Field]) -> Vec<TokenStream> {
    let writes = |name: &str| {
        fields.iter().any(|f| {
            let ident = f.ident.as_ref().expect("named");
            syn::ext::IdentExt::unraw(ident) == name
                && !written::own_keys(&f.attrs, "input")
                    .unwrap_or_default()
                    .iter()
                    .any(|k| {
                        ["skip", "m2m", "column"]
                            .iter()
                            .any(|o| k.path().is_ident(o))
                    })
        })
    };
    let singles = model
        .columns
        .iter()
        .filter(|c| c.unique)
        .map(|c| vec![c.name()]);
    let mut sets: Vec<Vec<String>> = Vec::new();
    for set in singles.chain(model.uniques.iter().cloned()) {
        if set.iter().all(|c| writes(c)) && !sets.contains(&set) && !written_by_hand(spec, &set) {
            sets.push(set);
        }
    }
    sets.iter()
        .map(|set| {
            let fields = set.iter().map(|name| {
                let column = model
                    .columns
                    .iter()
                    .find(|c| c.name() == *name)
                    .expect("a column");
                column.field().clone()
            });
            quote!(unique(#(#fields),*))
        })
        .collect()
}

/// The developer's `unique(..)` already says this set.
fn written_by_hand(spec: &Spec, set: &[String]) -> bool {
    spec.rest.iter().any(|meta| {
        meta.path().is_ident("unique")
            && meta.require_list().is_ok_and(|list| {
                let names: Vec<String> = list
                    .tokens
                    .to_string()
                    .split(',')
                    .map(|n| n.trim().trim_start_matches("r#").to_owned())
                    .collect();
                names.len() == set.len() && set.iter().all(|c| names.contains(c))
            })
    })
}
