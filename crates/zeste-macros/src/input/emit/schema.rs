//! `Input::schema`: the body as an OpenAPI object, a property per field
//! (its type's schema, with its length, bounds, choices and description),
//! and the fields a creation requires.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;

use crate::input::{InputDef, InputField};

/// `schema`: the object, named after the input in the components.
pub(super) fn schema(def: &InputDef) -> TokenStream {
    let name = &def.ident;
    let properties = def.fields.iter().map(|field| property(def, field));
    quote! {
        fn schema(
            components: &mut ::zeste::api::openapi::Components,
        ) -> ::zeste::__private::serde_json::Value {
            components.named_type::<Self>(::core::stringify!(#name), |components| {
                let mut properties = ::zeste::__private::serde_json::Map::new();
                let mut required: ::std::vec::Vec<&str> = ::std::vec::Vec::new();
                #(#properties)*
                let mut schema = ::zeste::__private::serde_json::json!({ "type": "object" });
                schema["properties"] = ::zeste::__private::serde_json::Value::Object(properties);
                schema["required"] = ::zeste::__private::serde_json::json!(required);
                schema
            })
        }
    }
}

/// One field's property, and whether a creation requires it.
fn property(def: &InputDef, field: &InputField) -> TokenStream {
    let (ty, json, model) = (&field.value, &field.json, &def.model);
    let json_macro = quote!(::zeste::__private::serde_json::json);
    let schema_of = quote!(::zeste::api::openapi::JsonSchema > ::schema(components));
    let base = if field.nullable {
        quote!(<::core::option::Option<#ty> as #schema_of)
    } else {
        quote!(<#ty as #schema_of)
    };
    let required = !field.nullable && !field.optional && field.default.is_none();
    let length = field
        .max_length
        .as_ref()
        .map(|n| quote!(schema["maxLength"] = #json_macro!(#n);));
    let low = field
        .min
        .as_ref()
        .map(|n| quote!(schema["minimum"] = #json_macro!(#n);));
    let high = field
        .max
        .as_ref()
        .map(|n| quote!(schema["maximum"] = #json_macro!(#n);));
    let format = field.format.as_ref().map(|format| {
        let (kind, format) = (format.kind(ty), format.tokens());
        quote! {
            #kind
            schema = ::zeste::api::openapi::limits::limited(
                schema,
                &::zeste::api::openapi::Limits {
                    format: ::core::option::Option::Some(#format),
                    ..::zeste::api::openapi::Limits::NONE
                },
            );
        }
    });
    let choices = &field.choices;
    let among =
        (!choices.is_empty()).then(|| quote!(schema["enum"] = #json_macro!([#(#choices),*]);));
    // Its description, or its comment, or the model's of its column.
    let column_name = match field.column_given {
        true => field.column.to_string(),
        false => field.ident.unraw().to_string(),
    };
    let text = match (&field.description, &field.doc) {
        (Some(given), _) => quote!(::core::option::Option::Some(#given)),
        (None, Some(doc)) => quote!(::core::option::Option::Some(#doc)),
        (None, None) => quote!(::zeste::query::meta::doc_of::<#model>(#column_name)),
    };
    quote! {
        let mut schema = #base;
        #length #low #high #among #format
        if let ::core::option::Option::Some(text) = #text
            && !text.is_empty()
        {
            schema["description"] = #json_macro!(text);
        }
        properties.insert(::std::string::String::from(#json), schema);
        if #required {
            required.push(#json);
        }
    }
}
