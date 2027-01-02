//! What a resource tells about itself: its description, title and `ONE`
//! (the OpenAPI document's tag and summaries), its exports, its options
//! for the plugins, and its typed parameters (`fn parameters`, which the
//! document lists, and `impl Declares` for each of `parameters(..)`: a
//! parameter read without being listed does not compile).

use proc_macro2::TokenStream;
use quote::quote;

use crate::resource::ResourceDef;

/// `DESCRIPTION` (its doc comment), `TITLE`, `ONE`, `MAIN`, `TOUCHES`,
/// `ANSWERS`, each when said.
pub(super) fn constants(def: &ResourceDef) -> TokenStream {
    let description = def
        .description
        .as_ref()
        .map(|doc| quote!(const DESCRIPTION: &'static str = #doc;));
    let title = def
        .args
        .title
        .as_ref()
        .map(|title| quote!(const TITLE: &'static str = #title;));
    let one = def
        .args
        .one
        .as_ref()
        .map(|one| quote!(const ONE: &'static str = #one;));
    let main = (def.args.main).then(|| {
        quote!(
            const MAIN: bool = true;
        )
    });
    let touches = def.args.touches.as_deref().map(|models| {
        let tables = crate::actions::touched(Some(models));
        quote!(const TOUCHES: ::core::option::Option<&'static [&'static str]> = #tables;)
    });
    let answers = (!def.args.answers.is_empty()).then(|| {
        use crate::actions::answers::{Of, tokens};
        let answers = tokens(&def.args.answers, Of::Resource, &def.name.to_string());
        quote!(const ANSWERS: &'static [::zeste::api::ActionAnswer] = #answers;)
    });
    quote!(#description #title #one #main #touches #answers)
}

/// `fn exports`, with `exports(..)`: each export's definition.
pub(super) fn exports(def: &ResourceDef) -> Option<TokenStream> {
    let api = quote!(::zeste::api);
    (!def.args.exports.is_empty()).then(|| {
        let exports = &def.args.exports;
        quote! {
            fn exports() -> ::std::vec::Vec<#api::export::ExportDef<Self::Out>> {
                ::std::vec![#(<#exports as #api::export::Export>::def()),*]
            }
        }
    })
}

/// `fn options`, with `options(..)`: each name and its value.
pub(super) fn options(def: &ResourceDef) -> Option<TokenStream> {
    let api = quote!(::zeste::api);
    (!def.args.options.is_empty()).then(|| {
        let options = def
            .args
            .options
            .iter()
            .map(|(name, value)| quote!((#name, #api::OptionValue::#value)));
        quote! {
            fn options() -> &'static [(&'static str, #api::OptionValue)] {
                &[#(#options),*]
            }
        }
    })
}

/// `fn parameters`, the typed parameters it reads: its filters' own, its
/// `parameters(..)`, its behaviours', its serializers'.
pub(super) fn parameters(def: &ResourceDef) -> TokenStream {
    let api = quote!(::zeste::api);
    let (model, out, filters) = (&def.model, &def.out, def.filters());
    let (listed, behaviours) = (&def.args.parameters, &def.args.behaviours);
    quote! {
        fn parameters(set: &mut #api::ParameterSet) {
            <#filters as #api::FilterSet<#model>>::own_parameters(set);
            #(set.add::<#listed>();)*
            #(set.add::<<#behaviours as #api::Behaviour<Self>>::Parameters>();)*
            set.serializer::<#out>();
        }
    }
}

/// `impl Declares<P>` for each of `parameters(..)`.
pub(super) fn declares(def: &ResourceDef) -> TokenStream {
    let name = &def.name;
    let declares = def
        .args
        .parameters
        .iter()
        .map(|p| quote!(impl ::zeste::api::Declares<#p> for #name {}));
    quote!(#(#declares)*)
}
