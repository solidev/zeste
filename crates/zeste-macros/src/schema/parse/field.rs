//! A field's attributes: serde's that change its name or whether it is
//! sent or read, and `#[schema(as = T, description = "…")]` with its
//! limits (`max_length`, `format`…); a field
//! written or read by a function of its own needs `as`.

use proc_macro2::Span;
use syn::ext::IdentExt as _;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned as _;
use syn::{Error, Fields, LitStr, Result, Type};

use super::{In, description, name_of, names, pass, read_attrs};
use crate::schema::Field;
use crate::schema::rule::Rule;

/// A field's attributes as read, before its names are decided.
#[derive(Default)]
struct FieldAttrs {
    rename: Option<String>,
    read_rename: Option<String>,
    skip_read: bool,
    default: bool,
    default_fn: bool,
    /// `deserialize_with`, where it is written.
    read_by: Option<Span>,
    skip: bool,
    skip_if: Option<String>,
    flatten: bool,
    as_ty: Option<Type>,
    aliases: Vec<String>,
    limits: crate::limits::Limits,
    /// `#[schema(description = "…")]`.
    given: Option<String>,
    /// `serialize_with`, `with` or `getter`, and where it is written.
    written_by: Option<(String, Span)>,
}

impl FieldAttrs {
    /// One option of `#[serde(..)]` on a field.
    fn serde(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        match name_of(meta).as_str() {
            "rename" => {
                let (sent, read) = names(meta)?;
                self.rename = sent.map(|l| l.value());
                self.read_rename = read.map(|l| l.value());
            }
            "skip" => {
                self.skip = true;
                self.skip_read = true;
            }
            "skip_serializing" => self.skip = true,
            "skip_deserializing" => self.skip_read = true,
            "default" => {
                self.default = true;
                self.default_fn = meta.input.peek(syn::Token![=]);
                pass(meta)?;
            }
            "deserialize_with" => {
                self.read_by = Some(meta.path.span());
                pass(meta)?;
            }
            "skip_serializing_if" => {
                let lit: LitStr = meta.value()?.parse()?;
                self.skip_if = Some(lit.value().replace(' ', ""));
            }
            "flatten" => self.flatten = true,
            "alias" => self.aliases.push(meta.value()?.parse::<LitStr>()?.value()),
            name @ ("serialize_with" | "with" | "getter") => {
                self.written_by = Some((name.to_owned(), meta.path.span()));
                pass(meta)?;
            }
            _ => pass(meta)?,
        }
        Ok(())
    }

    /// One option of `#[schema(..)]` on a field.
    fn schema(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        if meta.path.is_ident("as") {
            self.as_ty = Some(meta.value()?.parse::<Type>()?);
            Ok(())
        } else if meta.path.is_ident("description") {
            self.given = Some(meta.value()?.parse::<LitStr>()?.value());
            Ok(())
        } else if self.limits.key(meta)? {
            Ok(())
        } else {
            Err(meta.error(format!(
                "unknown `#[schema(..)]` option `{}` on a field: expected `as`, `description`, \
                 `max_length`, `min_length`, `min`, `max` or `format`",
                name_of(meta)
            )))
        }
    }

    /// A field read or written by a function of its own, which the derive
    /// cannot see, needs `#[schema(as = T)]` on the side it is used.
    fn check(&self) -> Result<()> {
        self.limits.coherent()?;
        if let Some(span) = self.limits.span()
            && self.flatten
        {
            return Err(Error::new(
                span,
                "a flattened field has no value of its own: say the limits on its type's fields",
            ));
        }
        if let Some(span) = self.read_by
            && self.as_ty.is_none()
            && !self.skip_read
        {
            return Err(Error::new(
                span,
                "`#[serde(deserialize_with)]` reads this field as its function does, which the \
                 derive cannot see: say what it reads with `#[schema(as = Type)]`",
            ));
        }
        if let Some((name, span)) = &self.written_by
            && self.as_ty.is_none()
            && !(self.skip && (name != "with" || self.skip_read))
        {
            return Err(Error::new(
                *span,
                format!(
                    "`#[serde({name})]` writes this field as its function does, which the derive \
                     cannot read: say what it sends with `#[schema(as = Type)]`"
                ),
            ));
        }
        Ok(())
    }
}

/// A field (the `index`-th, for a tuple's), named by its `rename` or the
/// rules of its container or variant.
fn field(
    f: &syn::Field,
    index: usize,
    rule: Option<Rule>,
    read_rule: Option<Rule>,
) -> Result<Field> {
    let mut attrs = FieldAttrs::default();
    read_attrs(&f.attrs, |within, meta| match within {
        In::Serde => attrs.serde(&meta),
        In::Schema => attrs.schema(&meta),
    })?;
    attrs.check()?;
    let by_function = attrs.written_by.clone().or_else(|| {
        attrs
            .read_by
            .map(|span| ("deserialize_with".to_owned(), span))
    });
    let own = match &f.ident {
        Some(ident) => ident.unraw().to_string(),
        None => index.to_string(),
    };
    let named = |rename: Option<String>, rule: Option<Rule>| match (rename, rule) {
        (Some(name), _) => name,
        (None, Some(rule)) => rule.field(&own),
        (None, None) => own.clone(),
    };
    Ok(Field {
        name: named(attrs.rename, rule),
        read_name: named(attrs.read_rename, read_rule),
        aliases: attrs.aliases,
        limits: attrs.limits,
        skip_read: attrs.skip_read,
        default: attrs.default,
        default_fn: attrs.default_fn,
        by_function,
        ident: f.ident.clone(),
        ty: f.ty.clone(),
        as_ty: attrs.as_ty,
        skip: attrs.skip,
        skip_if: attrs.skip_if,
        flatten: attrs.flatten,
        description: description(&f.attrs, attrs.given),
        span: f.ty.span(),
    })
}

/// The fields of a struct or a variant, in order.
pub(crate) fn fields(
    fields: &Fields,
    rule: Option<Rule>,
    read_rule: Option<Rule>,
) -> Result<Vec<Field>> {
    fields
        .iter()
        .enumerate()
        .map(|(i, f)| field(f, i, rule, read_rule))
        .collect()
}
