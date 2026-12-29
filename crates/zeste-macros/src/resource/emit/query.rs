//! A resource's base query, and the fields each mode hides: `fn query`
//! and `fn hidden_fields` of `impl Resource`, which every request starts
//! from, and the `const` checks that each path of `hide(..)` names a field
//! of the output (or of a nested one), told where the path is written.

use proc_macro2::{TokenStream, TokenTree};
use quote::{ToTokens, quote, quote_spanned};
use syn::Expr;

use crate::resource::ResourceDef;

/// `fn query` (the resource's `query = …`, or a `match` on the mode, an
/// arm per `#[mode(..)]`) and `fn hidden_fields` (an arm per mode that
/// hides).
pub(super) fn functions(def: &ResourceDef) -> TokenStream {
    let (api, query) = (quote!(::zeste::api), quote!(::zeste::query));
    let model = &def.model;
    let body = body(def);
    let hidden_arms = def.modes.iter().filter(|m| !m.hide.is_empty()).map(|mode| {
        let (pattern, hide) = (&mode.pattern, &mode.hide);
        quote!(#pattern => &[#(#hide),*],)
    });
    quote! {
        #[allow(unused_variables)]
        fn query(ctx: &#api::Ctx, mode: Self::Mode) -> #query::Query<#model> {
            #body
        }

        #[allow(unused_variables, unreachable_patterns)]
        fn hidden_fields(mode: Self::Mode) -> &'static [&'static str] {
            match mode {
                #(#hidden_arms)*
                _ => &[],
            }
        }
    }
}

/// The base query's body. Each mode has its query (`check` makes sure).
fn body(def: &ResourceDef) -> TokenStream {
    if def.modes.is_empty() {
        return match &def.args.query {
            Some(expr) => scoped(expr),
            None => quote!(::zeste::query::Query::new()),
        };
    }
    let arms = def.modes.iter().map(|mode| {
        let pattern = &mode.pattern;
        let body = mode.query.as_ref().map(scoped);
        quote!(#pattern => #body,)
    });
    // No catch-all arm: a mode without #[mode(..)] does not compile.
    quote!(match mode { #(#arms)* })
}

/// A query that mentions `user` only makes sense for a signed-in request;
/// for any other it matches nothing.
fn scoped(expr: &Expr) -> TokenStream {
    let query = quote!(::zeste::query);
    if mentions(expr.to_token_stream(), "user") {
        quote! {
            match ctx.user.as_ref() {
                ::core::option::Option::Some(user) => #expr,
                ::core::option::Option::None => {
                    #query::Query::new().filter(#query::Cond::Const(false))
                }
            }
        }
    } else {
        quote!(#expr)
    }
}

/// Each name a mode hides is a field of the output, or, after a `.`,
/// of the nested field before it: the path is followed from child to
/// child (`Nests`), and its last name looked for in the last one.
pub(super) fn hide_checks(def: &ResourceDef) -> TokenStream {
    let api = quote!(::zeste::api);
    let out = &def.out;
    let checks = def
        .modes
        .iter()
        .flat_map(|mode| mode.hide.iter().zip(&mode.hide_spans))
        .map(|(path, span)| {
            let mut names: Vec<&str> = path.split('.').collect();
            let last = names.pop().unwrap_or(path);
            // Written where the path is: an error is shown there, not at
            // `out = …`.
            let mut holder = respan(quote!(#out), *span);
            // The first name of a path, looked for by itself: its message
            // names it, which the trait's cannot.
            let first = names.first().map(|first| {
                let message =
                    format!("`hide({path})`: `{first}` is not a field of the resource's output");
                quote_spanned! {*span=>
                    const _: () = ::core::assert!(
                        #api::fields::has_field(<#out as #api::Serializer>::FIELDS, #first),
                        #message
                    );
                }
            });
            for name in &names {
                holder = quote_spanned! {*span=>
                    <#holder as #api::fields::Nests<{ #api::fields::nested_key(#name) }>>::Child
                };
            }
            let message = match names.last() {
                None => format!("`hide({path})`: `{last}` is not a field of the resource's output"),
                Some(inside) => format!("`hide({path})`: `{last}` is not a field of `{inside}`"),
            };
            quote_spanned! {*span=>
                #first
                const _: () = ::core::assert!(
                    #api::fields::has_field(<#holder as #api::Serializer>::FIELDS, #last),
                    #message
                );
            }
        });
    quote!(#(#checks)*)
}

/// Does the expression mention the identifier `name`?
fn mentions(tokens: TokenStream, name: &str) -> bool {
    tokens.into_iter().any(|tree| match tree {
        TokenTree::Ident(ident) => ident == name,
        TokenTree::Group(group) => mentions(group.stream(), name),
        _ => false,
    })
}

/// The same tokens, as if written at `span`: where their errors are shown.
fn respan(tokens: TokenStream, span: proc_macro2::Span) -> TokenStream {
    tokens
        .into_iter()
        .map(|mut tree| {
            if let TokenTree::Group(group) = &tree {
                let inner = respan(group.stream(), span);
                tree = TokenTree::Group(proc_macro2::Group::new(group.delimiter(), inner));
            }
            tree.set_span(span);
            tree
        })
        .collect()
}
