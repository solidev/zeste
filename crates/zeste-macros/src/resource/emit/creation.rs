//! What a creation writes, checked as `const` assertions once the types
//! are known (`zeste::api::input::creation`):
//!
//! - each name of `hooks_write(..)` is a column of the model, and not one
//!   the input writes;
//! - every column a creation needs (`Model::REQUIRED`) is written by the
//!   input, the hooks, a behaviour of the model or of the resource, or the
//!   URL (`nested(.., by = train_id)` on a resource served nested only);
//! - no field `#[zeste::input]` generated writes a column a behaviour
//!   writes (`Input::GENERATED`).
//!
//! What a behaviour writes is its `WRITES` (`Model::BEHAVIOUR_WRITES` for
//! the model's), not its `COLUMNS`: those it needs, some of which the
//! client writes (`Flags`' `flags`). `COLUMNS` is read by the check that
//! the model has them (`behaviours.rs`).
//!
//! The last two are checked for a resource that creates: it has an input
//! and `without(..)` does not take `create` away. Their sentences are the
//! derives', told at the resource's `input = …`.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;

use crate::resource::ResourceDef;

/// Every check of a creation.
pub(super) fn checks(def: &ResourceDef) -> TokenStream {
    let names = def
        .args
        .hooks_write
        .iter()
        .map(|(name, span)| hooks_name(def, name, *span));
    let writes = creates(def).then(|| writes(def));
    quote!(#(#names)* #writes)
}

/// The resource creates: an input, and `create` not taken away.
fn creates(def: &ResourceDef) -> bool {
    def.args.input.is_some() && !def.args.without.iter().any(|(o, _)| o == "create")
}

/// The model's name, as its sentences say it.
fn model_name(def: &ResourceDef) -> String {
    def.model
        .segments
        .last()
        .map(|s| s.ident.to_string())
        .unwrap_or_default()
}

/// One name of `hooks_write(..)`: a column, which the input does not
/// write.
fn hooks_name(def: &ResourceDef, name: &str, span: Span) -> TokenStream {
    let (api, query, model) = (quote!(::zeste::api), quote!(::zeste::query), &def.model);
    let no_column = format!(
        "`hooks_write(..)` names `{name}`: `{}` has no such column",
        model_name(def)
    );
    let sent = quote!(<#model as #query::Model>::SENT);
    let column = quote_spanned! {span=>
        const _: () = ::core::assert!(
            #api::input::creation::column_sent_as(#sent, #name).is_some(),
            #no_column
        );
    };
    let Some(input) = &def.args.input else {
        return column;
    };
    let input_name = input
        .segments
        .last()
        .map(|s| s.ident.to_string())
        .unwrap_or_default();
    let twice = format!("`hooks_write(..)` names `{name}`, which `{input_name}` writes");
    quote_spanned! {span=>
        #column
        const _: () = ::core::assert!(
            !#api::input::creation::input_writes_sent(
                #sent,
                <#input as #api::Input>::COLUMNS,
                #name,
            ),
            #twice
        );
    }
}

/// The required columns, written; what the behaviours write, not
/// offered.
fn writes(def: &ResourceDef) -> TokenStream {
    let (api, query) = (quote!(::zeste::api), quote!(::zeste::query));
    let (name, model) = (&def.name, &def.model);
    let input = def
        .args
        .input
        .as_ref()
        .expect("a resource that creates has an input");
    let hooks = def.args.hooks_write.iter().map(|(n, _)| n);
    let behaviours = &def.args.behaviours;
    let model_behaviours = quote!(<#model as #query::Model>::BEHAVIOUR_WRITES);
    let resource_behaviours = quote!(&[#(<#behaviours as #api::Behaviour<#name>>::WRITES),*]);
    let by_url = by_url(def).map(|column| quote!(&[#column],));
    quote_spanned! {input.span()=>
        const _: () = {
            if let ::core::option::Option::Some(sentence) = #api::input::creation::unwritten(
                <#model as #query::Model>::REQUIRED,
                <#input as #api::Input>::COLUMNS,
                &[#(#hooks),*],
                #model_behaviours,
                &[#(<#behaviours as #api::Behaviour<#name>>::WRITES,)* #by_url],
            ) {
                ::core::panic!("{}", sentence);
            }
            if let ::core::option::Option::Some(sentence) = #api::input::creation::offered(
                <#input as #api::Input>::GENERATED,
                #model_behaviours,
                #resource_behaviours,
            ) {
                ::core::panic!("{}", sentence);
            }
        };
    }
}

/// The column the URL writes on every creation: the resource is served
/// nested only (`flat = false`), every form by that column.
fn by_url(def: &ResourceDef) -> Option<String> {
    let flat = def.args.flat.as_ref().is_none_or(|f| f.value)
        && def
            .args
            .nested
            .iter()
            .all(|n| n.flat.as_ref().is_none_or(|f| f.value));
    let first = def.args.nested.first()?;
    let same = def.args.nested.iter().all(|n| n.by == first.by);
    (!flat && same).then(|| syn::ext::IdentExt::unraw(&first.by).to_string())
}
