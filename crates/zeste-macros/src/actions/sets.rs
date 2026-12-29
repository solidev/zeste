//! A host that lists its action sets (`#[resource(.., actions(Scans,
//! Options))]`, `#[view(.., actions(..))]`): the list read, and what the
//! host writes from it: the sets' names (what its rules are checked
//! against), its actions gathered, and the checks across sets, `const`
//! items the compiler evaluates: no two actions of one name or one route
//! (the sentence naming both, and their sets), no anonymous `#[actions]`
//! block beside the sets.

use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Error, Path, Result, Token};

/// The sets a host lists, as written, and where the list is.
pub struct Sets {
    pub paths: Vec<Path>,
    pub span: Span,
    /// A set given twice, or none: told beside the host, written with
    /// each set once.
    pub mistake: Option<Error>,
}

/// `actions(Scans, scans::Options)`: one set given twice is refused.
pub fn parse(meta: &syn::meta::ParseNestedMeta) -> Result<Sets> {
    let content;
    syn::parenthesized!(content in meta.input);
    let listed = content.parse_terminated(Path::parse_mod_style, Token![,])?;
    let (mut paths, mut mistake) = (Vec::<Path>::new(), None);
    for path in listed {
        let text = written(&path);
        match paths.iter().any(|other| written(other) == text) {
            true => {
                let message =
                    format!("the action set `{text}` is listed twice: give each set once");
                mistake.get_or_insert(Error::new(path.span(), message));
            }
            false => paths.push(path),
        }
    }
    if paths.is_empty() {
        mistake = Some(meta.error(
            "`actions()` lists no set: write `actions` for the host's `#[actions]` block, or \
             name its sets, `actions(Scans, Options)`",
        ));
    }
    Ok(Sets {
        paths,
        span: meta.path.span(),
        mistake,
    })
}

/// A path as written, without spaces.
fn written(path: &Path) -> String {
    path.to_token_stream().to_string().replace(' ', "")
}

/// `<Set as ActionSet<Host>>`, at the set's name: a set of another host
/// is told there, once.
fn of(host: &syn::Ident, path: &Path) -> TokenStream {
    quote_spanned!(path.span()=> <#path as ::zeste::api::ActionSet<#host>>)
}

/// Each set's names, a list each: what the rules are checked against.
pub fn names(host: &syn::Ident, sets: &Sets) -> Vec<TokenStream> {
    let sets = sets.paths.iter().map(|path| of(host, path));
    sets.map(|set| quote!(#set::NAMES)).collect()
}

/// The statements that push each set's actions on `actions`.
pub fn extend(host: &syn::Ident, sets: &Sets) -> TokenStream {
    let sets = sets.paths.iter().map(|path| of(host, path));
    quote!(#(actions.extend(#sets::actions());)*)
}

/// The checks across the sets, and that the host has no anonymous block.
pub fn checks(host: &syn::Ident, sets: &Sets) -> TokenStream {
    let api = quote!(::zeste::api);
    let text = host.to_string();
    let listed = sets.paths.iter().map(|path| {
        let set = of(host, path);
        quote!((#set::NAME, #set::ROUTES))
    });
    let anonymous = format!(
        "`{text}` lists action sets (`actions(..)`) and has an anonymous `#[actions] impl \
         {text}` block: it has one or the other. Name the block, `#[actions(set = Name)]`, \
         and list it"
    );
    let mistake = (sets.mistake.as_ref()).map(Error::to_compile_error);
    quote_spanned! {sets.span=>
        #mistake

        const _: () = if let ::core::option::Option::Some(refusal) =
            &#api::action_set::refusal(#text, &[#(#listed),*])
        {
            ::core::panic!("{}", refusal.as_str())
        };

        const _: () = {
            use #api::action_set::NoBlock as _;
            ::core::assert!(!<#api::action_set::Probe<#host>>::ANONYMOUS, #anonymous);
        };
    }
}
