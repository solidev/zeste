//! The mistakes a serializer's derive finds once every field is read: the
//! aliases against the fields, then each field in turn (`default_with`
//! without `on_request`, a `many` nested field that is no list, `reads(..)`
//! on a field that reads nothing, `skip_null` on a field never null).
//!
//! Called by `expand` between the parsing and the writing, so that
//! `emit/` writes from a serializer known to be right. The first mistake
//! is the one reported, in this order.

use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Error, Result};

use super::{Field, Kind, SerializerDef, nullable};

/// Every check, in the order they are reported.
pub(super) fn all(serializer: &SerializerDef) -> Result<()> {
    aliases(serializer)?;
    for field in &serializer.fields {
        default_with(field)?;
        nested_list(field)?;
        reads(field)?;
        skip_null(field)?;
    }
    Ok(())
}

/// Each alias brings fields of the struct (by their JSON names); an alias
/// is not one of them (that is `implies(..)` on the field); no name is
/// given twice.
fn aliases(serializer: &SerializerDef) -> Result<()> {
    let json: Vec<String> = serializer.fields.iter().map(Field::json).collect();
    let aliases = &serializer.args.aliases;
    for (i, alias) in aliases.iter().enumerate() {
        let name = alias.name.unraw().to_string();
        if !alias.prefix && json.contains(&name) {
            return Err(Error::new(
                alias.name.span(),
                format!(
                    "`{name}` is a field: to make it bring others, write \
                     `implies(..)` on the field"
                ),
            ));
        }
        if aliases[..i]
            .iter()
            .any(|a| a.prefix == alias.prefix && a.name.unraw() == alias.name.unraw())
        {
            return Err(Error::new(
                alias.name.span(),
                format!("`{name}` is given twice"),
            ));
        }
        for field in &alias.brings {
            let target = field.unraw().to_string();
            if !json.contains(&target) {
                return Err(Error::new(
                    field.span(),
                    format!("`{target}` is not a field of this serializer"),
                ));
            }
        }
    }
    Ok(())
}

/// `default_with` makes a field asked for on request sent by default.
fn default_with(field: &Field) -> Result<()> {
    let selection = &field.selection;
    match &selection.default_with {
        Some(param) if !selection.on_request || selection.mandatory => Err(Error::new(
            param.span(),
            "`default_with` goes with `on_request`: a field sent by default is already sent",
        )),
        _ => Ok(()),
    }
}

/// A `many` nested field holds a list.
fn nested_list(field: &Field) -> Result<()> {
    match field.kind {
        Kind::Nested { .. } if field.child().is_none() => Err(Error::new(
            field.ty.span(),
            "a `many` nested field is an Option<Vec<…>>",
        )),
        _ => Ok(()),
    }
}

/// `reads(..)` says what an annotation or a computed value reads.
fn reads(field: &Field) -> Result<()> {
    match (&field.reads, &field.kind) {
        (Some(_), Kind::Annotated { .. } | Kind::Computed { .. }) | (None, _) => Ok(()),
        (Some(_), _) => Err(Error::new(
            field.ident.span(),
            "`reads(..)` is for an `#[annotated]` or a `#[computed]` field",
        )),
    }
}

/// `skip_null` is for a field that can be null.
fn skip_null(field: &Field) -> Result<()> {
    match (nullable(&field.ty), field.selection.skip_null) {
        (None, Some(span)) => Err(Error::new(
            span,
            "`skip_null`: this field is never null (it is an `Option<T>` with \
             `T` not an `Option` nor a JSON `Value`)",
        )),
        _ => Ok(()),
    }
}
