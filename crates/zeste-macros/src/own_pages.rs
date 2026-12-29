//! `#[own_pages]` on an `impl` block of a page set: its methods marked
//! `#[page(GET|POST, path = "…", detail)]` are pages of the set
//! (`books:borrow`), below its path or, with `detail`, below an object's
//! (given to the method). Their rules are the set's (`#[rule(.., actions(borrow))]`).

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, ImplItem, ItemImpl, LitStr, Result};

/// One `#[page(..)]`: its method, whether it is posted to, its path,
/// whether it is an object's.
struct OwnPage {
    method: syn::Ident,
    post: bool,
    path: String,
    detail: bool,
}

/// The block given back without its `#[page]` attributes, and `impl
/// OwnPages`.
pub fn expand(mut block: ItemImpl) -> Result<TokenStream> {
    let host = block.self_ty.clone();
    let mut pages = Vec::new();
    for item in &mut block.items {
        let ImplItem::Fn(function) = item else {
            continue;
        };
        let Some(at) = function
            .attrs
            .iter()
            .position(|a| a.path().is_ident("page"))
        else {
            continue;
        };
        let attr = function.attrs.remove(at);
        pages.push(parse(&attr, function.sig.ident.clone())?);
    }
    if pages.is_empty() {
        return Err(Error::new_spanned(
            &block.self_ty,
            "`#[own_pages]` holds pages: `#[page(GET, path = \"…\")]` on a method",
        ));
    }
    let names: Vec<String> = pages.iter().map(|p| p.method.to_string()).collect();
    let adds = pages.iter().map(|page| {
        let (method, post, path) = (&page.method, page.post, &page.path);
        let name = method.to_string();
        let helper = match page.detail {
            true => quote!(own_detail_page),
            false => quote!(own_page),
        };
        quote!(let pages = pages.page(::zeste::pages::#helper::<Self, _, _>(#post, #name, #path, Self::#method));)
    });
    Ok(quote! {
        #block
        impl ::zeste::pages::OwnPages for #host {
            const NAMES: &'static [&'static str] = &[#(#names),*];
            fn own_pages(
                pages: ::zeste::pages::Pages<<Self as ::zeste::pages::PageSet>::Lang>,
            ) -> ::zeste::pages::Pages<<Self as ::zeste::pages::PageSet>::Lang> {
                #(#adds)*
                pages
            }
        }
    })
}

/// `#[page(POST, path = "emprunter", detail)]`.
fn parse(attr: &syn::Attribute, method: syn::Ident) -> Result<OwnPage> {
    let mut page = OwnPage {
        path: method.to_string(),
        method,
        post: false,
        detail: false,
    };
    let mut verb = false;
    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("GET") || meta.path.is_ident("POST") {
            page.post = meta.path.is_ident("POST");
            verb = true;
        } else if meta.path.is_ident("path") {
            page.path = meta.value()?.parse::<LitStr>()?.value();
        } else if meta.path.is_ident("detail") {
            page.detail = true;
        } else {
            return Err(
                meta.error("unknown key: expected `GET`, `POST`, `path = \"…\"` or `detail`")
            );
        }
        Ok(())
    })?;
    if !verb {
        return Err(Error::new_spanned(
            attr,
            "a page says its method: `#[page(GET, ..)]` or `#[page(POST, ..)]`",
        ));
    }
    Ok(page)
}
