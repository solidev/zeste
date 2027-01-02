//! `JsonSchema::check`: what was sent, walked as serde reads the type, each
//! field's value checked as its type, then held to its own limits
//! (`#[schema(max_length = 254)]`). An enum's variant is told by its tag;
//! serde does not say which variant of an `untagged` enum it read: nothing
//! is checked there, and a limit inside one does not compile.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt as _;
use syn::{Data, DeriveInput, Error, Fields, Result, Type};

use super::parse::{fields, variant};
use super::{Container, Field};

/// The method, nothing when the type has nothing to check.
pub(super) fn check(input: &DeriveInput, c: &Container) -> Result<TokenStream> {
    let body = match (&c.from, &input.data) {
        (Some(from), _) => checked_as(from),
        (None, Data::Struct(data)) => {
            let fs = fields(&data.fields, c.rename_all, c.read_rename_all)?;
            match c.transparent {
                true => fs.iter().find(|f| !f.skip_read).map(value),
                false => Some(holding(&data.fields, &fs)),
            }
            .unwrap_or_default()
        }
        (None, Data::Enum(data)) => {
            let variants: Vec<TokenStream> = data
                .variants
                .iter()
                .map(|v| one_variant(v, c))
                .collect::<Result<_>>()?;
            quote!(#(#variants)*)
        }
        (None, Data::Union(_)) => TokenStream::new(),
    };
    Ok(quote! {
        #[allow(unused_variables)]
        fn check<'__sent>(
            sent: &'__sent ::zeste::__private::serde_json::Value,
            mistakes: &mut ::zeste::api::openapi::Mistakes<'__sent>,
        ) {
            #body
        }
    })
}

/// `sent` checked as a `ty`.
fn checked_as(ty: &Type) -> TokenStream {
    quote!(<#ty as ::zeste::api::openapi::JsonSchema>::check(sent, mistakes);)
}

/// `sent`, a field's value, checked as its type then held to its limits.
fn value(f: &Field) -> TokenStream {
    let typed = checked_as(f.as_ty.as_ref().unwrap_or(&f.ty));
    let limits = f.limits.checked().then(|| {
        let limits = f.limits.tokens();
        quote!(mistakes.limits(sent, const { &#limits });)
    });
    quote!(#typed #limits)
}

/// `sent`, what a struct or a variant holds: its fields by their names
/// (or their place, when serde reads a struct from a list), one value, or
/// a tuple's items.
fn holding(data: &Fields, fs: &[Field]) -> TokenStream {
    let read = fs.iter().filter(|f| !f.skip_read);
    if let (Fields::Unnamed(_), [only]) = (data, fs) {
        return match only.skip_read {
            true => TokenStream::new(),
            false => value(only),
        };
    }
    let parts = read.enumerate().map(|(index, f)| {
        let value = value(f);
        if f.flatten {
            return value;
        }
        let names: Vec<&String> = match data {
            Fields::Named(_) => std::iter::once(&f.read_name).chain(&f.aliases).collect(),
            _ => Vec::new(),
        };
        quote! {
            if let ::core::option::Option::Some(sent) = mistakes.enter(sent, &[#(#names),*], #index) {
                #value
                mistakes.leave();
            }
        }
    });
    quote!(#(#parts)*)
}

/// What a variant holds, checked when `sent` is that variant.
fn one_variant(v: &syn::Variant, c: &Container) -> Result<TokenStream> {
    let attrs = variant(v)?;
    if attrs.skip_read {
        return Ok(TokenStream::new());
    }
    let fs = fields(
        &v.fields,
        attrs.rename_all.or(c.rename_all_fields),
        attrs.read_rename_all.or(c.read_rename_all_fields),
    )?;
    if attrs.untagged || c.untagged {
        return match fs.iter().find(|f| f.limits.checked() && !f.skip_read) {
            Some(f) => Err(Error::new(
                f.limits.span().unwrap_or(f.span),
                "serde does not say which variant of an `untagged` enum it read: this limit would \
                 not be checked; tag the enum, or check the value in the action",
            )),
            None => Ok(TokenStream::new()),
        };
    }
    let content = holding(&v.fields, &fs);
    if content.is_empty() {
        return Ok(content);
    }
    let own = v.ident.unraw().to_string();
    let wire = match (attrs.read_rename, c.read_rename_all) {
        (Some(name), _) => name,
        (None, Some(rule)) => rule.variant(&own),
        (None, None) => own,
    };
    let names: Vec<&String> = std::iter::once(&wire).chain(&attrs.aliases).collect();
    let inside = |key: TokenStream| {
        quote! {
            if let ::core::option::Option::Some(sent) = mistakes.enter(sent, #key, usize::MAX) {
                #content
                mistakes.leave();
            }
        }
    };
    let Some(tag) = &c.tag else {
        return Ok(inside(quote!(&[#(#names),*])));
    };
    let inside = match &c.content {
        Some(key) => inside(quote!(&[#key])),
        None => content.clone(),
    };
    Ok(quote! {
        if let ::core::option::Option::Some(#(#names)|*) =
            sent.get(#tag).and_then(::zeste::__private::serde_json::Value::as_str)
        {
            #inside
        }
    })
}
