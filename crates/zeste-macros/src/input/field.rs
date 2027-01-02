//! One field into an [`InputField`]: its type (an `Option`, twice for a
//! nullable column), its `#[input(..)]`, then the mistakes one field can
//! make, in the order they are looked for: `normalize` on what is not
//! text, an `m2m` that is no list of keys, `folder` on what is no upload,
//! a length on what is not text.

use quote::format_ident;
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Error, Ident, LitStr, Result};

use super::InputField;
use crate::util::{inner, is};

/// What a wrong form of `fk` is told.
const FK_FORMS: &str =
    "`fk` takes nothing (check the key), a model (`fk = Model`) or `false` (do not check it)";

/// `fk`: the key the model's column says (`Some(None)`); `fk = Model`:
/// that model's (`Some(Some(Model))`); `fk = false`: not checked (`None`,
/// as without the key: an override's `fk = false` wins over the model's
/// `fk`).
fn fk(meta: &syn::meta::ParseNestedMeta) -> Result<Option<Option<syn::Path>>> {
    if !meta.input.peek(syn::Token![=]) {
        return Ok(Some(None));
    }
    let value = meta.value()?;
    if !value.peek(syn::Lit) {
        return Ok(Some(Some(value.parse()?)));
    }
    match value.parse::<syn::Lit>()? {
        syn::Lit::Bool(b) if !b.value => Ok(None),
        other => Err(Error::new(other.span(), FK_FORMS)),
    }
}

impl InputField {
    /// Reads one field and refuses what it cannot be.
    pub(super) fn parse(field: &syn::Field) -> Result<Self> {
        let ident = field.ident.clone().expect("named field");
        let Some(sent) = inner(&field.ty, "Option") else {
            return Err(Error::new(
                field.ty.span(),
                "an input field is an Option: None when the request does not send it \
                 (Option<Option<T>> for a column that can be set to null)",
            ));
        };
        // `Option<Option<T>>`: the column is nullable.
        let (value, nullable) = match inner(sent, "Option") {
            Some(ty) => (ty.clone(), true),
            None => (sent.clone(), false),
        };
        let json = ident.unraw().to_string();
        let column = if ident.to_string().starts_with("r#") {
            format_ident!("{json}_")
        } else {
            ident.clone()
        };
        let mut input = InputField {
            ident,
            ty: field.ty.clone(),
            value,
            nullable,
            json,
            column,
            column_given: false,
            optional: false,
            allow_blank: false,
            keep_spaces: false,
            skip: false,
            choices: Vec::new(),
            fk: None,
            m2m: None,
            default: None,
            max_length: None,
            format: None,
            min: None,
            max: None,
            validate: None,
            normalize: None,
            description: None,
            folder: None,
            doc: crate::util::doc(&field.attrs),
        };
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("input")) {
            attr.parse_nested_meta(|meta| input.attribute(&meta))?;
        }
        input.check()?;
        Ok(input)
    }

    /// One key of `#[input(..)]`.
    fn attribute(&mut self, meta: &syn::meta::ParseNestedMeta) -> Result<()> {
        let key = |k: &str| meta.path.is_ident(k);
        if key("name") {
            self.json = meta.value()?.parse::<LitStr>()?.value();
        } else if key("column") {
            self.column = meta.value()?.call(Ident::parse_any)?;
            self.column_given = true;
        } else if key("description") {
            self.description = Some(meta.value()?.parse()?);
        } else if key("optional") {
            self.optional = true;
        } else if key("allow_blank") {
            self.allow_blank = true;
        } else if key("keep_spaces") {
            self.keep_spaces = true;
        } else if key("skip") {
            self.skip = true;
        } else if key("fk") {
            self.fk = fk(meta)?;
        } else if key("m2m") {
            self.m2m = Some(meta.value()?.parse()?);
        } else if key("choices") {
            let content;
            syn::parenthesized!(content in meta.input);
            self.choices = content
                .parse_terminated(<LitStr as syn::parse::Parse>::parse, syn::Token![,])?
                .into_iter()
                .collect();
        } else if key("default") {
            self.default = Some(meta.value()?.parse()?);
        } else if key("max_length") {
            self.max_length = Some(meta.value()?.parse()?);
        } else if key("format") {
            self.format = Some(crate::limits::Format::parse(meta)?);
        } else if key("min") {
            self.min = Some(meta.value()?.parse()?);
        } else if key("max") {
            self.max = Some(meta.value()?.parse()?);
        } else if key("validate") {
            self.validate = Some(meta.value()?.parse()?);
        } else if key("normalize") {
            self.normalize = Some(meta.value()?.parse()?);
        } else if key("folder") {
            self.folder = Some(meta.value()?.parse()?);
        } else {
            return Err(meta.error(
                "unknown key: expected `name`, `column`, `description`, `optional`, `default`, \
                 `allow_blank`, `keep_spaces`, `max_length`, `format`, `min`, `max`, `choices(..)`, \
                 `fk`, `m2m`, `skip`, `validate`, `normalize` or `folder`",
            ));
        }
        Ok(())
    }

    /// The mistakes of one field, in order; an `m2m` field becomes
    /// optional and is not written in a column.
    fn check(&mut self) -> Result<()> {
        if self.normalize.is_some() && !is(&self.value, "String") {
            return Err(Error::new(
                self.ident.span(),
                "`normalize` is for a text field",
            ));
        }
        // `m2m = HOP`: ids of the hop's targets, each must exist; written
        // in the link table, not a column.
        if self.m2m.is_some() {
            if inner(&self.value, "Vec").is_none()
                || self.nullable
                || self.fk.is_some()
                || self.default.is_some()
            {
                return Err(Error::new(
                    self.ident.span(),
                    "`m2m = …` is an `Option<Vec<…>>`, the keys of the targets: its own key \
                     check, no `fk` nor `default`",
                ));
            }
            self.skip = true;
            // Never required: a creation without it has no link.
            self.optional = true;
        }
        if let Some(folder) = &self.folder
            && !self.is_upload()
        {
            return Err(Error::new(
                folder.span(),
                "`folder` is for an `Upload` field",
            ));
        }
        if !is(&self.value, "String")
            && self.key_length().is_none()
            && (self.max_length.is_some() || self.allow_blank)
        {
            return Err(Error::new(
                self.ident.span(),
                "`max_length` and `allow_blank` are for String fields",
            ));
        }
        Ok(())
    }

    /// `Upload` or a path to it (`zeste::api::files::Upload`).
    pub(super) fn is_upload(&self) -> bool {
        matches!(&self.value, syn::Type::Path(p)
            if p.path.segments.last().is_some_and(|s| s.ident == "Upload"))
    }

    /// The length of a text key typed by its model (`OperatorId`), not
    /// text in Rust: `max_length` on it is checked on its text.
    pub(super) fn key_length(&self) -> Option<&syn::LitInt> {
        self.max_length
            .as_ref()
            .filter(|_| !self.allow_blank && crate::util::names_a_key(&self.value))
    }
}
