//! The struct's attributes read into a [`ResourceDef`]: `#[resource(..)]`
//! (its keys in `args.rs`), each `#[rule(..)]`, `#[mode(..)]`,
//! `#[search(..)]` and `#[ordering(..)]`, in the order they are written;
//! then the ordering checked and the required keys taken.

use syn::{DeriveInput, Error, Result};

use super::args::parse_mode;
use super::{ResourceArgs, ResourceDef, parse_rule};

impl ResourceDef {
    /// The resource's attributes, read: an attribute's mistake is told at
    /// it, the first one met; a missing `model`, `path` or `out` at the
    /// struct's name.
    pub(super) fn parse(input: &DeriveInput) -> Result<ResourceDef> {
        let mut args = ResourceArgs::default();
        let mut rules = Vec::new();
        let mut modes = Vec::new();
        let mut search = Vec::new();
        let mut ordering = crate::sorting::OrderingSpec::default();
        for attr in &input.attrs {
            let path = attr.path();
            if path.is_ident("resource") {
                attr.parse_nested_meta(|meta| args.key(&meta))?;
            } else if path.is_ident("rule") {
                rules.push(parse_rule(attr)?);
            } else if path.is_ident("mode") {
                modes.push(parse_mode(attr)?);
            } else if path.is_ident("search") {
                search.extend(attr.parse_args::<crate::sorting::Searches>()?.0);
            } else if path.is_ident("ordering") {
                attr.parse_nested_meta(|meta| ordering.parse_key(&meta))?;
            }
        }
        ordering.check()?;
        let name = input.ident.clone();
        let missing =
            |what: &str| Error::new(name.span(), format!("missing #[resource({what} = …)]"));
        let model = args.model.take().ok_or_else(|| missing("model"))?;
        let path = args.path.take().ok_or_else(|| missing("path"))?;
        let out = args.out.take().ok_or_else(|| missing("out"))?;
        Ok(ResourceDef {
            name,
            model,
            path,
            out,
            args,
            rules,
            modes,
            search,
            ordering,
            description: crate::util::doc(&input.attrs),
        })
    }
}
