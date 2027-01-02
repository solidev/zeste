//! Reading the derive's attributes: serde's (`#[serde(..)]`) and its own
//! (`#[schema(..)]`), on the type ([`container`]), a field (`field.rs`)
//! and a variant ([`variant`]). Attributes that change only what serde reads
//! are passed over; those whose output the derive cannot see are refused
//! here, with their sentence.

mod field;

use proc_macro2::TokenStream;
use syn::meta::ParseNestedMeta;
use syn::{DeriveInput, LitStr, Result, Token};

use super::rule::Rule;
use super::{Container, Variant};

pub(crate) use field::fields;

/// A value after `=` or in parentheses, read and dropped: an attribute
/// that changes what is read, not what is sent.
fn pass(meta: &ParseNestedMeta) -> Result<()> {
    if meta.input.peek(Token![=]) {
        let _: Token![=] = meta.input.parse()?;
        let _: syn::Expr = meta.input.parse()?;
    } else if meta.input.peek(syn::token::Paren) {
        let content;
        syn::parenthesized!(content in meta.input);
        let _: TokenStream = content.parse()?;
    }
    Ok(())
}

/// `rename = "x"` or `rename(serialize = "x", deserialize = "y")`: the
/// name serde sends, and the name it reads, when they are given.
fn names(meta: &ParseNestedMeta) -> Result<(Option<LitStr>, Option<LitStr>)> {
    if meta.input.peek(Token![=]) {
        let name: LitStr = meta.value()?.parse()?;
        return Ok((Some(name.clone()), Some(name)));
    }
    let (mut sent, mut read) = (None, None);
    meta.parse_nested_meta(|inner| {
        let value: LitStr = inner.value()?.parse()?;
        if inner.path.is_ident("serialize") {
            sent = Some(value);
        } else if inner.path.is_ident("deserialize") {
            read = Some(value);
        }
        Ok(())
    })?;
    Ok((sent, read))
}

/// The same, as `rename_all` rules.
fn rules(meta: &ParseNestedMeta) -> Result<(Option<Rule>, Option<Rule>)> {
    let (sent, read) = names(meta)?;
    Ok((
        sent.map(|l| Rule::parse(&l)).transpose()?,
        read.map(|l| Rule::parse(&l)).transpose()?,
    ))
}

/// The option's name (`rename`), empty for a path of several segments.
fn name_of(meta: &ParseNestedMeta) -> String {
    meta.path
        .get_ident()
        .map(|i| i.to_string())
        .unwrap_or_default()
}

/// The description: `#[schema(description = "…")]`, else the doc comment.
fn description(attrs: &[syn::Attribute], given: Option<String>) -> Option<String> {
    given.or_else(|| crate::util::doc(attrs))
}

/// The attribute an option is read in.
enum In {
    Serde,
    Schema,
}

/// Each option of the `#[serde(..)]` and `#[schema(..)]` attributes in
/// `attrs`, in their order, given to `each`; the first error stops.
fn read_attrs(
    attrs: &[syn::Attribute],
    mut each: impl FnMut(In, ParseNestedMeta) -> Result<()>,
) -> Result<()> {
    for attr in attrs {
        if attr.path().is_ident("serde") {
            attr.parse_nested_meta(|meta| each(In::Serde, meta))?;
        } else if attr.path().is_ident("schema") {
            attr.parse_nested_meta(|meta| each(In::Schema, meta))?;
        }
    }
    Ok(())
}

/// `#[schema(description = "…")]` on a type or a variant (`on`), the only
/// option there.
fn described(meta: &ParseNestedMeta, on: &str) -> Result<String> {
    if meta.path.is_ident("description") {
        Ok(meta.value()?.parse::<LitStr>()?.value())
    } else {
        Err(meta.error(format!(
            "unknown `#[schema(..)]` option `{}` on {on}: expected `description`",
            name_of(meta)
        )))
    }
}

/// The type's attributes.
pub(crate) fn container(input: &DeriveInput) -> Result<Container> {
    let mut out = Container::default();
    let mut given = None;
    read_attrs(&input.attrs, |within, meta| match within {
        In::Serde => out.serde(&meta),
        In::Schema => {
            given = Some(described(&meta, "a type")?);
            Ok(())
        }
    })?;
    out.description = description(&input.attrs, given);
    Ok(out)
}

impl Container {
    /// One option of `#[serde(..)]` on the type.
    fn serde(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        match name_of(meta).as_str() {
            "rename" => self.rename = names(meta)?.0.map(|l| l.value()),
            "rename_all" => (self.rename_all, self.read_rename_all) = rules(meta)?,
            "rename_all_fields" => {
                (self.rename_all_fields, self.read_rename_all_fields) = rules(meta)?
            }
            "default" => {
                self.default = true;
                pass(meta)?;
            }
            "deny_unknown_fields" => self.deny_unknown = true,
            "from" | "try_from" => {
                let lit: LitStr = meta.value()?.parse()?;
                self.from = Some(lit.parse()?);
            }
            "tag" => self.tag = Some(meta.value()?.parse()?),
            "content" => self.content = Some(meta.value()?.parse()?),
            "untagged" => self.untagged = true,
            "transparent" => self.transparent = true,
            "into" => {
                let lit: LitStr = meta.value()?.parse()?;
                self.into = Some(lit.parse()?);
            }
            name @ ("remote" | "variant_identifier" | "field_identifier") => {
                return Err(meta.error(format!(
                    "`#[serde({name})]`: the derive cannot see what is sent; \
                     implement `zeste::api::openapi::JsonSchema` by hand"
                )));
            }
            _ => pass(meta)?,
        }
        Ok(())
    }
}

/// A variant's attributes.
pub(super) fn variant(v: &syn::Variant) -> Result<Variant> {
    let mut out = Variant::default();
    let mut given = None;
    read_attrs(&v.attrs, |within, meta| match within {
        In::Serde => out.serde(&meta),
        In::Schema => {
            given = Some(described(&meta, "a variant")?);
            Ok(())
        }
    })?;
    out.description = description(&v.attrs, given);
    Ok(out)
}

impl Variant {
    /// One option of `#[serde(..)]` on a variant.
    fn serde(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        match name_of(meta).as_str() {
            "rename" => {
                let (sent, read) = names(meta)?;
                self.rename = sent.map(|l| l.value());
                self.read_rename = read.map(|l| l.value());
            }
            "rename_all" => (self.rename_all, self.read_rename_all) = rules(meta)?,
            "skip" => {
                self.skip = true;
                self.skip_read = true;
            }
            "skip_serializing" => self.skip = true,
            "skip_deserializing" => self.skip_read = true,
            "untagged" => self.untagged = true,
            "alias" => self.aliases.push(meta.value()?.parse::<LitStr>()?.value()),
            name @ ("serialize_with" | "with") => {
                return Err(meta.error(format!(
                    "`#[serde({name})]` writes this variant as its function does, which \
                     the derive cannot read: implement `zeste::api::openapi::JsonSchema` by hand"
                )));
            }
            _ => pass(meta)?,
        }
        Ok(())
    }
}
