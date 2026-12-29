//! The node of a type: `<Name>At<N>`, holding a `JsonAt<Name, N>` (its
//! `Deref` target), `impl JsonPaths`, and a method per key.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::DeriveInput;

use super::keys::{Key, Missing};

/// A struct's node and its keys.
pub(super) fn with_keys(input: &DeriveInput, keys: &[Key]) -> TokenStream {
    let q = quote!(::zeste::query);
    let (name, vis) = (&input.ident, &input.vis);
    let node = format_ident!("{name}At");
    let doc = format!(
        "A place holding a `{name}` in a JSON column, `N` whether it may be missing: a \
         method per key (`#[derive(JsonPaths)]`)."
    );
    let methods = keys.iter().map(method);
    quote! {
        #[doc = #doc]
        #vis struct #node<N>(#q::JsonAt<#name, N>);

        impl<N> ::core::clone::Clone for #node<N> {
            fn clone(&self) -> Self {
                #node(::core::clone::Clone::clone(&self.0))
            }
        }

        impl<N> ::core::fmt::Debug for #node<N> {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::fmt::Debug::fmt(&self.0, f)
            }
        }

        impl #q::JsonPaths for #name {
            type At<N: #q::Nullity> = #node<N>;
            fn node<N: #q::Nullity>(at: #q::JsonAt<Self, N>) -> #node<N> {
                #node(at)
            }
        }

        impl<N> ::core::ops::Deref for #node<N> {
            type Target = #q::JsonAt<#name, N>;
            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        #[allow(clippy::needless_lifetimes, non_snake_case)]
        impl<N: #q::Nullity> #node<N> {
            #(#methods)*
        }
    }
}

/// One key's method.
fn method(key: &Key) -> TokenStream {
    let q = quote!(::zeste::query);
    match key {
        Key::Key {
            method,
            name,
            ty,
            missing,
            doc,
        } => {
            let (out, call) = match missing {
                Missing::Never => (quote!(N), quote!(key)),
                Missing::Default => (quote!(N), quote!(key_or)),
                Missing::Null => (quote!(<N as #q::Nullity>::OrNull), quote!(key_null)),
            };
            quote! {
                #[doc = #doc]
                pub fn #method(&self) -> <#ty as #q::JsonPaths>::At<#out> {
                    self.0.#call::<#ty>(#name)
                }
            }
        }
        Key::Flattened { method, ty, doc } => quote! {
            #[doc = #doc]
            pub fn #method(&self) -> <#ty as #q::JsonPaths>::At<N> {
                self.0.flattened::<#ty>()
            }
        },
    }
}

/// A type without keys (an enum, a tuple struct): the node every place
/// has, `JsonAt<Self, N>`.
pub(super) fn without_keys(input: &DeriveInput) -> TokenStream {
    let q = quote!(::zeste::query);
    let name = &input.ident;
    quote! {
        impl #q::JsonPaths for #name {
            type At<N: #q::Nullity> = #q::JsonAt<#name, N>;
            fn node<N: #q::Nullity>(at: #q::JsonAt<Self, N>) -> #q::JsonAt<#name, N> {
                at
            }
        }
    }
}
