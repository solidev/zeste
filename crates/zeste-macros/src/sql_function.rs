//! `zeste::sql_function!`: a function of the application's database,
//! declared once with its types. It writes the typed function that calls
//! it in a query, and beside it a module of the same name holding its
//! [`SqlFunction`](../zeste_query/func/struct.SqlFunction.html) (`FUNCTION`),
//! which a domain creates it from (`.function(..)`).
//!
//! ```ignore
//! # // from: examples/queries/src/models/article.rs#sql-function
//! zeste::sql_function!(
//!     /// The text without accents, in capitals, its blanks single.
//!     pub normalize_text(Option<String>) -> String
//! );
//! ```
//!
//! An argument `T` takes a value never null (one that may be is a
//! compile error), `Option<T>` any. A result `T` is null only when an
//! argument is (a `STRICT` function); `Option<T>` may always be.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Attribute, Ident, Result, Token, Type, Visibility, parenthesized};

use crate::util::inner;

/// `#[doc] vis name(T, Option<U>) -> R`, as written.
struct Declared {
    attrs: Vec<Attribute>,
    vis: Visibility,
    name: Ident,
    arguments: Vec<Type>,
    returns: Type,
}

impl Parse for Declared {
    fn parse(input: ParseStream) -> Result<Self> {
        let attrs = input.call(Attribute::parse_outer)?;
        let vis = input.parse()?;
        let _: Option<Token![fn]> = input.parse()?;
        let name = input.parse()?;
        let content;
        parenthesized!(content in input);
        let arguments = Punctuated::<Type, Token![,]>::parse_terminated(&content)?
            .into_iter()
            .collect();
        input.parse::<Token![->]>()?;
        let returns = input.parse()?;
        let _: Option<Token![;]> = input.parse()?;
        Ok(Declared {
            attrs,
            vis,
            name,
            arguments,
            returns,
        })
    }
}

/// The column type of an argument or a result: `T` of `Option<T>`, and
/// whether it was an `Option`.
fn column(ty: &Type) -> (&Type, bool) {
    match inner(ty, "Option") {
        Some(inner) => (inner, true),
        None => (ty, false),
    }
}

/// The typed function and its module.
pub fn sql_function(input: TokenStream) -> Result<TokenStream> {
    let def: Declared = syn::parse2(input)?;
    let function = typed_function(&def);
    let module = declaration(&def);
    Ok(quote!(#function #module))
}

/// `fn name<A0, …>(a0: A0, …) -> Typed<R, N>`: each argument an operand
/// of its column type, never null where declared `T`; the result's
/// nullity the arguments' joined, or `Null` for an `Option` result.
fn typed_function(def: &Declared) -> TokenStream {
    let (q, attrs, vis, name) = (quote!(::zeste::query), &def.attrs, &def.vis, &def.name);
    let generics: Vec<Ident> = (0..def.arguments.len())
        .map(|at| format_ident!("A{at}"))
        .collect();
    let values: Vec<Ident> = (0..def.arguments.len())
        .map(|at| Ident::new(&format!("a{at}"), Span::call_site()))
        .collect();
    let bounds = def.arguments.iter().zip(&generics).map(|(ty, generic)| {
        let (value, optional) = column(ty);
        let not_null = (!optional)
            .then(|| quote!(<#generic as #q::Operand<#value>>::Null: #q::func::NotNullArgument,));
        quote!(#generic: #q::Operand<#value>, #not_null)
    });
    let (result, optional) = column(&def.returns);
    let null =
        match optional {
            true => quote!(#q::Null),
            false => generics.iter().zip(&def.arguments).fold(
                quote!(#q::NotNull),
                |acc, (generic, ty)| {
                    let value = column(ty).0;
                    quote!(<#acc as #q::Nullity>::Join<<#generic as #q::Operand<#value>>::Null>)
                },
            ),
        };
    let sql_name = name.to_string();
    quote! {
        #(#attrs)*
        #[allow(clippy::too_many_arguments)]
        #vis fn #name<#(#generics),*>(#(#values: #generics),*) -> #q::Typed<#result, #null>
        where
            #(#bounds)*
        {
            #q::func::__declared(
                #sql_name,
                ::std::vec![#(#q::Operand::into_expr(#values)),*],
            )
        }
    }
}

/// `mod name { pub const FUNCTION: SqlFunction }`: what a domain creates
/// it from, and the checks find it by.
fn declaration(def: &Declared) -> TokenStream {
    let (q, vis, name) = (quote!(::zeste::query), &def.vis, &def.name);
    let sql_name = name.to_string();
    let arguments = def.arguments.iter().map(|ty| {
        let value = column(ty).0;
        quote!(<#value as #q::sql_type::SqlType>::SQL)
    });
    let returns = column(&def.returns).0;
    let doc = format!(
        "The declaration of [`{sql_name}`](fn@{sql_name}): what a domain creates it from \
         (`.function({sql_name}::FUNCTION, sql)`)."
    );
    quote! {
        #[doc = #doc]
        #vis mod #name {
            #[allow(unused_imports)]
            use super::*;

            /// Its name and its types, as SQL says them.
            pub const FUNCTION: #q::func::SqlFunction = #q::func::SqlFunction {
                name: #sql_name,
                arguments: &[#(#arguments),*],
                returns: <#returns as #q::sql_type::SqlType>::SQL,
            };
        }
    }
}
