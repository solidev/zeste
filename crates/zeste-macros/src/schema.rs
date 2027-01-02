//! `#[derive(JsonSchema)]`: the OpenAPI schema of a struct or an enum of
//! the application, as serde sends it.
//!
//! The derive reads serde's attributes that change what is sent
//! (`rename`, `rename_all`, `skip`, `skip_serializing_if`, `flatten`,
//! `tag`, `content`, `untagged`, `transparent`, `into`), passes over those
//! that only change what is read (`default`, `alias`, …), and refuses
//! those whose output it cannot see (`serialize_with`, `with`, `getter`
//! without `#[schema(as = T)]`; `remote`, the identifiers). What the JSON
//! looks like is decided at run time by `zeste::api::openapi::derive`, from
//! the parts this writes.
//!
//! - `rule.rs`: serde's `rename_all` rules, and the names they give;
//! - `parse.rs`: the attributes of the type, a variant, and a field
//!   (`parse/field.rs`);
//! - `build.rs`: the schema's body, as sent or as read: a struct's there,
//!   an enum's in `build/enumeration.rs`;
//! - `checks.rs`: the body of `check`, what its fields' limits refuse of
//!   what was sent;
//! - `emit.rs`: the `impl JsonSchema` (and `ObjectSchema`) of the type.

mod build;
mod checks;
mod emit;
mod parse;
mod rule;

pub(crate) use parse::{container as parse_container, fields as parse_fields};

use proc_macro2::{Span, TokenStream};
use syn::{DeriveInput, LitStr, Result, Type};

use build::build;
use parse::container;
use rule::Rule;

/// What the container's attributes say: the derive's parsed type, read by
/// `build.rs` on each side.
#[derive(Default)]
pub(crate) struct Container {
    /// `rename`: the name a tagged struct gives its tag.
    pub(crate) rename: Option<String>,
    /// `rename_all`: its fields' (a struct's) or variants' (an enum's)
    /// names on the wire.
    pub(crate) rename_all: Option<Rule>,
    /// `rename_all_fields`: the names of the fields of every variant.
    pub(crate) rename_all_fields: Option<Rule>,
    /// The same, as serde reads them.
    pub(crate) read_rename_all: Option<Rule>,
    pub(crate) read_rename_all_fields: Option<Rule>,
    /// `tag = "…"`: internally tagged, or adjacently with `content`.
    pub(crate) tag: Option<LitStr>,
    pub(crate) content: Option<LitStr>,
    pub(crate) untagged: bool,
    /// `transparent`: sent as its one field.
    pub(crate) transparent: bool,
    /// `into = "T"`: sent as `T`.
    pub(crate) into: Option<Type>,
    /// `from` or `try_from`: the type serde reads.
    pub(crate) from: Option<Type>,
    /// `default`: every field may be absent when read.
    pub(crate) default: bool,
    /// `deny_unknown_fields`: no other key is read.
    pub(crate) deny_unknown: bool,
    /// `#[schema(description = "…")]`, else the doc comment.
    pub(crate) description: Option<String>,
}

/// What a field's attributes say.
pub(crate) struct Field {
    /// Its name on the wire (a named field's).
    pub(crate) name: String,
    /// Its name as serde reads it.
    pub(crate) read_name: String,
    /// `alias`: the other names serde reads it under.
    pub(crate) aliases: Vec<String>,
    /// `max_length`, `min`, `format`…: what its value may be.
    pub(crate) limits: crate::limits::Limits,
    /// `skip`, `skip_deserializing`: not read.
    pub(crate) skip_read: bool,
    /// `default`: may be absent when read.
    pub(crate) default: bool,
    /// `default = "f"`: read as a function gives it.
    pub(crate) default_fn: bool,
    /// `serialize_with`, `with`, `getter` or `deserialize_with`, and
    /// where it is written: what JSON paths cannot follow.
    pub(crate) by_function: Option<(String, Span)>,
    /// Its doc comment's or the description's place: the field's ident.
    pub(crate) ident: Option<syn::Ident>,
    /// Its type, as written.
    pub(crate) ty: Type,
    /// `#[schema(as = T)]`.
    pub(crate) as_ty: Option<Type>,
    /// `skip`, `skip_serializing`: not sent.
    pub(crate) skip: bool,
    /// `skip_serializing_if`: may be absent; `Option::is_none` on an
    /// `Option<T>` makes it `T` when present.
    pub(crate) skip_if: Option<String>,
    /// `flatten`: its keys among the container's.
    pub(crate) flatten: bool,
    pub(crate) description: Option<String>,
    /// Its type's span: where a check of it points.
    pub(crate) span: Span,
}

/// What a variant's attributes say.
#[derive(Default)]
struct Variant {
    /// `rename`: its name on the wire, and as read.
    rename: Option<String>,
    /// `rename_all`: its fields' names, sent and read.
    rename_all: Option<Rule>,
    read_rename: Option<String>,
    /// `alias`: the other names serde reads it under.
    aliases: Vec<String>,
    read_rename_all: Option<Rule>,
    /// Not sent (`skip`, `skip_serializing`), not read.
    skip: bool,
    skip_read: bool,
    /// `untagged`: sent without its name, whatever the enum's tagging.
    untagged: bool,
    description: Option<String>,
}

/// What the type's schema is built from, one side of it.
struct Built {
    body: TokenStream,
    /// The types that must be sent as objects (flattened).
    objects: Vec<(Type, Span)>,
    /// Whether the type itself is sent as an object.
    is_object: bool,
    /// Whether its schema is a component of its own.
    named: bool,
}

/// `#[derive(JsonSchema)]`: the type's attributes parsed, its schema built
/// as sent and as read, then its `impl JsonSchema` written.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let c = container(&input)?;
    let sent = build(&input, &c, false)?;
    let read = build(&input, &c, true)?;
    let check = checks::check(&input, &c)?;
    Ok(emit::all(&input, &sent, &read, &check))
}
