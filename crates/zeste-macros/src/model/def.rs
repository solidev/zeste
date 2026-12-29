//! The struct into a [`ModelDef`]: its fields one by one (`field.rs`),
//! then what the struct declares (`constraints.rs`). Errors come in the
//! order the attributes are read; the mistakes that need the whole model
//! are `check.rs`'s.

use proc_macro2::Span;
use quote::quote;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Fields, FieldsNamed, LitStr, Result};

use super::constraints::{parse_constraints, parse_struct_relations};
use super::{Column, ModelArgs, ModelDef, RelationKind};

/// The struct's named fields: a model is a struct with named fields, not
/// generic.
pub(super) fn named_fields(input: &DeriveInput) -> Result<&FieldsNamed> {
    let Data::Struct(data) = &input.data else {
        return Err(Error::new(
            input.span(),
            "Model can only be derived on a struct",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new(input.span(), "Model needs named fields"));
    };
    if !input.generics.params.is_empty() {
        return Err(Error::new(
            input.generics.span(),
            "a model cannot be generic",
        ));
    }
    Ok(fields)
}

impl ModelDef {
    /// Reads the fields, then the struct's relations and constraints.
    pub(super) fn parse(
        input: &DeriveInput,
        fields: &FieldsNamed,
        mut args: ModelArgs,
        table: LitStr,
    ) -> Result<Self> {
        let pk = args
            .pk
            .take()
            .unwrap_or_else(|| LitStr::new("id", Span::call_site()));
        let mut model = ModelDef {
            ident: input.ident.clone(),
            vis: input.vis.clone(),
            args,
            table,
            pk,
            columns: Vec::new(),
            relations: Vec::new(),
            declared: Vec::new(),
            by_table: Vec::new(),
            indexes: Vec::new(),
            uniques: Vec::new(),
            checks: Vec::new(),
            spatial: Vec::new(),
            declared_uniques: Vec::new(),
        };
        for field in &fields.named {
            model.add_field(field)?;
        }
        model.relations.extend(parse_struct_relations(input)?);
        let known: Vec<String> = model
            .columns
            .iter()
            .map(|c: &Column| c.name.clone())
            .collect();
        let types: Vec<(String, syn::Type)> = model
            .columns
            .iter()
            .map(|c: &Column| (c.name.clone(), c.value_type.clone()))
            .collect();
        let constraints = parse_constraints(input, &known, &types)?;
        model.indexes.extend(constraints.indexes);
        // GeoDjango's `spatial_index=True`: a GiST index on each
        // geographic column the struct does not index itself.
        let defaults = model
            .spatial
            .iter()
            .filter(|c| !constraints.gist.contains(c));
        let defaults: Vec<_> = defaults.map(|c| super::spatial::default_index(c)).collect();
        model.indexes.extend(defaults);
        (model.uniques, model.checks) = (constraints.uniques, constraints.checks);
        model.declared_uniques = constraints.declared;
        model.declare_reverses();
        Ok(model)
    }

    /// The relations held by their target's key, for `zeste check` to find
    /// that key.
    fn declare_reverses(&mut self) {
        // A table of grants says whose objects it grants: `zeste check`
        // warns of a cache shared on them.
        if let Some(target) = self.args.grants.as_ref().and_then(|g| g.target()) {
            self.declared.push(quote! {
                ::zeste::query::Declared::Grants {
                    target: <#target as ::zeste::query::Model>::TABLE,
                }
            });
        }
        for relation in &self.relations {
            if let RelationKind::Reverse { fk } = &relation.kind {
                let (name, target) = (relation.name.to_string(), &relation.model);
                self.declared.push(quote! {
                    ::zeste::query::Declared::Reverse {
                        name: #name,
                        table: <#target as ::zeste::query::Model>::TABLE,
                        column: #fk,
                    }
                });
            }
        }
    }
}
