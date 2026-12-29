//! The struct into an [`InputDef`]: `#[input(..)]` on the struct, its
//! fields one by one (`field.rs`), then the `unique(..)` sets, whose names
//! must be fields written in a column. Errors come in that order.

use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Fields, Ident, Path, Result};

use super::{InputDef, InputField};

impl InputDef {
    /// Reads the struct: a struct with named fields and a model.
    pub(super) fn parse(input: &DeriveInput) -> Result<Self> {
        let Data::Struct(data) = &input.data else {
            return Err(Error::new(
                input.span(),
                "Input can only be derived on a struct",
            ));
        };
        let Fields::Named(fields) = &data.fields else {
            return Err(Error::new(input.span(), "Input needs named fields"));
        };
        let args = InputArgs::parse(input)?;
        let model = args
            .model
            .ok_or_else(|| Error::new(input.ident.span(), "missing #[input(model = …)]"))?;
        let fields = fields
            .named
            .iter()
            .map(InputField::parse)
            .collect::<Result<Vec<_>>>()?;
        let unique = args
            .unique
            .iter()
            .map(|set| unique_set(&fields, set))
            .collect::<Result<_>>()?;
        Ok(InputDef {
            ident: input.ident.clone(),
            vis: input.vis.clone(),
            model,
            validate: args.validate,
            fields,
            unique,
            generated: args.generated,
        })
    }
}

/// `#[input(model = …, validate = function, unique(a, b))]` on the struct.
#[derive(Default)]
struct InputArgs {
    model: Option<Path>,
    validate: Option<Path>,
    unique: Vec<Vec<Ident>>,
    /// `generated(..)`: hidden, written by `#[zeste::input]`.
    generated: Vec<Ident>,
}

impl InputArgs {
    /// Reads every `#[input(..)]` on the struct.
    fn parse(input: &DeriveInput) -> Result<Self> {
        let mut args = InputArgs::default();
        for attr in input.attrs.iter().filter(|a| a.path().is_ident("input")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("model") {
                    args.model = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("validate") {
                    args.validate = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("unique") {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    let fields = content.parse_terminated(Ident::parse_any, syn::Token![,])?;
                    args.unique.push(fields.into_iter().collect());
                } else if meta.path.is_ident("generated") {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    let fields = content.parse_terminated(Ident::parse_any, syn::Token![,])?;
                    args.generated.extend(fields);
                } else {
                    return Err(
                        meta.error("unknown key: expected `model`, `validate` or `unique(..)`")
                    );
                }
                Ok(())
            })?;
        }
        Ok(args)
    }
}

/// The fields a `unique(..)` names, by their index: each one a field
/// written in a column.
fn unique_set(fields: &[InputField], set: &[Ident]) -> Result<Vec<usize>> {
    set.iter()
        .map(|name| {
            fields
                .iter()
                .position(|f| !f.skip && f.ident == *name)
                .ok_or_else(|| {
                    Error::new(
                        name.span(),
                        format!("`unique(..)` names fields of the input: `{name}` is not one"),
                    )
                })
        })
        .collect()
}
