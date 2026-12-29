//! A resource's actions and behaviours: `__ZESTE_ACTIONS`, every name a
//! rule may give (its operations, its `#[actions]`, its behaviours'),
//! `fn actions` (its own block's or its action sets', `similar`'s and its
//! behaviours'), the checks across its sets, the behaviours' calls on
//! the writes and the query (`behaviours_creating`, `_updating`,
//! `_filter`), and the checks that the model has the columns each
//! behaviour needs.

use proc_macro2::TokenStream;
use quote::{ToTokens, quote};

use crate::resource::ResourceDef;

/// `impl Resource { const __ZESTE_ACTIONS }`: what a rule may name, and
/// `action_is!` asks.
pub(super) fn all_actions(def: &ResourceDef) -> TokenStream {
    let (api, name, behaviours) = (quote!(::zeste::api), &def.name, &def.args.behaviours);
    let own_actions = def
        .args
        .actions
        .then(|| quote!(<#name as #api::HasActions>::NAMES,));
    let sets = def.args.action_sets.as_ref();
    let set_names = sets.map(|sets| crate::actions::sets::names(name, sets));
    let set_names = set_names.iter().flatten();
    let similar = def.args.similar.is_some().then(|| quote!(&["similar"],));
    let semantic = def.args.semantic.is_some().then(|| quote!(&["semantic"],));
    quote! {
        impl #name {
            /// Every action the resource answers: what a rule may name,
            /// and `action_is!` ask.
            #[doc(hidden)]
            pub const __ZESTE_ACTIONS: &'static [&'static [&'static str]] = &[
                #api::parameters::OPERATIONS,
                #own_actions
                #(#set_names,)*
                #similar
                #semantic
                #(<#behaviours as #api::Behaviour<#name>>::ACTIONS,)*
            ];
        }
    }
}

/// `fn actions`, with `actions`, action sets or a behaviour: its
/// `#[actions]` block's or its sets', then each behaviour's.
pub(super) fn actions(def: &ResourceDef) -> Option<TokenStream> {
    let (api, behaviours) = (quote!(::zeste::api), &def.args.behaviours);
    let similar = super::super::similar::actions(def);
    let sets = def.args.action_sets.as_ref();
    let has = def.args.actions || sets.is_some() || !behaviours.is_empty() || similar.is_some();
    has.then(|| {
        let own = match def.args.actions {
            true => quote!(<Self as #api::HasActions>::actions()),
            false => quote!(::std::vec::Vec::new()),
        };
        let sets = sets.map(|sets| crate::actions::sets::extend(&def.name, sets));
        quote! {
            fn actions() -> ::std::vec::Vec<#api::Action<Self>> {
                #[allow(unused_mut)]
                let mut actions = #own;
                #sets
                #(actions.extend(#api::behaviour::listed_actions::<Self, #behaviours>());)*
                #similar
                actions
            }
        }
    })
}

/// The behaviours' hooks, each behaviour called in order: on an insert,
/// on an update, on the query.
pub(super) fn behaved(def: &ResourceDef) -> Option<TokenStream> {
    let (api, query) = (quote!(::zeste::api), quote!(::zeste::query));
    let (model, behaviours) = (&def.model, &def.args.behaviours);
    (!behaviours.is_empty()).then(|| {
        quote! {
            fn behaviours_creating(
                ctx: &#api::Ctx,
                insert: #query::Insert<#model>,
            ) -> impl ::core::future::Future<
                Output = ::core::result::Result<#query::Insert<#model>, #api::ApiError>,
            > + Send {
                async move {
                    #(let insert = <#behaviours as #api::Behaviour<Self>>::creating(ctx, insert).await?;)*
                    ::core::result::Result::Ok(insert)
                }
            }

            fn behaviours_updating(
                ctx: &#api::Ctx,
                current: &#model,
                update: #query::Update<#model>,
            ) -> impl ::core::future::Future<
                Output = ::core::result::Result<#query::Update<#model>, #api::ApiError>,
            > + Send {
                async move {
                    #(let update = <#behaviours as #api::Behaviour<Self>>::updating(ctx, current, update).await?;)*
                    ::core::result::Result::Ok(update)
                }
            }

            fn behaviours_filter(
                query: #query::Query<#model>,
                ctx: &#api::Ctx,
            ) -> #query::Query<#model> {
                #(let query = <#behaviours as #api::Behaviour<Self>>::filter(
                    query,
                    ctx.parameters::<<#behaviours as #api::Behaviour<Self>>::Parameters>(),
                );)*
                query
            }
        }
    })
}

/// Each behaviour's columns are the model's: told at compile time, with
/// the behaviour's name.
pub(super) fn checks(def: &ResourceDef) -> TokenStream {
    let (api, query) = (quote!(::zeste::api), quote!(::zeste::query));
    let (name, model) = (&def.name, &def.model);
    let checks = def.args.behaviours.iter().map(|behaviour| {
        let message = format!(
            "the behaviour `{}` needs columns the model does not have (see its documentation: a field group gives them)",
            behaviour.to_token_stream().to_string().replace(' ', "")
        );
        quote! {
            const _: () = ::core::assert!(
                #api::behaviour::has_columns(
                    <#model as #query::Model>::COLUMNS,
                    <#behaviour as #api::Behaviour<#name>>::COLUMNS,
                ),
                #message
            );
        }
    });
    quote!(#(#checks)*)
}

/// The checks across its action sets, when it lists some; the error of
/// `actions` and `actions(..)` given both, the resource written with its
/// sets.
pub(super) fn set_checks(def: &ResourceDef) -> TokenStream {
    let twice = (def.args.actions_twice.as_ref()).map(syn::Error::to_compile_error);
    let sets = def.args.action_sets.as_ref();
    let checks = sets.map(|sets| crate::actions::sets::checks(&def.name, sets));
    quote!(#twice #checks)
}
