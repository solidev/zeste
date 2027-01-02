//! `#[zeste::serializer(model = M, ..)]`: the struct written again with the
//! model's columns as fields, then `#[derive(Debug, Clone, Serializer)]`
//! and the `#[serializer(..)]` it reads.
//!
//! A generated field is what a developer writes by hand: `Option<T>`, or
//! `Option<Option<T>>` for a nullable column; a key under its relation's
//! name (`#[field(name = "producer")]`); `#[field(mandatory)]` when
//! `mandatory(..)` names it; `#[field(with = local)]` and a
//! `LocalDateTime` with `times = local`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::{Error, Field, ItemStruct, Meta, Result};

use super::data::{ColumnData, ModelColumns};
use super::spec::Spec;
use super::written::{self, Written};
use super::{column_doc, column_type, refuse_derives, struct_fields};

/// The kinds of a serializer field other than a column.
const KINDS: [&str; 4] = ["nested", "annotated", "computed", "m2m_ids"];

/// The struct, its columns generated.
pub(super) fn expand(
    model: ModelColumns,
    args: TokenStream,
    item: ItemStruct,
) -> Result<TokenStream> {
    let spec = Spec::parse(
        args,
        &["mandatory", "times", "i18n"],
        &["alias", "prefix", "skip_nulls", "parameters"],
    )?;
    refuse_derives(&item, "serializer", &["Debug", "Clone", "Serializer"])?;
    let (mut item, fields) = struct_fields(item)?;
    let written = written::classify(fields, &model, &KINDS, "field", &[], |ident| {
        format!(
            "`{}` is not a column of `{}`: a field of another kind says so (`#[annotated]`, \
             `#[computed]`, `#[nested]`…), or `column = …` names the column",
            ident.unraw(),
            model.name
        )
    })?;
    let chosen = super::select::choose(&model, &spec, &written, |_| None, |_| true)?;
    let times = time_columns(&model, &spec)?;
    let make = |index: usize| generated(&model, &spec, &model.columns[index], times);
    let mut out: Vec<Field> = chosen
        .before
        .iter()
        .map(|i| make(*i))
        .collect::<Result<_>>()?;
    for w in written {
        out.push(match w {
            Written::Override(field, index) => overridden(&model, &spec, field, index, times)?,
            Written::Other(field) => {
                written::no_inference(
                    &field,
                    "`_` takes a column's type: this field is of another kind, its type is written",
                )?;
                field
            }
        });
    }
    for index in &chosen.after {
        out.push(make(*index)?);
    }
    mandatory(&spec, &item, &mut out)?;
    if spec.i18n_one {
        out = super::i18n_one::fields(&spec.model, out)?;
    }
    item.fields = syn::Fields::Named(syn::parse_quote!({ #(#out),* }));
    let derive_args = spec.derive_args();
    Ok(quote! {
        #[derive(::core::fmt::Debug, ::core::clone::Clone, ::zeste::Serializer)]
        #[serializer(#derive_args)]
        #item
    })
}

/// `times = local` is said, and the model has a time to format.
fn time_columns(model: &ModelColumns, spec: &Spec) -> Result<bool> {
    let Some(span) = spec.times else {
        return Ok(false);
    };
    if !model.columns.iter().any(|c| c.time) {
        return Err(Error::new(
            span,
            format!(
                "`times = local`: `{}` has no `Timestamp` column",
                model.name
            ),
        ));
    }
    Ok(true)
}

/// The keys the model gives a column's field.
/// (`as_is`: not turned into something else by a `with` of its own).
fn given(spec: &Spec, column: &ColumnData, times: bool, own_doc: bool, as_is: bool) -> Vec<Meta> {
    let mut keys: Vec<Meta> = Vec::new();
    let sent = column.sent(spec.keys_as_columns);
    if sent != column.name() {
        keys.push(syn::parse_quote!(name = #sent));
    }
    if times && column.time {
        keys.push(match column.nullable {
            true => syn::parse_quote!(with = ::zeste::django::time::local_opt),
            false => syn::parse_quote!(with = ::zeste::django::time::local),
        });
    }
    if let Some(format) = column.format.as_ref().filter(|_| as_is) {
        keys.push(syn::parse_quote!(format = #format));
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

/// A column's field, generated.
fn generated(model: &ModelColumns, spec: &Spec, column: &ColumnData, times: bool) -> Result<Field> {
    let (field, ty) = (column.field(), value_type(spec, column, times));
    let doc = column_doc(model, column);
    let keys = given(spec, column, times, false, true);
    Ok(syn::parse_quote! {
        #[doc = #doc]
        #[field(#(#keys),*)]
        pub #field: #ty
    })
}

/// The field's type: `Option<T>`, `Option<Option<T>>` when nullable.
fn value_type(spec: &Spec, column: &ColumnData, times: bool) -> TokenStream {
    let value = match times && column.time {
        true => quote!(::zeste::django::time::LocalDateTime),
        false => column_type(&spec.model, column),
    };
    match column.nullable {
        true => quote!(::core::option::Option<::core::option::Option<#value>>),
        false => quote!(::core::option::Option<#value>),
    }
}

/// A written field of a column's name: its keys merged with the model's,
/// `_` replaced by the model's type.
fn overridden(
    model: &ModelColumns,
    spec: &Spec,
    mut field: Field,
    index: usize,
    times: bool,
) -> Result<Field> {
    let column = &model.columns[index];
    let own = written::own_keys(&field.attrs, "field")?;
    let has_with = own.iter().any(|m| m.path().is_ident("with"));
    if has_with {
        written::no_inference(
            &field,
            "`_` takes the model's type: with `with = …` the field's type is written",
        )?;
    }
    let own_doc = field.attrs.iter().any(|a| a.path().is_ident("doc"));
    let times = times && !has_with;
    let given = given(spec, column, times, own_doc, !has_with);
    field.attrs = written::merged(&field.attrs, "field", given)?;
    if !own_doc {
        let doc = column_doc(model, column);
        field.attrs.insert(0, syn::parse_quote!(#[doc = #doc]));
    }
    if written::infers(&field.ty) {
        field.ty = syn::parse2(value_type(spec, column, times))?;
    }
    Ok(field)
}

/// `mandatory(..)`: each name a field of the struct, as sent.
fn mandatory(spec: &Spec, item: &ItemStruct, fields: &mut [Field]) -> Result<()> {
    for name in &spec.mandatory {
        let wanted = name.unraw().to_string();
        let field = fields
            .iter_mut()
            .find(|f| written::sent_name(f, &KINDS, "field") == wanted)
            .ok_or_else(|| {
                Error::new(
                    name.span(),
                    format!(
                        "`mandatory(..)` names `{wanted}`: not a field of `{}`",
                        item.ident
                    ),
                )
            })?;
        written::add_key(field, &KINDS, "field", quote!(mandatory));
    }
    Ok(())
}
