//! `inherits(parent = Model, by = column, [Admin, Write] => Write, Read =>
//! Read)` in `grants(..)`: a grant on the parent (the target's `by`
//! column holds its key) gives the target a level: each arrow, a set of
//! the parent's levels, any of which gives the level after it.

use proc_macro2::TokenStream;
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::parse::Parse;
use syn::{Ident, Path, Result, Token, bracketed};

use super::GrantsArgs;

/// One `inherits(..)`.
pub(super) struct Inherits {
    parent: Path,
    by: Ident,
    /// The parent's levels, and the level they give.
    arrows: Vec<(Vec<Ident>, Ident)>,
}

impl Inherits {
    /// `inherits(parent = Model, by = column, [A, B] => C, D => E)`.
    pub(super) fn parse(meta: &ParseNestedMeta) -> Result<Self> {
        let content;
        syn::parenthesized!(content in meta.input);
        let (mut parent, mut by, mut arrows) = (None, None, Vec::new());
        while !content.is_empty() {
            if content.peek(syn::token::Bracket) || content.peek2(Token![=>]) {
                let from: Vec<Ident> = if content.peek(syn::token::Bracket) {
                    let list;
                    bracketed!(list in content);
                    let names = list.parse_terminated(Ident::parse, Token![,])?;
                    names.into_iter().collect()
                } else {
                    vec![content.parse()?]
                };
                content.parse::<Token![=>]>()?;
                arrows.push((from, content.parse()?));
            } else {
                let key: Ident = content.parse()?;
                content.parse::<Token![=]>()?;
                match key.to_string().as_str() {
                    "parent" => parent = Some(content.parse()?),
                    "by" => by = Some(content.parse()?),
                    _ => {
                        return Err(syn::Error::new(
                            key.span(),
                            "expected `parent = Model`, `by = column` or `[Levels] => Level`",
                        ));
                    }
                }
            }
            if !content.is_empty() {
                content.parse::<Token![,]>()?;
            }
        }
        let missing = |what| meta.error(format!("`inherits(..)` names {what}"));
        Ok(Inherits {
            parent: parent.ok_or_else(|| missing("its parent: `parent = Model`"))?,
            by: by.ok_or_else(|| missing("the target's key to it: `by = column`"))?,
            arrows,
        })
    }
}

/// `fn inherits()` of `impl Grants`: each parent's grants, the levels
/// they give. Nothing when the target inherits nothing.
pub(super) fn emit(args: &GrantsArgs, levels: &Path) -> Result<TokenStream> {
    if args.inherits.is_empty() {
        return Ok(TokenStream::new());
    }
    let q = quote!(::zeste::query);
    let target = args.target.as_ref().expect("checked before");
    let each = args.inherits.iter().map(|inherit| {
        let (parent, by) = (&inherit.parent, &inherit.by);
        let by_name = by.to_string();
        let parent_level = quote!(<<#parent as #q::HasGrants>::Grants as #q::Grants>::Level);
        // Each arrow: the parent's levels (a set), the level it gives.
        let arrows = inherit.arrows.iter().map(|(from, to)| {
            quote!((
                #q::LevelSet::<#parent_level>::only([#(#parent_level::#from),*]),
                #levels::#to,
            ))
        });
        let arrows = quote!([#(#arrows),*]);
        quote! {{
            // `by` is the target's key to its parent.
            let _: fn() = || {
                let _: #q::Path<<#parent as #q::Keyed>::Key, _> = #target::#by();
            };
            fn arrows() -> ::std::vec::Vec<(#q::LevelSet<#parent_level>, #levels)> {
                ::std::vec::Vec::from(#arrows)
            }
            fn giving(level: #levels) -> ::std::vec::Vec<::std::string::String> {
                #q::grants::inherited_giving(&arrows(), level)
            }
            fn gives(stored: &str) -> #q::LevelSet<#levels> {
                #q::grants::inherited_gives(&arrows(), stored)
            }
            #q::grants::Inherit {
                by: #by_name,
                parent: <<#parent as #q::HasGrants>::Grants as #q::Grants>::COLUMNS_OF,
                giving,
                gives,
            }
        }}
    });
    Ok(quote! {
        fn inherits() -> ::std::vec::Vec<#q::grants::Inherit<Self::Level>> {
            ::std::vec![#(#each),*]
        }
    })
}
