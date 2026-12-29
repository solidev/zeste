//! A struct's keys, as serde writes them, and what reading each gives.

use syn::{Error, Fields, Result, Type};

use crate::schema::{Container, Field};

/// How a key is read when it is missing.
pub(super) enum Missing {
    /// A required key: there, when the object is (`key`).
    Never,
    /// `#[serde(default)]` on a type whose default SQL knows (`key_or`).
    Default,
    /// An `Option`'s, or a default SQL does not know (`key_null`).
    Null,
}

/// One key of the struct.
pub(super) enum Key {
    /// A key of the object: its method, its name in the JSON, its type.
    Key {
        method: syn::Ident,
        name: String,
        ty: Type,
        missing: Missing,
        doc: String,
    },
    /// `#[serde(flatten)]`: a struct whose keys are at this level.
    Flattened {
        method: syn::Ident,
        ty: Type,
        doc: String,
    },
}

/// What the type's attributes say that paths cannot follow: what it is
/// sent as is another type's.
pub(super) fn check_container(c: &Container) -> Result<()> {
    match &c.into {
        Some(into) => Err(Error::new_spanned(
            into,
            "`#[serde(into = ..)]` stores another type's JSON: JSON paths cannot follow it; \
             hold that type in the column",
        )),
        None => Ok(()),
    }
}

/// The keys of a struct with named fields, those serde writes.
pub(super) fn keys(fields: &Fields, c: &Container) -> Result<Vec<Key>> {
    let fields = crate::schema::parse_fields(fields, c.rename_all, c.read_rename_all)?;
    let mut keys = Vec::new();
    for f in fields.into_iter().filter(|f| !f.skip) {
        refuse_functions(&f)?;
        keys.push(key(f, c.default));
    }
    Ok(keys)
}

/// A field written or read by a function: what it stores is not known.
fn refuse_functions(f: &Field) -> Result<()> {
    match &f.by_function {
        Some((name, span)) => Err(Error::new(
            *span,
            format!(
                "`#[serde({name})]`: the JSON stored for this key is the function's, which JSON \
                 paths cannot follow; skip it (`#[serde(skip)]`) or store a type of its own"
            ),
        )),
        None => Ok(()),
    }
}

/// One field's key.
fn key(f: Field, all_default: bool) -> Key {
    let method = f
        .ident
        .clone()
        .unwrap_or_else(|| syn::Ident::new("_0", f.span));
    let doc = f
        .description
        .clone()
        .unwrap_or_else(|| format!("The key `{}`.", f.name));
    if f.flatten {
        return Key::Flattened {
            method,
            ty: f.ty,
            doc,
        };
    }
    let missing = match (f.default && !f.default_fn, f.default || all_default) {
        _ if crate::util::inner(&f.ty, "Option").is_some() => Missing::Never,
        (true, _) if sql_knows_default(&f.ty) => Missing::Default,
        (_, true) => Missing::Null,
        _ => Missing::Never,
    };
    Key::Key {
        method,
        name: f.name,
        ty: f.ty,
        missing,
        doc,
    }
}

/// A type whose default SQL knows (`JsonDefault`): a number, a boolean,
/// a text, a list, a map. Told by its name, its `JsonDefault` checked.
fn sql_knows_default(ty: &Type) -> bool {
    const KNOWN: [&str; 13] = [
        "i16", "i32", "i64", "f32", "f64", "bool", "String", "Decimal", "Vec", "BTreeSet",
        "HashSet", "BTreeMap", "HashMap",
    ];
    KNOWN
        .iter()
        .any(|name| crate::util::last_ident_is(ty, name))
}
