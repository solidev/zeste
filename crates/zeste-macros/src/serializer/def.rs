//! The struct into a [`SerializerDef`]: its `#[serializer(..)]`
//! (`args.rs`), its doc comment, its fields one by one (`field.rs`).
//!
//! The mistakes found here are those of one attribute; `check.rs` finds
//! the others, once every field is read.

use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Fields, Result};

use super::field::parse_field;
use super::{SerializerArgs, SerializerDef};

impl SerializerDef {
    /// Reads the struct: a struct of named fields, with a model.
    pub(super) fn parse(input: &DeriveInput) -> Result<SerializerDef> {
        let Data::Struct(data) = &input.data else {
            return Err(Error::new(
                input.span(),
                "Serializer can only be derived on a struct",
            ));
        };
        let Fields::Named(fields) = &data.fields else {
            return Err(Error::new(input.span(), "Serializer needs named fields"));
        };
        let mut args = SerializerArgs::parse(&input.attrs)?;
        let model = args
            .model
            .take()
            .ok_or_else(|| Error::new(input.ident.span(), "missing #[serializer(model = …)]"))?;
        Ok(SerializerDef {
            ident: input.ident.clone(),
            vis: input.vis.clone(),
            model,
            args,
            doc: crate::util::doc(&input.attrs),
            fields: fields
                .named
                .iter()
                .map(parse_field)
                .collect::<Result<_>>()?,
        })
    }
}
