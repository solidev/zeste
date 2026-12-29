//! `down`, `down(cut = column)`, `down(cut = column, keeps = [A, B])` in
//! `grants(..)`: the grants walk the target's tree. The derive cannot read
//! the target's fields, so what it must be is checked by traits with
//! zeste's sentences: the target is a tree (`TreeModel`), the cut a `bool`
//! column (`CutColumn`); `keeps` names levels of the grants' levels (a
//! variant that is not one is rustc's "no variant").

use proc_macro2::TokenStream;
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::{Ident, Path, Result, Token, bracketed};

/// What `down(..)` says.
pub(super) struct DownArgs {
    /// Where it is written, for its errors.
    span: proc_macro2::Span,
    /// The target's column that cuts a node from above.
    cut: Option<Ident>,
    /// The levels whose grants pass the cuts.
    keeps: Vec<Ident>,
}

impl DownArgs {
    /// `down`, or `down(cut = column, keeps = [A, B])`.
    pub(super) fn parse(meta: &ParseNestedMeta) -> Result<Self> {
        let mut args = DownArgs {
            span: syn::spanned::Spanned::span(&meta.path),
            cut: None,
            keeps: Vec::new(),
        };
        if !meta.input.peek(syn::token::Paren) {
            return Ok(args);
        }
        meta.parse_nested_meta(|inner| {
            if inner.path.is_ident("cut") {
                args.cut = Some(inner.value()?.parse()?);
            } else if inner.path.is_ident("keeps") {
                inner.input.parse::<Token![=]>()?;
                let list;
                bracketed!(list in inner.input);
                let names = list.parse_terminated(Ident::parse_any_ident, Token![,])?;
                args.keeps = names.into_iter().collect();
            } else {
                return Err(inner.error("expected `cut = column` or `keeps = [Level, ..]`"));
            }
            Ok(())
        })?;
        Ok(args)
    }
}

/// A parser of an identifier (`syn::Ident`'s `Parse`, as a function).
trait ParseAnyIdent {
    fn parse_any_ident(input: syn::parse::ParseStream) -> Result<Ident>;
}

impl ParseAnyIdent for Ident {
    fn parse_any_ident(input: syn::parse::ParseStream) -> Result<Ident> {
        input.parse()
    }
}

/// `M::navigable(user)` on the target, beside `granted`; nothing without
/// `down`.
pub(super) fn navigable(down: Option<&DownArgs>, target: &Path) -> TokenStream {
    if down.is_none() {
        return TokenStream::new();
    }
    let q = quote!(::zeste::query);
    quote! {
        impl #target {
            /// The ancestors of the rows where `user` holds a level, not
            /// held themselves: shown in the tree, not opened (what
            /// `grants(.., down(..))` writes).
            pub fn navigable(user: &impl #q::Grantee) -> #q::Cond {
                #q::grants::navigable::<#target>(user)
            }
        }
    }
}

/// `fn down()` of `impl Grants`, the checks with it; nothing without
/// `down`.
pub(super) fn emit(down: Option<&DownArgs>, target: &Path, levels: &Path) -> Result<TokenStream> {
    let Some(down) = down else {
        return Ok(TokenStream::new());
    };
    // Checked here, not when read: the derive's other items are written,
    // and this sentence is the only one.
    if down.cut.is_none() && !down.keeps.is_empty() {
        return Err(syn::Error::new(
            down.span,
            "`keeps` says what passes the cuts: name them, `cut = column`",
        ));
    }
    let q = quote!(::zeste::query);
    let cut = match &down.cut {
        Some(cut) => {
            quote!(::core::option::Option::Some(#q::grants::CutColumn::column(#target::#cut())))
        }
        None => quote!(::core::option::Option::None),
    };
    let keeps = &down.keeps;
    Ok(quote! {
        fn down() -> ::core::option::Option<#q::grants::Down> {
            fn keeps() -> ::std::vec::Vec<::std::string::String> {
                let mut passing = #q::LevelSet::<#levels>::empty();
                #( passing = passing.union(#q::Levels::granted_by(#levels::#keeps)); )*
                #q::grants::stored(passing)
            }
            ::core::option::Option::Some(#q::grants::Down {
                parent: <#target as #q::tree::TreeModel>::PARENT,
                cut: #cut,
                keeps,
            })
        }
    })
}
