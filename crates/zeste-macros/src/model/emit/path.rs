//! The model's path type, `StationPath<N>`: where a query has got to,
//! ending at this model, `N` its nullity (whether a relation crossed may
//! have led nowhere, or to many rows). A method per column (a typed
//! `Path`) and per relation (the target's path), `any`, and the
//! aggregates over the rows at its end (`count`, `rows`, `filter`, `sum`,
//! `avg`, `min`, `max`, unless a column or a relation has the name). The
//! same columns and relations on the model itself, from its root:
//! `Station::name()`, with a tree's walks (`tree.rs`).

use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use super::{relations, tree};
use crate::model::ModelDef;

/// `.sum(..)`, `.avg(..)`, `.min(..)`, `.max(..)`, and the start of their
/// doc.
const AGGREGATES: [(&str, &str); 4] = [
    (
        "sum",
        "The sum of a column of these rows, null without rows.",
    ),
    (
        "avg",
        "The average of a column of these rows, null without rows.",
    ),
    (
        "min",
        "The smallest value of a column of these rows, null without rows.",
    ),
    (
        "max",
        "The largest value of a column of these rows, null without rows.",
    ),
];

/// The path struct, `ModelPath`, and its methods.
pub(super) fn path(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let (ident, vis) = (&model.ident, &model.vis);
    let path_struct = format_ident!("{ident}Path");
    let path_doc = format!("A path that ends at a `{ident}`.");
    let path_columns = columns(model);
    let path_relations = relations::path_methods(model);
    let aggregates = aggregates(model);
    quote! {
        #[doc = #path_doc]
        #[derive(Debug, Clone)]
        #vis struct #path_struct<N = #q::NotNull>(#q::Prefix, ::core::marker::PhantomData<N>);

        impl<N: #q::Nullity> #q::ModelPath for #path_struct<N> {
            type Model = #ident;
            type Nullity = N;
            fn __at(&self) -> &#q::Prefix {
                &self.0
            }
        }

        impl #path_struct {
            /// The path at the table's root: its columns are the row's own.
            pub fn root() -> Self {
                Self(#q::Prefix::root::<#ident>(), ::core::marker::PhantomData)
            }
        }

        impl<N: #q::Nullity> #path_struct<N> {
            /// The path reached through `prefix`, the joins a relation
            /// walks: what a relation's path method returns.
            pub fn via(prefix: #q::Prefix) -> Self {
                Self(prefix, ::core::marker::PhantomData)
            }
            /// Where this path has got to: for a relation another crate
            /// adds to this model.
            #[doc(hidden)]
            pub fn __prefix(&self) -> &#q::Prefix {
                &self.0
            }
            #path_columns
            #path_relations
            /// There is a row at the end of this path that matches the
            /// condition, written from that row.
            pub fn any(&self, f: impl FnOnce(&#path_struct) -> #q::Cond) -> #q::Cond {
                self.0.any(f(&#path_struct::root()))
            }
            #aggregates
        }
    }
}

/// The columns, relations and tree walks on the model, from its root.
pub(super) fn from_root(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let ident = &model.ident;
    let path_struct = format_ident!("{ident}Path");
    let root_columns = model.columns.iter().map(|c| {
        let (method, ty) = (&c.method, &c.path_type);
        let at_root = if c.schema.nullable {
            quote!(#q::Null)
        } else {
            quote!(#q::NotNull)
        };
        let doc = format!(
            "The column `{}`, from the table's root: a path to filter or select on.",
            c.name
        );
        let out = column_out(ty, &at_root);
        // A JSON column's root, built here: a type without paths is then
        // said once, at the column's type, not at this call.
        let name = &c.name;
        let body = match is_json(ty) {
            true => quote!(#q::JsonRoot::new(#path_struct::root().__prefix().col_as(#name))),
            false => quote!(#path_struct::root().#method()),
        };
        quote! {
            #[doc = #doc]
            pub fn #method() -> #out {
                #body
            }
        }
    });
    let root_relations = relations::root_methods(model);
    let tree = tree::methods(model);
    quote! {
        impl #ident {
            #(#root_columns)*
            #root_relations
            #tree
        }
    }
}

/// A column's method on the path: a key column is read with its prefix.
fn columns(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let methods = model.columns.iter().map(|c| {
        let (method, name, ty) = (&c.method, &c.name, &c.path_type);
        let along = if c.schema.nullable {
            quote!(<N as #q::Nullity>::OrNull)
        } else {
            quote!(N)
        };
        let path = match &c.key_prefix {
            Some(prefix) => quote!(self.0.key_col(#name, #prefix)),
            None => quote!(self.0.col_as(#name)),
        };
        let doc = format!("The column `{name}`, along this path.");
        let out = column_out(ty, &along);
        let path = match is_json(ty) {
            true => quote!(#q::JsonRoot::new(#path)),
            false => path,
        };
        quote! {
            #[doc = #doc]
            pub fn #method(&self) -> #out {
                #path
            }
        }
    });
    quote!(#(#methods)*)
}

/// `count`, `rows`, `filter`, then `.rows()`'s `sum`, `avg`, `min` and
/// `max`: each unless the model has its own of that name.
fn aggregates(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let ident = &model.ident;
    let path_struct = format_ident!("{ident}Path");
    let count = (!model.taken("count")).then(|| {
        quote! {
            /// How many rows are at the end of this path, for the current
            /// row of the query.
            pub fn count(&self) -> #q::Typed<i64> {
                self.0.count()
            }
        }
    });
    let rows = (!model.taken("rows")).then(|| {
        quote! {
            /// The rows at the end of this path, to aggregate for the
            /// current row of the query: `.rows().avg(|r| r.price())`.
            pub fn rows(&self) -> #q::Related<#path_struct> {
                #q::Related::new(self.0.clone(), #path_struct::root(), ::core::option::Option::None)
            }
        }
    });
    let filter = (!model.taken("filter")).then(|| {
        quote! {
            /// The rows at the end of this path that match the condition,
            /// written from that row, to aggregate for the current row of
            /// the query: `.filter(|r| r.status().eq("OK")).count()`.
            pub fn filter(
                &self,
                f: impl FnOnce(&#path_struct) -> #q::Cond,
            ) -> #q::Related<#path_struct> {
                #q::Related::new(self.0.clone(), #path_struct::root(), ::core::option::Option::None)
                    .filter(f)
            }
        }
    });
    let of_rows = AGGREGATES
        .into_iter()
        .filter(|(name, _)| !model.taken(name))
        .map(|(name, doc)| {
            let method = format_ident!("{name}");
            let doc = format!("{doc} `.rows().{name}(..)`.");
            let (bound, out) = match name {
                "sum" => (quote!(T: #q::Summable), quote!(#q::Typed<T::Sum, #q::Null>)),
                "avg" => (quote!(T: #q::Averaged), quote!(#q::Typed<T::Avg, #q::Null>)),
                _ => (quote!(T), quote!(#q::Typed<T, #q::Null>)),
            };
            quote! {
                #[doc = #doc]
                pub fn #method<#bound, V: #q::Operand<T>>(
                    &self,
                    f: impl FnOnce(&#path_struct) -> V,
                ) -> #out {
                    #q::Related::new(self.0.clone(), #path_struct::root(), ::core::option::Option::None)
                        .#method(f)
                }
            }
        });
    quote!(#count #rows #filter #(#of_rows)*)
}

/// A `Json` column (`Json<T>`): its function gives its node.
fn is_json(ty: &TokenStream) -> bool {
    syn::parse2::<syn::Type>(ty.clone()).is_ok_and(|t| crate::util::last_ident_is(&t, "Json"))
}

/// What a column's function returns: its path, or a JSON column's root
/// node, `T`'s node by `Deref`.
fn column_out(ty: &TokenStream, nullity: &TokenStream) -> TokenStream {
    let q = quote!(::zeste::query);
    match is_json(ty) {
        true => quote!(#q::JsonRoot<<#ty as #q::JsonColumn>::Inner, #nullity>),
        false => quote!(#q::Path<#ty, #nullity>),
    }
}
