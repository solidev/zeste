//! What a view writes, in this order: its `impl Host` (where it is
//! mounted), its `impl View` (path, rules, parameters, options, title,
//! throttle, its actions: its block's or its sets'), the list of its
//! actions with the check that it has one and those across its sets, its
//! parameters' checks (each declared, no two of a name), and the check
//! that each action a rule names is one of its own.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;

use super::ViewDef;

impl ViewDef {
    /// Every item of the view, in order; `segments` are its path's.
    pub(super) fn emit(&self, segments: &[String]) -> TokenStream {
        let pieces = [
            self.host(segments),
            self.view(),
            self.actions(),
            self.parameter_checks(),
            self.rule_checks(),
        ];
        quote!(#(#pieces)*)
    }

    /// `impl Host`: a view has no mode, no object, no key; its segments
    /// place it among the API's routes.
    fn host(&self, segments: &[String]) -> TokenStream {
        let (api, name) = (quote!(::zeste::api), &self.name);
        quote! {
            impl #api::Host for #name {
                type Mode = ();
                type Object = #api::NoObject;
                type Key = #api::NoObject;
                const VIEW: bool = true;
                const SEGMENTS: &'static [&'static str] = &[#(#segments),*];
            }
        }
    }

    /// `impl View`: what the API mounts and documents.
    fn view(&self) -> TokenStream {
        let (api, name, common) = (quote!(::zeste::api), &self.name, &self.common);
        let (path, endpoint, listed) = (&self.path, self.endpoint, &common.parameters);
        let rule_tokens = self.rules.iter().map(|rule| {
            let who = &rule.who;
            let actions = match &rule.actions {
                Some(names) => quote!(#api::Actions::Only(&[#(#names),*])),
                None => quote!(#api::Actions::All),
            };
            quote!(#api::Rule::new(#who, #actions, ()))
        });
        let options = common
            .options
            .iter()
            .map(|(option, value)| quote!((#option, #api::OptionValue::#value)));
        let description =
            (self.description.as_ref()).map(|doc| quote!(const DESCRIPTION: &'static str = #doc;));
        let title = self
            .title()
            .map(|title| quote!(const TITLE: &'static str = #title;));
        let throttle = common.throttle.as_ref().map(|throttle| {
            let declared = throttle.tokens();
            quote!(const THROTTLE: ::core::option::Option<#api::throttle::Declared> =
                ::core::option::Option::Some(#declared);)
        });
        let listed_actions = self.listed_actions();
        quote! {
            impl #api::View for #name {
                const PATH: &'static str = #path;
                const ENDPOINT: bool = #endpoint;
                #description
                #title
                #throttle
                #listed_actions

                fn rules() -> ::std::vec::Vec<#api::Rule<()>> {
                    ::std::vec![#(#rule_tokens),*]
                }

                fn parameters(set: &mut #api::ParameterSet) {
                    #(set.add::<#listed>();)*
                    let _ = set;
                }

                fn options() -> &'static [(&'static str, #api::OptionValue)] {
                    &[#(#options),*]
                }
            }
        }
    }

    /// `View::ACTIONS` and `View::actions`: its block's (`impl
    /// HasActions`), or its sets'.
    fn listed_actions(&self) -> TokenStream {
        let (api, name) = (quote!(::zeste::api), &self.name);
        let Some(sets) = &self.sets else {
            return quote! {
                const ACTIONS: &'static [&'static [&'static str]] =
                    &[<Self as #api::HasActions>::NAMES];

                fn actions() -> ::std::vec::Vec<#api::Action<Self>> {
                    <Self as #api::HasActions>::actions()
                }
            };
        };
        let names = crate::actions::sets::names(name, sets);
        let extend = crate::actions::sets::extend(name, sets);
        quote! {
            const ACTIONS: &'static [&'static [&'static str]] = &[#(#names),*];

            fn actions() -> ::std::vec::Vec<#api::Action<Self>> {
                let mut actions = ::std::vec::Vec::new();
                #extend
                actions
            }
        }
    }

    /// The title given, else an endpoint's: its function's name, as words.
    fn title(&self) -> Option<String> {
        match (&self.common.title, self.endpoint) {
            (Some(title), _) => Some(title.value()),
            (None, true) => {
                let words = self.name.unraw().to_string().replace('_', " ");
                let mut chars = words.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().chain(chars).collect::<String>())
            }
            (None, false) => None,
        }
    }

    /// `__ZESTE_ACTIONS`, every action the view answers, the check that
    /// there is one, and those across its sets.
    fn actions(&self) -> TokenStream {
        let (api, name) = (quote!(::zeste::api), &self.name);
        let set_checks = (self.sets.as_ref()).map(|sets| crate::actions::sets::checks(name, sets));
        let no_actions = format!(
            "the view `{name}` has no actions: write them in its `#[actions] impl {name}` block, \
             each an `async fn` marked `#[action(GET)]`, `#[action(POST)]`…"
        );
        quote! {
            impl #name {
                /// Every action the view answers: what a rule may name, and
                /// `action_is!` ask.
                #[doc(hidden)]
                pub const __ZESTE_ACTIONS: &'static [&'static [&'static str]] =
                    <#name as #api::View>::ACTIONS;
            }

            const _: () = ::core::assert!(
                #api::action_set::any(<#name as #api::View>::ACTIONS),
                #no_actions
            );

            #set_checks
        }
    }

    /// `impl Declares` for each of its `parameters(..)` (what lets its
    /// actions read them), and the check that no two of them, or one and
    /// zeste's own, read a query parameter of the same name.
    fn parameter_checks(&self) -> TokenStream {
        let (api, name, listed) = (quote!(::zeste::api), &self.name, &self.common.parameters);
        let declares = listed
            .iter()
            .map(|p| quote!(impl #api::Declares<#p> for #name {}));
        let before = format!("`{name}` reads two query parameters named `");
        let after = "`: among its `parameters(..)` and \
             zeste's own (page, page_size, limit, offset, cursor, ordering, search, fields, omit, include, format, export, \
             no_cache, nocache, and lang with the feature `i18n`)";
        quote! {
            #(#declares)*
            const _: () = #api::parameters::refuse_repeated(
                &[
                    #(<#listed as #api::Parameters>::NAMES,)*
                    #api::parameters::RESERVED,
                ],
                #before,
                #after
            );
        }
    }

    /// Every action a rule names is one of the view's: a compile error at
    /// the name otherwise.
    fn rule_checks(&self) -> TokenStream {
        let (api, name) = (quote!(::zeste::api), &self.name);
        let checks = self.rules.iter().flat_map(|rule| {
            let names = rule.actions.clone().unwrap_or_default();
            names
                .into_iter()
                .zip(rule.spans.clone())
                .map(|(action, span)| {
                    let message =
                        format!("a rule of `{name}` names `{action}`: the view has no such action");
                    quote_spanned! {span=>
                        const _: () = ::core::assert!(
                            #api::parameters::one_of(<#name as #api::View>::ACTIONS, #action),
                            #message
                        );
                    }
                })
        });
        quote!(#(#checks)*)
    }
}
