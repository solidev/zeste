//! The mistakes a model's derive refuses once the whole struct is read:
//! each one a sentence at the attribute or field that is wrong, in the
//! order they are looked for.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{DeriveInput, Error, FieldsNamed, LitStr, Result, Type};

use super::types::spells_id;
use super::{ModelArgs, ModelDef};

/// A field typed `Id<…>`: a key is written with its model's alias. The
/// sentence, and the alias itself, so that nothing else is said (the
/// rest of the model is not written).
pub(super) fn spelt_id(
    input: &DeriveInput,
    fields: &FieldsNamed,
    args: &ModelArgs,
    table: &LitStr,
) -> Option<TokenStream> {
    let id = fields.named.iter().find_map(|f| spells_id(&f.ty))?;
    let model = match named_model(id).as_deref() {
        Some("Self") | None => input.ident.to_string(),
        Some(other) => other.to_owned(),
    };
    let message = format!(
        "a key is written with its model's alias (`{model}Id`, which the derive makes \
         beside the model) or, where the model cannot be seen, \
         `zeste::table_key!(\"table\")`: not as an `Id<…>`"
    );
    let error = Error::new(id.span(), message).into_compile_error();
    let alias = format_ident!("{}Id", input.ident);
    let raw: Type = args.key.clone().unwrap_or_else(|| syn::parse_quote!(i64));
    let tag = crate::util::table_key_type(&table.value(), &quote!(#raw));
    let vis = &input.vis;
    Some(quote! {
        #error
        #vis type #alias = ::zeste::db::Id<#tag>;
    })
}

/// The model an `Id<…>` names, if it names one: `Id<Station>`, `Id<Self>`.
fn named_model(id: &Type) -> Option<String> {
    let Type::Path(p) = id else { return None };
    let syn::PathArguments::AngleBracketed(args) = &p.path.segments.last()?.arguments else {
        return None;
    };
    match args.args.first() {
        Some(syn::GenericArgument::Type(Type::Path(t))) => {
            t.path.segments.last().map(|s| s.ident.to_string())
        }
        _ => None,
    }
}

/// Every check, in order: the key, the tree's parent, the relations'
/// names, the prefix, the columns read through SQL, the uniques' variants.
pub(super) fn all(model: &ModelDef) -> Result<()> {
    key(model)?;
    tree(model)?;
    relation_names(model)?;
    prefix(model)?;
    reads(model)?;
    super::uniques::variants(model).map(drop)
}

/// The key is a field, and of a type zeste makes (unless the inserts give
/// it, `manual_key`).
fn key(model: &ModelDef) -> Result<()> {
    let pk = &model.pk;
    let Some(key) = model.key() else {
        return Err(Error::new(
            pk.span(),
            format!(
                "the model has no `{}` field for its primary key",
                pk.value()
            ),
        ));
    };
    if !model.args.manual_key
        && !matches!(
            key.schema.sql_type.as_str(),
            "bigint" | "integer" | "smallint" | "uuid"
        )
    {
        return Err(Error::new(
            pk.span(),
            format!(
                "zeste makes only integer and uuid keys, and `{}` is `{}`: \
                 give it yourself, #[model(manual_key)]",
                pk.value(),
                key.schema.sql_type
            ),
        ));
    }
    Ok(())
}

/// A tree's parent is a field.
fn tree(model: &ModelDef) -> Result<()> {
    if let Some(parent) = &model.args.tree
        && !model.columns.iter().any(|c| c.name == parent.value())
    {
        return Err(Error::new(
            parent.span(),
            format!(
                "the model has no `{}` field for its tree's parent",
                parent.value()
            ),
        ));
    }
    Ok(())
}

/// A relation is named neither as a column nor as another relation.
fn relation_names(model: &ModelDef) -> Result<()> {
    let relations = &model.relations;
    for (at, relation) in relations.iter().enumerate() {
        if model.columns.iter().any(|c| c.method == relation.name) {
            return Err(Error::new(
                relation.name.span(),
                format!("`{}` is both a column and a relation", relation.name),
            ));
        }
        if relations[..at].iter().any(|r| r.name == relation.name) {
            return Err(Error::new(
                relation.name.span(),
                format!(
                    "two relations are named `{}`: give one of them another `name`",
                    relation.name
                ),
            ));
        }
    }
    Ok(())
}

/// A key prefix is lowercase letters and digits, beginning with a letter.
fn prefix(model: &ModelDef) -> Result<()> {
    let Some(prefix) = &model.args.prefix else {
        return Ok(());
    };
    let text = prefix.value();
    let mut chars = text.chars();
    let well_formed = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    if !well_formed {
        return Err(Error::new(
            prefix.span(),
            "a prefix is lowercase letters and digits, beginning with a letter \
             (`stor`): its keys are sent as `stor_10`",
        ));
    }
    Ok(())
}

/// A column's `read` is an SQL template with the column's place, `{}`.
fn reads(model: &ModelDef) -> Result<()> {
    for read in model.columns.iter().filter_map(|c| c.schema.read.as_ref()) {
        if !read.value().contains("{}") {
            return Err(Error::new(
                read.span(),
                "`read` is an SQL template: `{}` stands for the column",
            ));
        }
    }
    Ok(())
}
