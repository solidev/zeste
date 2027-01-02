//! The serializer's OpenAPI schema: `Serializer::schema`, an object with
//! a property per field (its type's schema, a key's with its prefix; its
//! description, then when it is sent, who may read it, the filters its
//! rows take), named in the document's components; and `JsonSchema`, which
//! lets it stand where any schema does (a nested field's, an action's
//! answer), with `ObjectSchema`: it is sent as an object, so its keys may
//! be spread into another's (`#[serde(flatten)]`).

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;

use super::{api, key_prefix, nested, null_check};
use crate::serializer::{Field, Kind, SerializerDef};
use crate::util::inner;

/// `Serializer::schema`.
pub(super) fn schema(serializer: &SerializerDef) -> TokenStream {
    let (api, name, model) = (api(), &serializer.ident, &serializer.model);
    let properties = (serializer.fields.iter()).map(|field| property(serializer, field));
    let struct_doc = serializer
        .doc
        .as_ref()
        .map(|doc| quote!(schema["description"] = ::zeste::__private::serde_json::json!(#doc);));
    quote! {
        #[allow(unused_mut)]
        fn schema(
            components: &mut #api::openapi::Components,
        ) -> ::zeste::__private::serde_json::Value {
            components.named_type::<Self>(::core::stringify!(#name), |components| {
                let mut properties = ::zeste::__private::serde_json::Map::new();
                #(#properties)*
                // The properties moved in: `json!` would write them
                // again.
                let mut schema = ::zeste::__private::serde_json::json!({ "type": "object" });
                schema["properties"] = ::zeste::__private::serde_json::Value::Object(properties);
                #struct_doc
                #api::openapi::mark(
                    &mut schema,
                    <#model as ::zeste::query::Model>::TABLE,
                );
                schema
            })
        }
    }
}

/// A field's property: its schema and description, and who may read it,
/// for the document each user is served.
fn property(serializer: &SerializerDef, field: &Field) -> TokenStream {
    let (api, ty, json) = (api(), &field.ty, field.json());
    let skips_null = null_check(serializer, field).is_some();
    // Never null when a null is left out: the schema of what is in the
    // `Option`.
    let schema_ty = match inner(ty, "Option") {
        Some(value) if skips_null => value,
        _ => ty,
    };
    let key_prefix = key_prefix(serializer, field);
    let own = own_description(serializer, field);
    let note = note(field, skips_null);
    let readable_mark = field.selection.readable.as_ref().map(|readable| {
        let rule = readable.tokens(&api);
        quote! {
            schema[#api::openapi::READABLE] =
                ::zeste::__private::serde_json::json!(components.readable(#rule));
        }
    });
    let readable_note = if field.selection.readable.is_some() {
        "Only sent to the users allowed to read it."
    } else {
        ""
    };
    let filter_note = filter_note(field);
    let format = field.selection.format.as_ref().map(|format| {
        let (kind, format) = (format.kind(schema_ty), format.tokens());
        quote! {
            #kind
            schema = #api::openapi::limits::limited(schema, &#api::openapi::Limits {
                format: ::core::option::Option::Some(#format),
                ..#api::openapi::Limits::NONE
            });
        }
    });
    quote! {
        let mut schema = <#schema_ty as #api::openapi::JsonSchema>::schema(components);
        if let ::core::option::Option::Some(prefix) = #key_prefix {
            schema = #api::keys::schema_of(prefix, &schema);
        }
        #format
        let text: ::core::option::Option<&str> = #own;
        let parts: ::std::vec::Vec<::std::string::String> = [
            text.map(::std::string::String::from),
            ::core::option::Option::Some(::std::string::String::from(#note)),
            ::core::option::Option::Some(::std::string::String::from(#readable_note)),
            #filter_note,
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect();
        if !parts.is_empty() {
            schema["description"] = ::zeste::__private::serde_json::json!(parts.join("\n\n"));
        }
        #readable_mark
        properties.insert(::std::string::String::from(#json), schema);
    }
}

/// Its own description, or its comment, or, for a column, the model's
/// comment of that column.
fn own_description(serializer: &SerializerDef, field: &Field) -> TokenStream {
    let model = &serializer.model;
    match (&field.selection.description, &field.doc) {
        (Some(given), _) => quote!(::core::option::Option::Some(#given)),
        (None, Some(doc)) => quote!(::core::option::Option::Some(#doc)),
        (None, None) => match &field.kind {
            Kind::Column { column, .. } => {
                let column = column.unraw().to_string();
                quote!(::zeste::query::meta::doc_of::<#model>(#column))
            }
            _ => quote!(::core::option::Option::None),
        },
    }
}

/// When the field is sent, and whether a null is left out.
fn note(field: &Field, skips_null: bool) -> String {
    let selection = &field.selection;
    let note = match (
        selection.mandatory,
        selection.on_request,
        &selection.default_with,
    ) {
        (true, _, _) => "Always sent.".to_owned(),
        (false, true, Some(param)) => format!(
            "Sent by default when `{}` is given; otherwise only when asked for, \
             with `fields` or `include`.",
            param.value()
        ),
        (false, true, None) => "Only sent when asked for, with `fields` or `include`.".to_owned(),
        _ => String::new(),
    };
    match skips_null {
        true => format!("{note} Left out when null.").trim().to_owned(),
        false => note,
    }
}

/// The filters a nested list's rows take, as an `Option<String>`.
fn filter_note(field: &Field) -> TokenStream {
    let json = field.json();
    match nested::filter_names(field) {
        Some((_, names)) => quote! {
            ::core::option::Option::Some(::std::format!(
                "Its rows can be filtered in parentheses, `{}(name=value;…)`: {}.",
                #json,
                #names.join(", "),
            ))
        },
        None => quote!(::core::option::Option::<::std::string::String>::None),
    }
}

/// `ObjectSchema` (it is sent as an object) and `JsonSchema`, the
/// serializer's schema.
pub(super) fn object_schema(serializer: &SerializerDef) -> TokenStream {
    let (api, name) = (api(), &serializer.ident);
    quote! {
        impl #api::openapi::ObjectSchema for #name {}

        impl #api::openapi::JsonSchema for #name {
            fn schema(
                components: &mut #api::openapi::Components,
            ) -> ::zeste::__private::serde_json::Value {
                <Self as #api::Serializer>::schema(components)
            }
        }
    }
}
