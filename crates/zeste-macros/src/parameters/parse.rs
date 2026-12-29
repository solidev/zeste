//! Reading a struct of parameters: its `#[parameters(read_by(..), on(..))]`,
//! then each field's `#[parameter(..)]`, with the mistakes a field shows
//! (a `present` that is no `bool`, an `Option` with a default, a field
//! that may be absent with neither) refused at that field, in order.

use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Expr, Fields, LitStr, Path, Result};

use super::{Param, ParametersDef, Read};
use crate::util::{doc, inner};

impl ParametersDef {
    /// The struct: named fields, each a parameter.
    pub(super) fn parse(input: &DeriveInput) -> Result<Self> {
        let Data::Struct(data) = &input.data else {
            return Err(Error::new(
                input.span(),
                "Parameters can only be derived on a struct",
            ));
        };
        let Fields::Named(fields) = &data.fields else {
            return Err(Error::new(input.span(), "Parameters needs named fields"));
        };
        let (read_by, on) = struct_attrs(input)?;
        let params = fields.named.iter().map(param).collect::<Result<_>>()?;
        Ok(ParametersDef {
            name: input.ident.clone(),
            read_by,
            on,
            params,
        })
    }
}

/// `#[parameters(read_by(..), on(..))]`.
fn struct_attrs(input: &DeriveInput) -> Result<(Vec<Path>, Vec<LitStr>)> {
    let mut read_by: Vec<Path> = Vec::new();
    let mut on: Vec<LitStr> = Vec::new();
    for attr in input
        .attrs
        .iter()
        .filter(|a| a.path().is_ident("parameters"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("read_by") {
                meta.parse_nested_meta(|reader| {
                    read_by.push(reader.path.clone());
                    Ok(())
                })
            } else if meta.path.is_ident("on") {
                meta.parse_nested_meta(|operation| {
                    let ident = operation.path.require_ident()?;
                    let name = ident.unraw().to_string();
                    if name == "partial_update" {
                        return Err(
                            operation.error("`update` covers `partial_update`: name `update` only")
                        );
                    }
                    on.push(LitStr::new(&name, ident.span()));
                    Ok(())
                })
            } else {
                Err(meta.error("unknown key: expected `read_by(..)` or `on(..)`"))
            }
        })?;
    }
    Ok((read_by, on))
}

/// A field's `#[parameter(..)]` as written.
struct ParamAttrs {
    names: Vec<LitStr>,
    /// `default` (`None` inside) or `default = …`.
    default: Option<Option<Expr>>,
    present: bool,
    description: Option<String>,
}

impl ParamAttrs {
    /// A field's `#[parameter(name, alias, default, present, description)]`.
    fn read(field: &syn::Field) -> Result<Self> {
        let ident = field.ident.as_ref().expect("named field");
        let mut out = ParamAttrs {
            names: vec![LitStr::new(&ident.unraw().to_string(), ident.span())],
            default: None,
            present: false,
            description: doc(&field.attrs),
        };
        for attr in field
            .attrs
            .iter()
            .filter(|a| a.path().is_ident("parameter"))
        {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("name") {
                    out.names[0] = meta.value()?.parse()?;
                } else if meta.path.is_ident("alias") {
                    out.names.push(meta.value()?.parse()?);
                } else if meta.path.is_ident("default") {
                    out.default = Some(match meta.input.peek(syn::Token![=]) {
                        true => Some(meta.value()?.parse()?),
                        false => None,
                    });
                } else if meta.path.is_ident("description") {
                    out.description = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if meta.path.is_ident("present") {
                    out.present = true;
                } else {
                    return Err(meta.error(
                        "unknown key: expected `name`, `alias`, `default`, `present` or \
                         `description`",
                    ));
                }
                Ok(())
            })?;
        }
        Ok(out)
    }
}

/// A field, and how it is read.
fn param(field: &syn::Field) -> Result<Param> {
    let attrs = ParamAttrs::read(field)?;
    let read = if attrs.present {
        if !crate::util::is(&field.ty, "bool") || attrs.default.is_some() {
            return Err(Error::new(
                field.ty.span(),
                "`present` is a `bool`, true when the parameter is in the query \
                 string whatever its value: no `default`",
            ));
        }
        Read::Present
    } else {
        match (inner(&field.ty, "Option"), attrs.default) {
            (Some(value_type), None) => Read::Optional(value_type.clone()),
            (Some(_), Some(_)) => {
                return Err(Error::new(
                    field.ty.span(),
                    "an `Option` is `None` when the parameter is not sent: no `default`",
                ));
            }
            (None, Some(value)) => Read::Default(value),
            (None, None) => {
                return Err(Error::new(
                    field.ty.span(),
                    "a parameter may not be sent: make it an `Option`, or give it \
                     `#[parameter(default)]` or `#[parameter(default = …)]`",
                ));
            }
        }
    };
    Ok(Param {
        ident: field.ident.clone().expect("named field"),
        names: attrs.names,
        description: attrs.description,
        ty: field.ty.clone(),
        read,
    })
}
