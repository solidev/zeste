//! `#[derive(Parameters)]` and `#[derive(ParamValue)]`: typed query
//! parameters (see `zeste_api::parameters`).
//!
//! [`expand`] reads the struct into a [`ParametersDef`] (`parse.rs`: its
//! `#[parameters(..)]`, each field's `#[parameter(..)]` and the mistakes
//! one field shows), then writes it (`emit.rs`); `value.rs` holds
//! `#[derive(ParamValue)]`, an enum of the values one parameter takes.

mod emit;
mod parse;
mod value;

use proc_macro2::TokenStream;
use syn::{Expr, Ident, LitStr, Path, Result, Type};

pub use value::expand_value;

/// `#[derive(Parameters)]`: the struct read, then its `impl Parameters`
/// and the check of its readers written.
pub fn expand(input: syn::DeriveInput) -> Result<TokenStream> {
    crate::dates::refuse_chrono(&input)?;
    Ok(ParametersDef::parse(&input)?.emit())
}

/// A struct of parameters, as its derive reads it.
struct ParametersDef {
    /// The struct's name.
    name: Ident,
    /// `read_by(..)`: the resources and views said to read them.
    read_by: Vec<Path>,
    /// `on(..)`: the operations they are read on.
    on: Vec<LitStr>,
    params: Vec<Param>,
}

/// One field: a query parameter.
struct Param {
    ident: Ident,
    /// Its name in the query string, then its aliases.
    names: Vec<LitStr>,
    /// The doc comment, or `#[parameter(description = "…")]`.
    description: Option<String>,
    /// The field's type.
    ty: Type,
    read: Read,
}

/// How a parameter is read.
enum Read {
    /// `present`: whether it is in the query string, whatever its value.
    Present,
    /// An `Option` of this type: `None` when it is not sent.
    Optional(Type),
    /// `default`, or `default = …`: its value when it is not sent.
    Default(Option<Expr>),
}
