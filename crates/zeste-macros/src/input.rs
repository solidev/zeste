//! `#[derive(Input)]`: a struct as the body of a write (a creation, an
//! update), read from JSON, checked field by field, then turned into the
//! model's `Insert` and `Update`.
//!
//! [`expand`] parses, then writes:
//!
//! - `def.rs`: the struct into an [`InputDef`]: `#[input(..)]` on the
//!   struct, its fields through `field.rs` (a field's `#[input(..)]` and the
//!   mistakes one field can make), then the `unique(..)` sets, which name
//!   fields;
//! - `emit.rs`: the generated items, in order, one file per concern in
//!   `emit/`.
//!
//! Every field is an `Option`: `None` when the request does not send it,
//! which a partial update (`PATCH`) leaves as it is.

mod def;
mod emit;
mod field;

use proc_macro2::TokenStream;
use syn::ext::IdentExt;
use syn::{DeriveInput, Expr, Ident, Lit, LitInt, LitStr, Path, Result, Type, Visibility};

/// `#[derive(Input)]`: the struct parsed (with each field's mistakes),
/// then its items written.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    crate::dates::refuse_chrono(&input)?;
    let def = InputDef::parse(&input)?;
    Ok(emit::all(&def))
}

/// An input, as its derive reads it: what every generated item is written
/// from.
struct InputDef {
    /// The struct's name.
    ident: Ident,
    /// The struct's visibility, given to its `…Field` enum.
    vis: Visibility,
    /// `model = …`: the model it writes.
    model: Path,
    /// `validate = function`: the check across fields, run once every
    /// field is read.
    validate: Option<Path>,
    fields: Vec<InputField>,
    /// Each `unique(..)`: the fields (indexes in `fields`) no two rows have
    /// the same values of together.
    unique: Vec<Vec<usize>>,
    /// `generated(..)`, which `#[zeste::input]` writes: the fields it
    /// generated from the model's columns, which a behaviour must not write.
    generated: Vec<Ident>,
}

/// One field of an input: what its type and `#[input(..)]` say.
struct InputField {
    ident: Ident,
    /// The field's type, as written: `Option<T>` or `Option<Option<T>>`.
    ty: Type,
    /// `T`, the value sent.
    value: Type,
    /// `Option<Option<T>>`: the column takes null.
    nullable: bool,
    /// Its name in the body: `name = "…"`, or the field's.
    json: String,
    /// The model's column it writes: `column = …`, or the field's name (with
    /// a `_` after a raw identifier, the model's method for it).
    column: Ident,
    /// `column = …` is written.
    column_given: bool,
    /// Not required on a creation (`optional`, or `m2m`).
    optional: bool,
    allow_blank: bool,
    /// Text is read as it is sent, spaces around it kept.
    keep_spaces: bool,
    /// Read, not written in a column (`skip`, or `m2m`).
    skip: bool,
    choices: Vec<LitStr>,
    /// `fk`: the key the model's column says (`Some(None)`); `fk = Model`:
    /// that model's (`Some(Some(Model))`); none, or `fk = false`: not
    /// checked by the input (`None`).
    fk: Option<Option<Path>>,
    /// `m2m = HOP`: the keys of the hop's targets, written in its link
    /// table.
    m2m: Option<Path>,
    /// What a creation writes when the field is not sent; a nullable
    /// field's default is a value of its column, not null (Django's
    /// `default=` on a column that also takes NULL).
    default: Option<Expr>,
    max_length: Option<LitInt>,
    /// `format = "email"`: what its text or number is.
    format: Option<crate::limits::Format>,
    min: Option<Lit>,
    max: Option<Lit>,
    /// `validate = function`: the value's own check.
    validate: Option<Path>,
    /// `normalize = function`: what a text becomes once read.
    normalize: Option<Path>,
    /// `description = "…"`: the OpenAPI description.
    description: Option<LitStr>,
    /// `folder = "…"`: where an upload is stored.
    folder: Option<LitStr>,
    /// The field's doc comment.
    doc: Option<String>,
}

impl InputField {
    /// The column's name as the model stores it: without the `_` a raw
    /// identifier's method takes.
    fn column_name(&self) -> String {
        let column = self.column.unraw().to_string();
        column.strip_suffix('_').unwrap_or(&column).to_owned()
    }
}

impl InputDef {
    /// The fields written in a column: all but `skip` (and `m2m`).
    fn written(&self) -> impl Iterator<Item = &InputField> {
        self.fields.iter().filter(|f| !f.skip)
    }
}
