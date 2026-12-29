//! `#[zeste::pages::page(GET, "livres/{slug}")]` on an `async fn`: a
//! function page whose segments are its arguments. The macro checks, when
//! the code compiles, that each `{segment}` of its paths is an argument
//! after `page` and each such argument a segment, and writes `fn name() ->
//! Page<L>`: the page named after the function, its paths, its handler
//! reading each segment as its argument's type (a value that does not
//! parse is the 404 page, as `page.segment(..)` answers).

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Error, FnArg, Ident, ItemFn, LitStr, Pat, Result, Token};

/// The attribute's arguments: the method, the paths, the name.
struct Args {
    post: bool,
    paths: Paths,
    name: Option<LitStr>,
}

/// `"livres/{slug}"`, the same in every language, or `path(Fr = "…",
/// En = "…")`.
enum Paths {
    Same(LitStr),
    Each(Vec<(Ident, LitStr)>),
}

impl Paths {
    /// Each path, with its language's variant when it has one.
    fn all(&self) -> Vec<(Option<&Ident>, &LitStr)> {
        match self {
            Paths::Same(path) => vec![(None, path)],
            Paths::Each(each) => each.iter().map(|(l, p)| (Some(l), p)).collect(),
        }
    }
}

impl Parse for Args {
    fn parse(input: ParseStream) -> Result<Args> {
        let verb: Ident = input.parse()?;
        let post = match verb.to_string().as_str() {
            "GET" => false,
            "POST" => true,
            _ => return Err(Error::new(verb.span(), METHOD)),
        };
        let mut paths = None;
        let mut name = None;
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            if input.peek(LitStr) {
                paths = Some(Paths::Same(input.parse()?));
                continue;
            }
            let key: Ident = input.parse()?;
            match key.to_string().as_str() {
                "name" => {
                    input.parse::<Token![=]>()?;
                    name = Some(input.parse()?);
                }
                "path" => paths = Some(each_path(input)?),
                _ => return Err(Error::new(key.span(), KEYS)),
            }
        }
        let paths = paths.ok_or_else(|| Error::new(verb.span(), NO_PATH))?;
        Ok(Args { post, paths, name })
    }
}

const METHOD: &str =
    "a page says its method first: `#[page(GET, \"…\")]` or `#[page(POST, \"…\")]`";
const KEYS: &str = "unknown key: expected a path (`\"livres/{slug}\"`), `path(Fr = \"…\", En = \"…\")` or `name = \"…\"`";
const NO_PATH: &str =
    "a page says its path: `#[page(GET, \"livres/{slug}\")]`, or `path(Fr = \"…\", En = \"…\")`";

/// `(Fr = "livres/{slug}", En = "books/{slug}")`.
fn each_path(input: ParseStream) -> Result<Paths> {
    let content;
    syn::parenthesized!(content in input);
    let mut each = Vec::new();
    while !content.is_empty() {
        let lang: Ident = content.parse()?;
        content.parse::<Token![=]>()?;
        each.push((lang, content.parse()?));
        if !content.is_empty() {
            content.parse::<Token![,]>()?;
        }
    }
    if each.is_empty() {
        return Err(content.error(NO_PATH));
    }
    Ok(Paths::Each(each))
}

/// The function's segments: each argument after `page`, its name and type.
struct Segment {
    name: Ident,
    ty: syn::Type,
}

/// `fn name() -> Page<L>`, the function kept inside it.
pub fn expand(args: TokenStream, mut function: ItemFn) -> Result<TokenStream> {
    let args: Args = syn::parse2(args)?;
    let (call_type, segments) = arguments(&function)?;
    check_segments(&args.paths, &segments)?;
    let outer = function.sig.ident.clone();
    let name = args.name.map_or(outer.to_string(), |n| n.value());
    let vis = function.vis.clone();
    let docs: Vec<_> = function
        .attrs
        .iter()
        .filter(|a| a.path().is_ident("doc"))
        .cloned()
        .collect();
    function.attrs.retain(|a| !a.path().is_ident("doc"));
    function.sig.ident = format_ident!("__{}_page", outer);
    function.vis = syn::Visibility::Inherited;
    let inner = &function.sig.ident;
    let lang = quote!(<#call_type as ::zeste::pages::OfLanguage>::Lang);
    let new = match args.post {
        true => quote!(::zeste::pages::Page::<#lang>::post(#name)),
        false => quote!(::zeste::pages::Page::<#lang>::get(#name)),
    };
    let paths = args
        .paths
        .all()
        .into_iter()
        .map(|(variant, path)| match variant {
            Some(variant) => quote!(.path(<#lang>::#variant, #path)),
            None => quote!(.every_path(#path)),
        });
    let reads = segments.iter().map(|Segment { name, ty }| {
        let text = name.to_string();
        quote!(let #name: #ty = page.segment(#text)?;)
    });
    let names = segments.iter().map(|s| &s.name);
    Ok(quote! {
        #(#docs)*
        #vis fn #outer() -> ::zeste::pages::Page<#lang> {
            #function
            #new #(#paths)* .to(|page: #call_type| async move {
                #(#reads)*
                #inner(page, #(#names),*).await
            })
        }
    })
}

/// The type of the function's first argument (its `PageCall<L>`), and
/// its segments.
fn arguments(function: &ItemFn) -> Result<(syn::Type, Vec<Segment>)> {
    if function.sig.asyncness.is_none() {
        return Err(Error::new_spanned(
            function.sig.fn_token,
            "a page is an `async fn`: `async fn book(page: PageCall, slug: String) -> Result<Html, PageError>`",
        ));
    }
    let mut inputs = function.sig.inputs.iter();
    let first = match inputs.next() {
        Some(FnArg::Typed(first)) => (*first.ty).clone(),
        _ => {
            return Err(Error::new_spanned(
                &function.sig,
                "a page's first argument is its call: `page: PageCall` (`PageCall<Lang>`)",
            ));
        }
    };
    let mut segments = Vec::new();
    for input in inputs {
        let FnArg::Typed(typed) = input else {
            return Err(Error::new_spanned(
                input,
                "a page is a function, not a method",
            ));
        };
        let Pat::Ident(ident) = &*typed.pat else {
            return Err(Error::new_spanned(
                &typed.pat,
                "a segment's argument is named as its segment: `slug: String`",
            ));
        };
        segments.push(Segment {
            name: ident.ident.clone(),
            ty: (*typed.ty).clone(),
        });
    }
    Ok((first, segments))
}

/// Each path's segments are the arguments, no more, no fewer.
fn check_segments(paths: &Paths, segments: &[Segment]) -> Result<()> {
    let arguments: Vec<String> = segments.iter().map(|s| s.name.to_string()).collect();
    for (_, path) in paths.all() {
        let named = names(&path.value());
        // An argument first: a typo (`slg`) is said where it is.
        if let Some(extra) = segments
            .iter()
            .find(|s| !named.contains(&s.name.to_string()))
        {
            let has = match named.is_empty() {
                true => "none".to_owned(),
                false => named
                    .iter()
                    .map(|n| format!("`{{{n}}}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            return Err(Error::new(
                extra.name.span(),
                format!(
                    "`{}` is no segment of the path `{}` (its segments: {has}): each argument \
                     after `page` is a segment, named as in the path",
                    extra.name,
                    path.value()
                ),
            ));
        }
        if let Some(missing) = named.iter().find(|n| !arguments.contains(n)) {
            return Err(Error::new(
                path.span(),
                format!(
                    "the path `{}` has the segment `{{{missing}}}`, which no argument takes: \
                     `{missing}: String` (or the type it is read as) after `page`",
                    path.value()
                ),
            ));
        }
    }
    Ok(())
}

/// The segments' names of a path (`livres/{slug}`: `slug`).
fn names(path: &str) -> Vec<String> {
    path.split('/')
        .filter_map(|p| p.strip_prefix('{').and_then(|p| p.strip_suffix('}')))
        .map(str::to_owned)
        .collect()
}
