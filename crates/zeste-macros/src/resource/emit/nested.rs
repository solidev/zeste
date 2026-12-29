//! A resource's nested forms (`nested(..)`, zeste's feature
//! `nested-routes`): for each, a constant (`StationResource::in_region`,
//! what the application names to serve or nest under it) and a hidden
//! function building its `Nesting` (its parent's levels, the filter and
//! the insert's key by the column), and `HasForm`, by which a form is
//! reached from another crate by its name's hash. In `impl Resource`,
//! `FLAT` and `nestings()`. Without the feature, `nested(..)`'s error.

use proc_macro2::TokenStream;
use quote::{ToTokens, quote, quote_spanned};
use syn::Error;
use syn::spanned::Spanned;

use crate::resource::ResourceDef;
use crate::resource::nest::{Form, form_hash};

/// Each form's constant, function and `HasForm`.
pub(super) fn forms(def: &ResourceDef, forms: &[Form]) -> TokenStream {
    let items = forms.iter().map(|form| form_items(def, form));
    quote!(#(#items)*)
}

/// One form's items.
fn form_items(def: &ResourceDef, form: &Form) -> TokenStream {
    let api = quote!(::zeste::api);
    let (name, model, nest) = (&def.name, &def.model, form.nest);
    let (parent, by) = (&form.parent, &nest.by);
    let (form_name, segment, column) = (&form.name, &form.segment, &form.column);
    let nest_flat = form.flat;
    let hash = form_hash(form_name);
    let form_ident = syn::Ident::new(form_name, nest.span);
    let function = quote::format_ident!("__zeste_nesting_{}", form_name);
    let parent_model = quote!(<#parent as #api::Resource>::Model);
    let under_span = nest.under.span();
    let (levels, keys) = match &form.under_form {
        Some(under_form) => {
            let hashed = form_hash(under_form);
            (
                quote_spanned!(under_span=> <#parent as #api::nesting::HasForm<#hashed>>::levels()),
                quote_spanned!(under_span=> <#parent as #api::nesting::HasForm<#hashed>>::Keys),
            )
        }
        None => (
            quote_spanned!(under_span=> #api::nesting::root::<#parent>()),
            quote!((::zeste::query::KeyOf<#parent_model>,)),
        ),
    };
    let column_of = quote_spanned!(by.span()=> <#model>::#by());
    let filter = quote_spanned!(by.span()=>
        #api::nesting::filter::<#parent_model, _, _>(query, #column_of, key)
    );
    let set = quote_spanned!(by.span()=>
        #api::nesting::set::<#parent_model, _, _>(insert, #column_of, key)
    );
    let doc = format!(
        "The nested form `{form_name}` of `{name}`: under `{}`, by `{column}`.",
        nest.under.to_token_stream().to_string().replace(' ', "")
    );
    quote! {
        impl #name {
            #[doc = #doc]
            #[allow(non_upper_case_globals)]
            pub const #form_ident: #api::nesting::Form<#name, #keys> =
                #api::nesting::Form::new(#form_name, #name::#function);

            #[doc(hidden)]
            pub fn #function() -> #api::nesting::Nesting<#name> {
                #api::nesting::Nesting::new(
                    #form_name,
                    #nest_flat,
                    #levels,
                    #segment,
                    #column,
                    |query, key| #filter,
                    |insert, key| #set,
                    #api::nesting::parent_json::<#parent_model>,
                )
            }
        }

        impl #api::nesting::HasForm<#hash> for #name {
            type Keys = <#keys as #api::nesting::Append<::zeste::query::KeyOf<#model>>>::Out;

            fn levels() -> ::std::vec::Vec<#api::nesting::Level> {
                #name::#function().levels()
            }
        }
    }
}

/// `FLAT` (its own routes are served: unless `flat = false` on it or on
/// one of its forms) and `nestings()`, with forms; nothing without.
pub(super) fn in_resource(def: &ResourceDef, forms: &[Form]) -> TokenStream {
    if forms.is_empty() {
        return TokenStream::new();
    }
    let (api, name) = (quote!(::zeste::api), &def.name);
    let all_flat =
        def.args.flat.as_ref().is_none_or(|flat| flat.value) && forms.iter().all(|form| form.flat);
    let functions = forms
        .iter()
        .map(|form| quote::format_ident!("__zeste_nesting_{}", form.name));
    quote! {
        const FLAT: bool = #all_flat;

        fn nestings() -> ::std::vec::Vec<#api::nesting::Nesting<Self>> {
            ::std::vec![#(#name::#functions()),*]
        }
    }
}

/// `nested(..)` or `flat` without the feature: its error, beside the
/// resource written without them.
pub(super) fn unfeatured(def: &ResourceDef) -> TokenStream {
    def.args
        .unfeatured
        .as_ref()
        .map(Error::to_compile_error)
        .unwrap_or_default()
}
