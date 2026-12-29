//! What a field's type says of its column: its SQL type, its path's type,
//! an `Id<…>` spelt where a key alias is meant.

use proc_macro2::TokenStream;
use quote::quote;
use syn::spanned::Spanned;
use syn::{Error, LitInt, LitStr, Result, Type};

use super::args::FkArgs;
use super::field::ColumnAttrs;
use super::option_inner;

/// A column's SQL type: `#[column(sql = …)]`, the raw type of the model's
/// own typed key, or what the field's type says. When the type does not
/// say it (a key to a model, or to a table by `zeste::table_key!`), the
/// text is empty and the second value is the constant expression that
/// gives it.
pub(super) fn column_sql_type(
    field: &syn::Field,
    attrs: &ColumnAttrs,
    own_key: Option<&Type>,
) -> Result<(String, Option<TokenStream>)> {
    let max_length = attrs.max_length.as_ref();
    refuse_bare_value(&field.ty, attrs)?;
    refuse_vec_u8(&field.ty)?;
    let sql_type = match (attrs.sql.as_ref().map(LitStr::value), own_key) {
        (Some(sql), _) => sql,
        (None, Some(raw_key)) => sql_type(raw_key, max_length)
            .ok_or_else(|| Error::new(raw_key.span(), "cannot tell the SQL type of this key"))?,
        (None, None) => match sql_type(&field.ty, max_length) {
            Some(sql) => sql,
            None => return Ok((String::new(), Some(key_sql_type(field)?))),
        },
    };
    Ok((sql_type, None))
}

/// The SQL type of a key to a model, that model's key's; or of a key typed
/// by its table (`zeste::table_key!`, or an alias of one), the key it
/// holds. An array of them for a `Vec`.
fn key_sql_type(field: &syn::Field) -> Result<TokenStream> {
    let target = field
        .attrs
        .iter()
        .filter(|a| a.path().is_ident("fk"))
        .find_map(|a| a.parse_args::<FkArgs>().ok()?.model)
        .map(|m| {
            Type::Path(syn::TypePath {
                qself: None,
                path: m,
            })
        });
    let inner = option_inner(&field.ty).unwrap_or(&field.ty);
    let item = crate::util::inner(inner, "Vec");
    let array = item.is_some();
    let key = item.unwrap_or(inner);
    let raw = match target {
        Some(target) => quote!(<#target as ::zeste::query::Keyed>::Raw),
        None if crate::util::names_a_key(key) => quote!(#key),
        // Another type of the application: a PostgreSQL enumerated type
        // (`#[derive(EnumType)]`), or an error that says what to write.
        None if matches!(key, Type::Path(_)) => {
            return Ok(match array {
                true => quote!(<#key as ::zeste::query::EnumType>::ARRAY),
                false => quote!(<#key as ::zeste::query::EnumType>::NAME),
            });
        }
        None => {
            return Err(Error::new(
                field.ty.span(),
                "cannot tell the SQL type of this field: give it, #[column(sql = \"…\")]",
            ));
        }
    };
    Ok(match array {
        true => quote!(<#raw as ::zeste::query::Key>::SQL_ARRAY_TYPE),
        false => quote!(<#raw as ::zeste::query::Key>::SQL_TYPE),
    })
}

/// The canonical PostgreSQL spelling of the type of a scalar field.
fn scalar_sql_type(ty: &Type, max_length: Option<&LitInt>) -> Option<String> {
    let Type::Path(path) = ty else { return None };
    let name = path.path.segments.last()?.ident.to_string();
    Some(match name.as_str() {
        "i64" => "bigint".to_owned(),
        "i32" => "integer".to_owned(),
        "i16" => "smallint".to_owned(),
        "bool" => "boolean".to_owned(),
        "f32" => "real".to_owned(),
        "f64" => "double precision".to_owned(),
        // A stored file's key (`zeste::db::types::File`), as Django keeps it.
        "String" | "File" => match max_length {
            Some(n) => format!("character varying({n})"),
            None => "text".to_owned(),
        },
        // `Json<T>` (`zeste::db::types::Json`, the prelude's).
        "Json" => "jsonb".to_owned(),
        "Date" => "date".to_owned(),
        "DateTime" => "timestamp without time zone".to_owned(),
        "Time" => "time without time zone".to_owned(),
        // `zeste::db::types::Interval`.
        "Interval" => "interval".to_owned(),
        // `zeste::db::types::Bytes`.
        "Bytes" => "bytea".to_owned(),
        "Uuid" => "uuid".to_owned(),
        "Timestamp" => "timestamp with time zone".to_owned(),
        // A type of the application's own that says its length is a text:
        // an enum of choices (`TextChoices`), as Django's `CharField` with
        // `choices`. Without a length, its SQL type is to be given.
        _ => format!("character varying({})", max_length?),
    })
}

/// A column of `serde_json::Value`: refused, any JSON is `Json`, so that a
/// JSON column is spelt one way and its function gives a JSON node. A type
/// of the application named `Value` says its length or its SQL type.
fn refuse_bare_value(ty: &Type, attrs: &ColumnAttrs) -> Result<()> {
    let ty = option_inner(ty).unwrap_or(ty);
    let ty = crate::util::inner(ty, "Vec").unwrap_or(ty);
    let Type::Path(path) = ty else { return Ok(()) };
    let spelt = path.path.segments.iter().map(|s| s.ident.to_string());
    let spelt: Vec<String> = spelt.collect();
    let serde_json = spelt.len() > 1 && spelt.iter().any(|s| s == "serde_json");
    let bare = spelt == ["Value"] && attrs.sql.is_none() && attrs.max_length.is_none();
    match (
        spelt.last().is_some_and(|s| s == "Value"),
        serde_json || bare,
    ) {
        (true, true) => Err(Error::new(
            ty.span(),
            "a JSON column is `Json` (any JSON) or `Json<T>` (a type of yours), \
             not `serde_json::Value`: write `Json` (zeste::prelude::Json)",
        )),
        _ => Ok(()),
    }
}

/// A column of `Vec<u8>`: refused, a binary column is `Bytes`, whose type
/// says `bytea` and base64 in JSON; a `Vec<T>` is an array of `T`.
fn refuse_vec_u8(ty: &Type) -> Result<()> {
    let ty = option_inner(ty).unwrap_or(ty);
    match crate::util::inner(ty, "Vec") {
        Some(item) if crate::util::is(item, "u8") => Err(Error::new(
            ty.span(),
            "a binary column is `Bytes` (zeste::db::types::Bytes), not `Vec<u8>`, which is an \
             array of numbers",
        )),
        _ => Ok(()),
    }
}

/// The SQL type of a field: its scalar type, or an array of it for a `Vec`.
fn sql_type(ty: &Type, max_length: Option<&LitInt>) -> Option<String> {
    let ty = option_inner(ty).unwrap_or(ty);
    match crate::util::inner(ty, "Vec") {
        Some(item) => Some(format!("{}[]", scalar_sql_type(item, max_length)?)),
        None => scalar_sql_type(ty, max_length),
    }
}

/// An `Id<…>` written in a model's field (in an `Option` or a `Vec`):
/// the type a key alias is, never spelt in a model.
pub(super) fn spells_id(ty: &Type) -> Option<&Type> {
    let inner = option_inner(ty).unwrap_or(ty);
    let inner = crate::util::inner(inner, "Vec").unwrap_or(inner);
    let Type::Path(path) = inner else { return None };
    let last = path.path.segments.last()?;
    (last.ident == "Id" && matches!(last.arguments, syn::PathArguments::AngleBracketed(_)))
        .then_some(inner)
}

/// The type of a column's path: the field's own, without its `Option`
/// (which is the path's second parameter, `Null`). An `i32` field's path
/// is a `Path<i32>`: what is selected from it, or computed on it, is read
/// as the column is. Its comparisons take a number of any width.
pub(super) fn path_type(ty: &Type) -> TokenStream {
    let ty = option_inner(ty).unwrap_or(ty);
    quote!(#ty)
}
