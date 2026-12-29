//! A model's relations: each one's hop, a static the paths cross
//! (`STATION_REGION`; a `Link` typed by its two ends for a many-to-many),
//! its `RelationDef` for the schema, its method on the path and on the
//! model. And the relation given back to the other model (`reverse = …`
//! of a key, of a many-to-many): the other model's crate cannot name this
//! one, so the relation walked from there is declared here, as two traits
//! to bring into scope.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::Ident;

use crate::model::{ModelDef, Relation, RelationKind};

/// The relations' hops, each followed by what it gives back, if any.
pub(super) fn hops(model: &ModelDef) -> TokenStream {
    let hops = model.relations.iter().map(|relation| {
        let (hop, back) = (hop(model, relation), back(model, relation));
        quote!(#hop #back)
    });
    quote!(#(#hops)*)
}

/// The schema's `RelationDef`s: each hop, and the name of the relation
/// given back.
pub(super) fn defs(model: &ModelDef) -> Vec<TokenStream> {
    let defs = model.relations.iter().map(|relation| {
        let hop_value = hop_value(model, relation);
        let back = match &relation.back {
            Some(back) => {
                let back = back.to_string();
                quote!(::core::option::Option::Some(#back))
            }
            None => quote!(::core::option::Option::None),
        };
        quote!(::zeste::query::RelationDef { hop: #hop_value, back: #back })
    });
    defs.collect()
}

/// Each relation's method on the model's path. What crossing it does to a
/// value's absence: a nullable key may lead nowhere, a relation to many
/// to no row.
pub(super) fn path_methods(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let methods = model.relations.iter().map(|relation| {
        let (name, target, hop) = (&relation.name, &relation.model, hop_name(model, relation));
        let along = match &relation.kind {
            RelationKind::Fk {
                nullable: false, ..
            } => quote!(N),
            RelationKind::Fk { nullable: true, .. } => quote!(<N as #q::Nullity>::OrNull),
            RelationKind::Reverse { .. } | RelationKind::M2m { .. } => {
                quote!(<N as #q::Nullity>::OrMany)
            }
        };
        let doc = format!(
            "The relation `{name}`, along this path: the related model's path, its columns \
             joined."
        );
        quote! {
            #[doc = #doc]
            pub fn #name(&self) -> <#target as #q::Navigable>::Path<#along> {
                <#target as #q::Navigable>::at(self.0.hop(&#hop))
            }
        }
    });
    quote!(#(#methods)*)
}

/// Each relation's method on the model: the same from its root.
pub(super) fn root_methods(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let ident = &model.ident;
    let path_struct = format_ident!("{ident}Path");
    let methods = model.relations.iter().map(|relation| {
        let (name, target) = (&relation.name, &relation.model);
        let at_root = match &relation.kind {
            RelationKind::Fk {
                nullable: false, ..
            } => quote!(#q::NotNull),
            RelationKind::Fk { nullable: true, .. } => quote!(#q::Null),
            RelationKind::Reverse { .. } | RelationKind::M2m { .. } => quote!(#q::Many),
        };
        let doc = format!(
            "The relation `{name}`, from the table's root: the related model's path, to \
             filter or select on its columns."
        );
        quote! {
            #[doc = #doc]
            pub fn #name() -> <#target as #q::Navigable>::Path<#at_root> {
                #path_struct::root().#name()
            }
        }
    });
    quote!(#(#methods)*)
}

/// The name of a relation's static: `STATION_REGION`.
fn hop_name(model: &ModelDef, relation: &Relation) -> Ident {
    let name = format!("{}_{}", model.ident, relation.name).to_uppercase();
    Ident::new(&name, Span::call_site())
}

/// A relation's `Hop`: from which column, to which table and column.
fn hop_value(model: &ModelDef, relation: &Relation) -> TokenStream {
    let q = quote!(::zeste::query);
    let (pk, target) = (&model.pk, &relation.model);
    let name_str = relation.name.to_string();
    let (from_col, to_col, kind) = match &relation.kind {
        RelationKind::Fk { column, nullable } => (
            quote!(#column),
            quote!(<#target as #q::Model>::PK),
            quote!(#q::HopKind::Fk { nullable: #nullable }),
        ),
        RelationKind::Reverse { fk } => (quote!(#pk), quote!(#fk), quote!(#q::HopKind::Reverse)),
        RelationKind::M2m { through, from, to } => (
            quote!(#pk),
            quote!(<#target as #q::Model>::PK),
            quote!(#q::HopKind::M2m {
                through: #through,
                through_from: #from,
                through_to: #to,
            }),
        ),
    };
    quote! {
        #q::Hop {
            name: #name_str,
            from_col: #from_col,
            to_table: <#target as #q::Model>::TABLE,
            to_col: #to_col,
            kind: #kind,
        }
    }
}

/// A relation's static; a many-to-many is typed by its two ends.
fn hop(model: &ModelDef, relation: &Relation) -> TokenStream {
    let q = quote!(::zeste::query);
    let (ident, vis, target) = (&model.ident, &model.vis, &relation.model);
    let hop = hop_name(model, relation);
    let hop_value = hop_value(model, relation);
    let hop_doc = format!("The relation `{ident}::{}`.", relation.name);
    match &relation.kind {
        RelationKind::M2m { .. } => quote! {
            #[doc = #hop_doc]
            #vis static #hop: #q::Link<#ident, #target> =
                #q::Link::new_unchecked(#hop_value);
        },
        _ => quote! {
            #[doc = #hop_doc]
            #vis static #hop: #q::Hop = #hop_value;
        },
    }
}

/// The relation given back to the target (`reverse = …`): its hop, and
/// the traits that give the target and its path the method. A reverse
/// relation gives nothing back: the key's model has its relation, or one
/// declared apart (`zeste::relations!`).
fn back(model: &ModelDef, relation: &Relation) -> TokenStream {
    let q = quote!(::zeste::query);
    let Some(back) = &relation.back else {
        return TokenStream::new();
    };
    let (ident, vis, name, target) = (&model.ident, &model.vis, &relation.name, &relation.model);
    let (table, pk) = (&model.table, &model.pk);
    let path_struct = format_ident!("{ident}Path");
    // The target's path type, through the target itself: only the model
    // has to be in scope, wherever it comes from.
    let target_path = quote!(<#target as #q::Navigable>::Path<N>);
    let back_str = back.to_string();
    let (back_from, back_to, back_kind) = match &relation.kind {
        // This model holds the key: the target gets a reverse relation.
        RelationKind::Fk { column, .. } => (
            quote!(<#target as #q::Model>::PK),
            quote!(#column),
            quote!(#q::HopKind::Reverse),
        ),
        RelationKind::Reverse { .. } => return TokenStream::new(),
        // The same link table, walked the other way: from the target's
        // key, through `to` then `from`, to this model.
        RelationKind::M2m { through, from, to } => (
            quote!(<#target as #q::Model>::PK),
            quote!(#pk),
            quote!(#q::HopKind::M2m {
                through: #through,
                through_from: #to,
                through_to: #from,
            }),
        ),
    };
    let (back_along, back_root) = (quote!(<N as #q::Nullity>::OrMany), quote!(#q::Many));
    let target_ident = &target.segments.last().expect("a model").ident;
    let camel = crate::model::camel(&back_str);
    let on_model = format_ident!("{target_ident}{camel}");
    let on_path = format_ident!("{target_ident}Path{camel}");
    let back_hop = Ident::new(
        &format!("{ident}_{name}_back").to_uppercase(),
        Span::call_site(),
    );
    let doc = format!(
        "`{target_ident}::{back_str}()`: the relation `{ident}::{name}` walked from \
         `{target_ident}`, which is declared here."
    );
    let back_hop_value = quote! {
        #q::Hop {
            name: #back_str,
            from_col: #back_from,
            to_table: #table,
            to_col: #back_to,
            kind: #back_kind,
        }
    };
    let (back_type, back_value) = match &relation.kind {
        RelationKind::M2m { .. } => (
            quote!(#q::Link<#target, #ident>),
            quote!(#q::Link::new_unchecked(#back_hop_value)),
        ),
        _ => (quote!(#q::Hop), back_hop_value),
    };
    quote! {
        #[doc = #doc]
        #vis static #back_hop: #back_type = #back_value;

        #[doc = #doc]
        #vis trait #on_model {
            fn #back() -> #path_struct<#back_root>;
        }
        impl #on_model for #target {
            fn #back() -> #path_struct<#back_root> {
                #path_struct::via(#q::Prefix::root::<#target>().hop(&#back_hop))
            }
        }

        #[doc = #doc]
        #vis trait #on_path<N: #q::Nullity> {
            fn #back(&self) -> #path_struct<#back_along>;
        }
        impl<N: #q::Nullity> #on_path<N> for #target_path {
            fn #back(&self) -> #path_struct<#back_along> {
                #path_struct::via(self.__prefix().hop(&#back_hop))
            }
        }
    }
}
