//! The fields by their names: the `…Field` enum (`BookInputField::Title`),
//! which code that answers an error on a field names it with
//! (`ApiError::field`), and the `COLUMNS` the fields write, by which a
//! nested route finds the field of its parent's key (the URL gives it, a
//! body need not send it).

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::Ident;
use syn::ext::IdentExt;

use crate::input::InputDef;

/// The `…Field` enum: a variant per field, the name sent in camel case.
pub(super) fn field_enum(def: &InputDef) -> TokenStream {
    let (name, vis) = (&def.ident, &def.vis);
    let field_enum = format_ident!("{name}Field");
    let field_doc = format!(
        "A field of `{name}`, by the name the request gives it: \
         `ApiError::field({name}Field::…, \"…\")`."
    );
    let field_variants = variants(def);
    quote! {
        #[doc = #field_doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #vis enum #field_enum {
            #(#field_variants),*
        }
    }
}

/// `impl FieldName` for the `…Field` enum: each variant's name in the
/// body.
pub(super) fn field_name(def: &InputDef) -> TokenStream {
    let name = &def.ident;
    let field_enum = format_ident!("{name}Field");
    let field_variants = variants(def);
    let sent_names = def.fields.iter().map(|f| &f.json);
    quote! {
        impl ::zeste::api::FieldName for #field_enum {
            fn field_name(&self) -> &'static str {
                match *self {
                    #(#field_enum::#field_variants => #sent_names),*
                }
            }
        }
    }
}

/// `COLUMNS`: each written field's name in the body and its column;
/// `GENERATED`: each field `#[zeste::input]` generated, by its column, and
/// the sentence a resource whose behaviour writes it refuses it with.
pub(super) fn columns(def: &InputDef) -> TokenStream {
    let column_pairs = def.written().map(|field| {
        let (json, column) = (&field.json, field.column_name());
        quote!((#json, #column))
    });
    let model = def
        .model
        .segments
        .last()
        .map(|s| s.ident.to_string())
        .unwrap_or_default();
    let generated = def.generated.iter().map(|ident| {
        let column = ident.unraw().to_string();
        let sentence = format!(
            "`{column}` is written by a behaviour of `{model}` or of its resource: leave it \
             out of the input, `exclude({column})`"
        );
        quote!((#column, #sentence))
    });
    quote! {
        const COLUMNS: &'static [(&'static str, &'static str)] = &[#(#column_pairs),*];
        const GENERATED: &'static [(&'static str, &'static str)] = &[#(#generated),*];
    }
}

/// Each field's variant: its name in the body, in camel case.
fn variants(def: &InputDef) -> Vec<Ident> {
    def.fields
        .iter()
        .map(|field| {
            let camel: String = field
                .json
                .split(|c: char| !c.is_alphanumeric())
                .map(|part| {
                    let mut chars = part.chars();
                    chars
                        .next()
                        .map(|f| f.to_uppercase().collect::<String>() + chars.as_str())
                        .unwrap_or_default()
                })
                .collect();
            format_ident!("{camel}")
        })
        .collect()
}
