//! The type an action answers, as the OpenAPI document's function for it
//! names it: `T` of its `Result<T, ApiError>`, `Self` the host, its
//! lifetimes `'static`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::spanned::Spanned;
use syn::{Error, Result};

/// The type an action answers, `T` in `Result<T, …>`, as it can be named
/// in a function of its own: `Self` is the resource, a lifetime
/// `'static`. An `impl Trait`, or a return type that is not a `Result`,
/// is refused: the document describes the answer from its type.
pub(super) fn answer_type(output: &syn::ReturnType, resource: &syn::Type) -> Result<syn::Type> {
    let refused = |span| {
        Error::new(
            span,
            "an action returns `Result<T, ApiError>`, `T` written: its answer is described \
             in the OpenAPI document from its type",
        )
    };
    let syn::ReturnType::Type(_, ty) = output else {
        return Err(refused(output.span()));
    };
    let answer = crate::util::inner(ty, "Result").ok_or_else(|| refused(ty.span()))?;
    fn named(
        tokens: TokenStream,
        resource: &syn::Type,
    ) -> std::result::Result<TokenStream, proc_macro2::Span> {
        let mut out = TokenStream::new();
        let mut tokens = tokens.into_iter().peekable();
        while let Some(token) = tokens.next() {
            match token {
                proc_macro2::TokenTree::Ident(ident) if ident == "impl" => {
                    return Err(ident.span());
                }
                proc_macro2::TokenTree::Ident(ident) if ident == "Self" => {
                    out.extend(quote!(#resource));
                }
                proc_macro2::TokenTree::Punct(punct) if punct.as_char() == '\'' => {
                    // A lifetime: `'static` in the document's function.
                    tokens.next();
                    out.extend(quote!('static));
                }
                proc_macro2::TokenTree::Group(group) => {
                    let inner = named(group.stream(), resource)?;
                    let mut new = proc_macro2::Group::new(group.delimiter(), inner);
                    new.set_span(group.span());
                    out.extend([proc_macro2::TokenTree::Group(new)]);
                }
                other => out.extend([other]),
            }
        }
        Ok(out)
    }
    let tokens = named(quote!(#answer), resource).map_err(refused)?;
    syn::parse2(tokens)
}
