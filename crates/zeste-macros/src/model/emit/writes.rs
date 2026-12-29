//! A model's writes: the `ModelWrites` of its behaviours (with a check
//! that the model has the columns each one needs), its hooks
//! (`ModelHooks`), its key (`Keyed`), then, for a model with a key, the
//! object's writes (`object.rs`), the enum of its uniques (`uniques.rs`)
//! and `impl Object` (`object_trait.rs`).

use proc_macro2::TokenStream;
use quote::quote;

use super::{object, object_trait, uniques};
use crate::model::{Column, ModelDef};

/// Every write of the model: the behaviours' and hooks', then the
/// object's when the model has a key.
pub(super) fn writes(model: &ModelDef) -> TokenStream {
    let model_writes = model_writes(model);
    let Some(key) = model.key() else {
        // No key among the fields: no writes of an object.
        return model_writes;
    };
    let keyed = keyed(model, key);
    let object = object::Object::new(model, key);
    let (column_enum, methods) = (object.column_enum(), object.methods());
    let unique_enum = uniques::unique_enum(model);
    let object_impl = object_trait::object_impl(model, key);
    quote! { #model_writes #keyed #column_enum #methods #unique_enum #object_impl }
}

/// `impl ModelWrites` (the behaviours, in their order, on an insert and
/// on an update), a `const` assertion per behaviour that the model has
/// its columns (a sentence at compile time, rather than an SQL error),
/// and `impl ModelHooks`.
fn model_writes(model: &ModelDef) -> TokenStream {
    let (q, h) = (quote!(::zeste::query), quote!(::zeste::db::hooks));
    let ident = &model.ident;
    let (behaviours, hooks) = (&model.args.behaviours, &model.args.hooks);
    let checks = behaviours.iter().map(|behaviour| {
        let message = format!(
            "the behaviour `{}` needs columns the model does not have",
            quote!(#behaviour).to_string().replace(' ', "")
        );
        quote! {
            const _: () = ::core::assert!(
                ::zeste::api::behaviour::has_columns(
                    <#ident as #q::Model>::COLUMNS,
                    <#behaviour as #q::ModelBehaviour<#ident>>::COLUMNS,
                ),
                #message
            );
        }
    });
    let has_hooks = !hooks.is_empty();
    let model = ident;
    quote! {
        impl #q::ModelWrites for #model {
            #[allow(unused_mut)]
            fn inserting(insert: #q::Insert<Self>) -> #q::Insert<Self> {
                let mut insert = insert;
                #(insert = <#behaviours as #q::ModelBehaviour<#model>>::inserting(insert);)*
                insert
            }
            #[allow(unused_mut)]
            fn updating(update: #q::Update<Self>) -> #q::Update<Self> {
                let mut update = update;
                #(update = <#behaviours as #q::ModelBehaviour<#model>>::updating(update);)*
                update
            }
        }
        #(#checks)*

        // The model's hooks (`#[model(hooks(…))]`), in their order. With
        // none, every function is the trait's default: nothing.
        impl #h::ModelHooks for #model {
            const ANY: bool = #has_hooks;
            const OLD: bool = false #(|| <#hooks as #h::ModelHook<#model>>::OLD)*;

            async fn inserted(db: &::zeste::db::Db, new: &Self) -> ::core::result::Result<(), ::zeste::db::Error> {
                let _ = (db, new);
                #(<#hooks as #h::ModelHook<#model>>::inserted(db, new).await?;)*
                ::core::result::Result::Ok(())
            }

            async fn updated(db: &::zeste::db::Db, old: ::core::option::Option<&Self>, new: &Self) -> ::core::result::Result<(), ::zeste::db::Error> {
                let _ = (db, old, new);
                #(<#hooks as #h::ModelHook<#model>>::updated(db, old, new).await?;)*
                ::core::result::Result::Ok(())
            }

            async fn deleting(db: &::zeste::db::Db, row: &Self) -> ::core::result::Result<(), ::zeste::db::Error> {
                let _ = (db, row);
                #(<#hooks as #h::ModelHook<#model>>::deleting(db, row).await?;)*
                ::core::result::Result::Ok(())
            }
        }
    }
}

/// `impl Keyed`: the key's type and raw type; and `KeyedBy`, what
/// `nested(by = …)` checks a column against, with nested routes.
fn keyed(model: &ModelDef, key: &Column) -> TokenStream {
    let q = quote!(::zeste::query);
    let model = &model.ident;
    let (key_type, key_field_ident) = (&key.path_type, &key.field);
    let raw_type = raw_type(key);
    let keyed_by = cfg!(feature = "nested-routes")
        .then(|| quote!(impl ::zeste::api::nesting::KeyedBy<#key_type> for #model {}));
    quote! {
        impl #q::Keyed for #model {
            type Key = #key_type;
            type Raw = #raw_type;
            fn key(&self) -> #key_type {
                ::core::clone::Clone::clone(&self.#key_field_ident)
            }
        }
        #keyed_by
    }
}

/// The raw type of the model's key: a typed key's, or the key's own.
pub(super) fn raw_type(key: &Column) -> TokenStream {
    match &key.raw_key {
        Some(raw) => quote!(#raw),
        None => key.path_type.clone(),
    }
}
