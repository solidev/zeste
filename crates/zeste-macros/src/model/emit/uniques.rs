//! The enum of the model's uniques, `<Model>Unique` (`uniques.rs`'s
//! variants), with `impl Unique<Model>` and `impl By`: what an upsert
//! targets, and finds its row by.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::model::ModelDef;
use crate::model::uniques::variants;

/// `<Model>Unique`, `impl Unique<Model>`, and `impl By<M>` for every `M`
/// it is a unique of (that is, the model alone): another model's unique
/// is then told by `Unique`'s sentence.
pub(super) fn unique_enum(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let (ident, vis) = (&model.ident, &model.vis);
    let name = format_ident!("{ident}Unique");
    // `check::all` refused the errors already.
    let variants = variants(model).unwrap_or_default();
    let idents: Vec<_> = variants.iter().map(|v| &v.ident).collect();
    let docs = variants.iter().map(|v| {
        let on = v.columns.join(", ");
        match &v.condition {
            Some(condition) => format!("Unique `({on})` where `{}`.", condition.value()),
            None => format!("Unique `({on})`."),
        }
    });
    let columns = variants.iter().map(|v| {
        let columns = &v.columns;
        quote!(&[#(#columns),*])
    });
    let conditions = variants.iter().map(|v| match &v.condition {
        Some(condition) => quote!(::core::option::Option::Some(#condition)),
        None => quote!(::core::option::Option::None),
    });
    let nulls: Vec<bool> = variants.iter().map(|v| v.nulls_equal).collect();
    let doc = format!(
        "A unique of `{ident}`: what an upsert targets (`db.update_or_create(&row, {name}::…, &[…])`)."
    );
    let body = |values: Vec<TokenStream>| quote!(match self { #(#name::#idents => #values),* });
    let (columns, conditions) = (body(columns.collect()), body(conditions.collect()));
    let nulls = body(nulls.iter().map(|n| quote!(#n)).collect());
    quote! {
        #[doc = #doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #vis enum #name {
            #(#[doc = #docs] #idents),*
        }

        impl #q::Unique<#ident> for #name {
            #[allow(unreachable_code)]
            fn columns(self) -> &'static [&'static str] { #columns }
            #[allow(unreachable_code)]
            fn condition(self) -> ::core::option::Option<&'static str> { #conditions }
            #[allow(unreachable_code)]
            fn nulls_equal(self) -> bool { #nulls }
        }

        impl<__M: #q::Object> #q::By<__M> for #name where #name: #q::Unique<__M> {
            fn matched(self) -> #q::Match {
                #q::Match::unique::<__M>(self)
            }
        }
    }
}
