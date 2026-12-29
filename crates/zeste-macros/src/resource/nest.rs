//! `nested(..)` of `#[resource(..)]`: a nested form read (`parse_nest`),
//! then resolved once the resource is read (`forms`: its parent, its
//! name, refused when two have one), into the [`Form`]s `emit/nested.rs`
//! writes. Without zeste's feature `nested-routes`, `nested(..)` and
//! `flat` are refused with `unfeatured`'s sentence.

use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Error, LitStr, Path, Result};

use super::{Nest, ResourceDef};

/// A nested form, resolved: what its code is written from.
pub(super) struct Form<'a> {
    /// The `nested(..)` it is read from.
    pub(super) nest: &'a Nest,
    /// The parent resource (`under`, without its form).
    pub(super) parent: Path,
    /// The parent's form it is under, when `under` names one
    /// (`StationResource::in_region`).
    pub(super) under_form: Option<String>,
    /// Its name: `name = "…"`, or the parent's form and the segment.
    pub(super) name: String,
    /// Its part of the URL: the column without `_id`.
    pub(super) segment: String,
    /// The column that holds the parent's key.
    pub(super) column: String,
    /// Its routes are also served flat.
    pub(super) flat: bool,
}

/// What `nested(..)` and `flat` say without the feature.
pub(super) fn unfeatured(span: proc_macro2::Span) -> Error {
    Error::new(
        span,
        "nested routes need zeste's feature `nested-routes`: \
         `zeste = { version = \"…\", features = [\"nested-routes\"] }`",
    )
}

/// `nested(..)`'s keys.
pub(super) fn parse_nest(meta: &syn::meta::ParseNestedMeta) -> Result<Nest> {
    let span = meta.path.span();
    let (mut under, mut by, mut name, mut flat) = (None, None, None, None);
    meta.parse_nested_meta(|inner| {
        let key = |k: &str| inner.path.is_ident(k);
        if key("under") {
            under = Some(inner.value()?.parse::<Path>()?);
        } else if key("by") {
            by = Some(inner.value()?.parse::<syn::Ident>()?);
        } else if key("name") {
            name = Some(inner.value()?.parse::<LitStr>()?);
        } else if key("flat") {
            flat = Some(inner.value()?.parse::<syn::LitBool>()?);
        } else {
            return Err(inner.error(
                "unknown key: expected `under = ParentResource`, `by = column`, \
                 `name = \"…\"` or `flat = false`",
            ));
        }
        Ok(())
    })?;
    let under = under.ok_or_else(|| {
        Error::new(
            span,
            "`nested(..)` says its parent: `under = ParentResource` (or a form of it, \
             `under = ParentResource::name`)",
        )
    })?;
    let by = by.ok_or_else(|| {
        Error::new(
            span,
            "`nested(..)` says the column that holds the parent's key: `by = parent_id`",
        )
    })?;
    Ok(Nest {
        under,
        by,
        name,
        flat,
        span,
    })
}

/// The resource's nested forms, in order: `flat` without one is refused,
/// as are a form's name that is no Rust name, and two forms of one name.
pub(super) fn forms(resource: &ResourceDef) -> Result<Vec<Form<'_>>> {
    let name = &resource.name;
    let nests = &resource.args.nested;
    if nests.is_empty() {
        return match &resource.args.flat {
            Some(flat) => Err(Error::new(
                flat.span(),
                format!(
                    "`flat = {}` is for a resource that has nested forms: `{name}` has no \
                     `nested(..)`",
                    flat.value
                ),
            )),
            None => Ok(Vec::new()),
        };
    }
    let mut forms: Vec<Form> = Vec::new();
    for nest in nests {
        let form = Form::resolve(nest)?;
        if forms.iter().any(|f| f.name == form.name) {
            let form_name = &form.name;
            return Err(Error::new(
                nest.span,
                format!(
                    "two nested forms of `{name}` are named `{form_name}`: name one of them, \
                     `nested(name = \"…\", ..)`"
                ),
            ));
        }
        forms.push(form);
    }
    Ok(forms)
}

impl<'a> Form<'a> {
    /// One form: its parent and the parent's form, its name.
    fn resolve(nest: &'a Nest) -> Result<Form<'a>> {
        let column = nest.by.unraw().to_string();
        let segment = column.strip_suffix("_id").unwrap_or(&column).to_owned();
        // `StationResource::in_region`: a form of the parent; else the
        // parent itself.
        let last = nest
            .under
            .segments
            .last()
            .map(|s| s.ident.unraw().to_string());
        let under_form =
            last.filter(|last| last.starts_with(|c: char| c.is_lowercase() || c == '_'));
        let parent = match &under_form {
            Some(_) => parent(&nest.under)?,
            None => nest.under.clone(),
        };
        let name = match (&nest.name, &under_form) {
            (Some(given), _) => given_name(given)?,
            (None, Some(form)) => format!("{form}_{segment}"),
            (None, None) => segment.clone(),
        };
        Ok(Form {
            nest,
            parent,
            under_form,
            name,
            segment,
            column,
            flat: nest.flat.as_ref().is_none_or(|flat| flat.value),
        })
    }
}

/// `ParentResource` of `under = ParentResource::form`.
fn parent(under: &Path) -> Result<Path> {
    let mut parent = under.clone();
    parent.segments.pop();
    let pair = parent.segments.pop();
    if let Some(pair) = pair {
        parent.segments.push(pair.into_value());
    }
    if parent.segments.is_empty() {
        return Err(Error::new_spanned(
            under,
            "`under = …` names a resource, or a form of one: `ParentResource::name`",
        ));
    }
    Ok(parent)
}

/// `name = "…"`: a Rust name, for the form's constant is named so.
fn given_name(given: &LitStr) -> Result<String> {
    let value = given.value();
    if syn::parse_str::<syn::Ident>(&value).is_err() || value.starts_with("r#") {
        return Err(Error::new(
            given.span(),
            format!("`name = \"{value}\"`: a form's name is a Rust name (`in_region`)"),
        ));
    }
    Ok(value)
}

/// A name hashed (FNV-1a): the const parameter of `HasForm`, by which a
/// form is reached from another crate.
pub(super) fn form_hash(name: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
