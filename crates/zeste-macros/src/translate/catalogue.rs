//! `catalogue!()`: a library's list of its texts (`locale/<crate>.pot`),
//! as a value the application registers (`Application::catalogue`), so
//! that `zeste check` compares the application's translations of the
//! library with what the library has.

use proc_macro2::{Span, TokenStream};
use quote::quote;

use super::catalogues::Catalogues;
use super::placeholders;
use crate::metadata;

/// `catalogue!(pub static CATALOGUE)`: the static, and its test.
pub struct Item {
    attrs: Vec<syn::Attribute>,
    vis: syn::Visibility,
    name: syn::Ident,
}

impl syn::parse::Parse for Item {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Item> {
        let attrs = input.call(syn::Attribute::parse_outer)?;
        let vis = input.parse()?;
        input.parse::<syn::Token![static]>().map_err(|e| {
            syn::Error::new(
                e.span(),
                "`catalogue!(pub static CATALOGUE)`: a static's name",
            )
        })?;
        let name = input.parse()?;
        let _ = input.parse::<Option<syn::Token![;]>>()?;
        Ok(Item { attrs, vis, name })
    }
}

/// The macro: the library's list as a static, and a test that its list
/// (`locale/<crate>.pot`) is its code's.
pub fn catalogue(item: Item) -> syn::Result<TokenStream> {
    let value = value()?;
    let test = list_test()?;
    let (attrs, vis, name) = (&item.attrs, &item.vis, &item.name);
    Ok(quote! {
        #(#attrs)*
        #vis static #name: ::zeste::query::translate::library::Catalogue = #value;
        #test
    })
}

/// The test that the library's list is its code's texts, read as `zeste
/// messages` reads them: a text lost or added without it fails.
fn list_test() -> syn::Result<TokenStream> {
    let dir = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let crate_name = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    let sources = zeste_po::found::usual_sources(&dir);
    let expected = zeste_po::found::pot(&zeste_po::found::messages(&dir, &sources));
    let path = dir
        .join(format!("locale/{crate_name}.pot"))
        .display()
        .to_string();
    let files: Vec<std::path::PathBuf> = sources
        .iter()
        .flat_map(|s| match s.is_dir() {
            true => zeste_po::found::files(s, Some("rs")),
            false => vec![s.clone()],
        })
        .chain(zeste_po::found::template_files(&dir))
        .collect();
    let tracked = files.iter().map(|p| metadata::tracked(p));
    Ok(quote! {
        #[cfg(test)]
        #[test]
        fn zeste_catalogue_lists_the_code_s_texts() {
            #(#tracked)*
            ::zeste::query::translate::library::check_list(#expected, #path, #crate_name);
        }
    })
}

/// The library's list, as a value.
fn value() -> syn::Result<TokenStream> {
    let fail = |why: String| syn::Error::new(Span::call_site(), why);
    let catalogues = Catalogues::of_crate().map_err(fail)?;
    let Some((name, pot)) = catalogues.pot.as_ref().filter(|_| catalogues.library) else {
        return Err(fail(
            "`catalogue!()` lists a library's texts: its Cargo.toml says \
             `[package.metadata.zeste] source_language = \"en\"`"
                .to_owned(),
        ));
    };
    let Some(list) = &pot.catalogue else {
        return Err(fail(format!(
            "{} is the library's list of its texts, and it has none: `zeste messages -p {name}` \
             writes it",
            pot.name
        )));
    };
    let texts = list
        .entries
        .iter()
        .filter(|e| !e.is_header() && !e.obsolete)
        .map(|e| {
            let context = option(e.context.as_deref());
            let (id, plural) = (&e.id, option(e.plural.as_deref()));
            let mut values = placeholders::names(&e.id).unwrap_or_default();
            values.extend(
                e.plural
                    .iter()
                    .flat_map(|p| placeholders::names(p).unwrap_or_default()),
            );
            values.dedup();
            quote!(::zeste::query::translate::library::Listed {
                context: #context, id: #id, plural: #plural, values: &[#(#values),*],
            })
        });
    let (master, languages) = (&catalogues.master, &catalogues.codes);
    let tracked = catalogues.tracked.iter().map(|p| metadata::tracked(p));
    Ok(quote!({
        #(#tracked)*
        ::zeste::query::translate::library::Catalogue {
            name: #name, master: #master, languages: &[#(#languages),*], texts: &[#(#texts),*],
        }
    }))
}

/// `Some("…")` or `None`, as tokens.
pub fn option(text: Option<&str>) -> TokenStream {
    match text {
        Some(text) => quote!(::core::option::Option::Some(#text)),
        None => quote!(::core::option::Option::None),
    }
}
