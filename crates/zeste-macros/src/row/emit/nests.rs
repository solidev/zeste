//! `Nests<Model>`: where a row may be nested (`#[row(nested = …)]` in
//! another row). A row nests only where its columns are all written from
//! the path it is given; an `expr` written from the model's root
//! (`expr = Region::…`) would read the root's columns, so such a row nests
//! nowhere, and a trait written for it says which field, in its sentence.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::{Expr, Path};

use crate::row::{RowDef, Source};

/// `Nests<Model>`, or the trait no model has that refuses it.
pub(super) fn nests(row: &RowDef, model: &Path) -> TokenStream {
    let name = &row.ident;
    let rooted = row.fields.iter().find(|f| match &f.source {
        Source::Expr(expr) => !matches!(**expr, Expr::Closure(_)),
        _ => false,
    });
    let model_name = quote!(#model).to_string().replace(' ', "");
    let Some(field) = rooted else {
        return quote!(impl ::zeste::db::Nests<#model> for #name {});
    };
    let vis = &row.vis;
    let marker = format_ident!("__{}NotNested", name);
    let field_name = field.ident.unraw().to_string();
    let message = format!(
        "`{name}` cannot be nested: its field `{field_name}` is written from \
         `{model_name}`'s root (`expr = {model_name}::…`)"
    );
    let note = format!(
        "write `{field_name}` as a closure on the path the row is given, \
         `expr = |r| r.…`: written so, a row can be nested"
    );
    quote! {
        #[doc(hidden)]
        #[diagnostic::on_unimplemented(
            message = #message,
            label = "a row whose `expr` is written from its model's root",
            note = #note
        )]
        #vis trait #marker {}

        impl<__M: #marker> ::zeste::db::Nests<__M> for #name {}
    }
}
