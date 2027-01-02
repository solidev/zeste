//! `Input::parse`: the body read field by field, each value made what is
//! written (trimmed, normalized, an upload put in its folder), then
//! checked; every error is collected (`Reader::error`) and answered
//! together, per field, as DRF does.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

use crate::input::{InputDef, InputField};
use crate::util::is;

/// The variable that holds a field while `parse` reads it: of the macro's
/// own, so that a function named as a field (`validate = siren` on
/// `siren`) is still the function.
fn local(field: &InputField) -> Ident {
    let mut local = field.ident.clone();
    local.set_span(Span::mixed_site().located_at(field.ident.span()));
    local
}

/// A variable of the macro's own, which hides no function of its name.
fn own(name: &str, at: Span) -> Ident {
    Ident::new(name, Span::mixed_site().located_at(at))
}

/// `parse`: each field read then checked, the input built, the check
/// across fields (`validate = …`) run on it.
pub(super) fn parse(def: &InputDef) -> TokenStream {
    let name = &def.ident;
    let reads = def.fields.iter().map(|field| {
        let (read, check) = (read(field), check(field));
        let limits = json_limits(field);
        quote!(#read #check #limits)
    });
    let fields = def.fields.iter().map(|f| {
        let (ident, value) = (&f.ident, local(f));
        quote!(#ident: #value)
    });
    let validate_all = def.validate.as_ref().map(|validate| {
        quote! {
            if let ::core::result::Result::Err(errors) = #validate(&input) {
                for (field, message) in errors {
                    reader.error(field, &message);
                }
            }
        }
    });
    quote! {
        #[allow(unused_variables)]
        fn parse(
            body: &::zeste::__private::serde_json::Value,
            partial: bool,
        ) -> ::core::result::Result<Self, ::zeste::api::ApiError> {
            let mut reader = ::zeste::api::input::Reader::new(body, partial)?;
            #(#reads)*
            let input = #name { #(#fields),* };
            #validate_all
            reader.finish()?;
            ::core::result::Result::Ok(input)
        }
    }
}

/// A field read: required on a creation unless it is nullable, optional,
/// or has a default; then made what is written.
fn read(field: &InputField) -> TokenStream {
    let (ident, field_ty, json) = (local(field), &field.ty, &field.json);
    let read = if field.nullable {
        quote!(let #ident: #field_ty = reader.nullable(#json);)
    } else {
        let required = !field.optional && field.default.is_none();
        quote!(let #ident: #field_ty = reader.field(#json, #required);)
    };
    let read = trimmed(field, read);
    let read = normalized(field, read);
    in_folder(field, read)
}

/// Text is read without the spaces around it, as DRF does, unless it is
/// kept as it is sent.
fn trimmed(field: &InputField, read: TokenStream) -> TokenStream {
    let (ident, field_ty) = (local(field), &field.ty);
    if field.keep_spaces {
        read
    } else if is(&field.value, "String") && field.nullable {
        quote! {
            #read
            let #ident: #field_ty =
                #ident.map(|value| value.map(|text| text.trim().to_owned()));
        }
    } else if is(&field.value, "String") {
        quote! {
            #read
            let #ident: #field_ty = #ident.map(|text| text.trim().to_owned());
        }
    } else {
        read
    }
}

/// Normalized: what is written is the function's (`str::to_uppercase` for
/// a code), after the trim and before the checks.
fn normalized(field: &InputField, read: TokenStream) -> TokenStream {
    let text = own("text", Span::call_site());
    let (ident, field_ty) = (local(field), &field.ty);
    match (&field.normalize, field.nullable) {
        (Some(normalize), true) => quote! {
            #read
            let #ident: #field_ty = #ident.map(|value| value.map(|#text| #normalize(&#text)));
        },
        (Some(normalize), false) => quote! {
            #read
            let #ident: #field_ty = #ident.map(|#text| #normalize(&#text));
        },
        (None, _) => read,
    }
}

/// An upload stored in a folder (`structuremedias/<sha1>/<name>`): its key
/// changed as it is read, before it is stored.
fn in_folder(field: &InputField, read: TokenStream) -> TokenStream {
    let (ident, field_ty) = (local(field), &field.ty);
    let Some(folder) = &field.folder else {
        return read;
    };
    match field.nullable {
        true => quote! {
            #read
            let #ident: #field_ty =
                #ident.map(|value| value.map(|upload| ::zeste::api::files::in_folder(upload, #folder)));
        },
        false => quote! {
            #read
            let #ident: #field_ty =
                #ident.map(|upload| ::zeste::api::files::in_folder(upload, #folder));
        },
    }
}

/// The checks on a field's value, when there is one: blank, length,
/// choices, bounds, its own `validate`.
fn check(field: &InputField) -> Option<TokenStream> {
    let json = &field.json;
    let mut checks = text_checks(field);
    if !field.choices.is_empty() {
        let choices = &field.choices;
        checks.push(quote! {
            if !value.is_empty() && ![#(#choices),*].contains(&value.as_str()) {
                let value = ::std::string::ToString::to_string(value);
                reader.error(#json, ::zeste::api::Msg::NotAChoice { value });
            }
        });
    }
    if let Some(min) = &field.min {
        let min_text = quote!(#min).to_string();
        checks.push(quote!(if *value < #min {
            let min = ::std::string::String::from(#min_text);
            reader.error(#json, ::zeste::api::Msg::MinValue { min });
        }));
    }
    if let Some(max) = &field.max {
        let max_text = quote!(#max).to_string();
        checks.push(quote!(if *value > #max {
            let max = ::std::string::String::from(#max_text);
            reader.error(#json, ::zeste::api::Msg::MaxValue { max });
        }));
    }
    let given = own("value", Span::call_site());
    let validate = field.validate.as_ref().map(|validate| {
        quote! {
            if let ::core::result::Result::Err(message) = #validate(#given) {
                reader.error(#json, &message);
            }
        }
    });
    (!checks.is_empty() || validate.is_some()).then(|| {
        let ident = local(field);
        let values = if field.nullable {
            quote!(#ident.iter().flatten())
        } else {
            quote!(#ident.iter())
        };
        // `value` for zeste's checks, in a block of its own: the field's
        // `validate` may be a function of that name.
        let own_checks = (!checks.is_empty()).then(|| quote!({ let value = #given; #(#checks)* }));
        quote!(for #given in #values { #own_checks #validate })
    })
}

/// What a JSON field's own type refuses (`#[schema(max_length = 254)]`),
/// each at its key. A plain value has nothing of its own.
fn json_limits(field: &InputField) -> Option<TokenStream> {
    const PLAIN: [&str; 7] = ["String", "bool", "i16", "i32", "i64", "f32", "f64"];
    let (ty, json) = (&field.value, &field.json);
    let plain = PLAIN.iter().any(|name| is(ty, name));
    // A list of texts: each is held to the field's format.
    let format = field.format.as_ref().filter(|format| format.checked());
    let listed = format.map(|format| {
        let format = format.tokens();
        quote!(reader.format(#json, #format);)
    });
    (!plain).then(|| quote!(reader.limits::<#ty>(#json); #listed))
}

/// A text's checks: not blank (unless `allow_blank`), not longer than
/// `max_length`; a text key's length (`field.rs` refuses them elsewhere).
fn text_checks(field: &InputField) -> Vec<TokenStream> {
    let json = &field.json;
    let mut checks = Vec::new();
    if is(&field.value, "String") {
        if !field.allow_blank {
            checks.push(quote! {
                if value.trim().is_empty() {
                    reader.error(#json, ::zeste::api::Msg::Blank);
                }
            });
        }
        if let Some(n) = &field.max_length {
            checks.push(quote! {
                if value.chars().count() > #n {
                    reader.error(#json, ::zeste::api::Msg::MaxLength { max: #n as usize });
                }
            });
        }
        if let Some(format) = field.format.as_ref().filter(|format| format.checked()) {
            let format = format.tokens();
            checks.push(quote! {
                if !value.is_empty()
                    && let ::core::option::Option::Some(message) = #format.refused(value)
                {
                    reader.error(#json, message);
                }
            });
        }
    } else if let Some(n) = field.key_length() {
        // A text key typed by its model (`OperatorId`): its length.
        checks.push(quote! {
            if ::std::string::ToString::to_string(value).chars().count() > #n {
                reader.error(#json, ::zeste::api::Msg::MaxLength { max: #n as usize });
            }
        });
    }
    checks
}
