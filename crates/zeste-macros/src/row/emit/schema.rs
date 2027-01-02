//! `ObjectSchema` and `JsonSchema`: the row as an OpenAPI object, as
//! `#[derive(Serializer)]` describes one. Each field sent is a property:
//! its type's schema, or a key's with its prefix (a string), and its
//! description (its doc comment, or the model's of its column).

use proc_macro2::TokenStream;
use quote::quote;
use syn::Path;
use syn::ext::IdentExt;

use crate::row::{Field, RowDef, Source};
use crate::util::inner;

/// `ObjectSchema` and `JsonSchema`: the object, named after the row in
/// the components; every field sent is required.
pub(super) fn schema(row: &RowDef, model: &Path) -> TokenStream {
    let (name, api, json_) = (
        &row.ident,
        quote!(::zeste::api),
        quote!(::zeste::__private::serde_json),
    );
    let properties = row
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.hidden)
        .map(|(i, field)| property(field, i, model));
    let required = row.sent().map(|f| &f.json);
    let struct_doc = row
        .doc
        .as_ref()
        .map(|doc| quote!(schema["description"] = #json_::json!(#doc);));
    quote! {
        impl #api::openapi::ObjectSchema for #name {}

        impl #api::openapi::JsonSchema for #name {
            #[allow(unused_mut, unused_variables)]
            fn schema(
                components: &mut #api::openapi::Components,
            ) -> #json_::Value {
                components.named_type::<Self>(::core::stringify!(#name), |components| {
                    let prefixes = #name::__key_prefixes();
                    let mut properties = #json_::Map::new();
                    #(#properties)*
                    let mut schema = #json_::json!({ "type": "object" });
                    schema["properties"] = #json_::Value::Object(properties);
                    schema["required"] = #json_::json!([#(#required),*]);
                    #struct_doc
                    schema
                })
            }
        }
    }
}

/// The `i`th field's property: a key with its prefix is a string (or
/// null); its description, if it has one.
fn property(field: &Field, i: usize, model: &Path) -> TokenStream {
    let (ident, ty, json) = (&field.ident, &field.ty, &field.json);
    let (q, api, json_) = (
        quote!(::zeste::query),
        quote!(::zeste::api),
        quote!(::zeste::__private::serde_json),
    );
    let nullable = inner(ty, "Option").is_some();
    let own = match (&field.doc, &field.source) {
        (Some(doc), _) => quote!(::core::option::Option::Some(#doc)),
        (None, Source::Column) => {
            let column = ident.unraw().to_string();
            quote!(#q::meta::doc_of::<#model>(#column))
        }
        (None, _) => quote!(::core::option::Option::<&'static str>::None),
    };
    quote! {
        let mut schema = <#ty as #api::openapi::JsonSchema>::schema(components);
        if let ::core::option::Option::Some(prefix) = prefixes.get(#i).copied().flatten() {
            schema = #api::keys::schema_of(prefix, &schema);
            if #nullable {
                schema["type"] = #json_::json!(["string", "null"]);
            }
        }
        let text: ::core::option::Option<&str> = #own;
        if let ::core::option::Option::Some(text) = text {
            schema["description"] = #json_::json!(text);
        }
        properties.insert(::std::string::String::from(#json), schema);
    }
}
