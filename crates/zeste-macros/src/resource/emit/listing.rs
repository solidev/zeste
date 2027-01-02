//! How a resource's list is read: its page (`const PAGE`: size,
//! pagination, count), its search fields (`fn search`), its ordering
//! (`fn ordering`, and the names kept for a cursor), and, for a cursor,
//! the checks that each ordering name is a column, which a cursor
//! follows.

use proc_macro2::TokenStream;
use quote::quote;

use crate::resource::ResourceDef;

/// `const PAGE`, when one of `page_size`, `max_page_size`, `pagination`,
/// `count`, `max_rows`, `walk` is said: the others take their defaults (100 a page, at most
/// 50,000; the pagination and count of the application).
pub(super) fn page(def: &ResourceDef) -> Option<TokenStream> {
    let api = quote!(::zeste::api);
    let args = &def.args;
    if args.page_size.is_none()
        && args.max_page_size.is_none()
        && args.pagination.is_none()
        && args.count.is_none()
        && args.max_rows.is_none()
        && args.walk.is_none()
    {
        return None;
    }
    let size = args
        .page_size
        .as_ref()
        .map_or_else(|| quote!(100), |n| quote!(#n));
    let max = args
        .max_page_size
        .as_ref()
        .map_or_else(|| quote!(50_000), |n| quote!(#n));
    let pagination = match args.pagination.as_ref().map(|m| m.to_string()).as_deref() {
        Some("pages") => quote!(::core::option::Option::Some(#api::Pagination::Pages)),
        Some("limit_offset") => {
            quote!(::core::option::Option::Some(#api::Pagination::LimitOffset))
        }
        Some("cursor") => quote!(::core::option::Option::Some(#api::Pagination::Cursor)),
        Some(_) => quote!(::core::option::Option::Some(#api::Pagination::None)),
        None => quote!(::core::option::Option::None),
    };
    let count = match args.count.as_ref().map(|c| c.to_string()).as_deref() {
        Some("exact") => quote!(::core::option::Option::Some(#api::Count::Exact)),
        Some("estimate") => quote!(::core::option::Option::Some(#api::Count::Estimate)),
        Some(_) => quote!(::core::option::Option::Some(#api::Count::None)),
        None => quote!(::core::option::Option::None),
    };
    let max_rows = args.max_rows.as_ref().map_or_else(
        || quote!(::core::option::Option::None),
        |n| quote!(::core::option::Option::Some(#n)),
    );
    let walk = crate::walk::tokens(args.walk.map(|(ms, _)| ms));
    Some(quote!(const PAGE: #api::PageConfig = #api::PageConfig {
        size: #size,
        max_size: #max,
        pagination: #pagination,
        count: #count,
        max_rows: #max_rows,
        walk: #walk,
    };))
}

/// `fn search` (its fields, read by `check`), `fn ordering`, and the
/// ordering's held names.
pub(super) fn functions(def: &ResourceDef, search: &[TokenStream]) -> TokenStream {
    let api = quote!(::zeste::api);
    let model = &def.model;
    let ordering = def.ordering.tokens(&api, &quote!(#model));
    let held = def.ordering.held_tokens(&api, &quote!(#model));
    quote! {
        fn search() -> ::std::vec::Vec<#api::SearchField> {
            ::std::vec![#(#search),*]
        }

        fn ordering() -> #api::Ordering {
            #ordering
        }

        #held
    }
}

/// A cursor follows columns: each ordering name of a cursor resource is
/// one, or the code does not compile.
pub(super) fn cursor_checks(def: &ResourceDef) -> TokenStream {
    if !def.cursor() {
        return TokenStream::new();
    }
    let model = &def.model;
    def.ordering
        .cursor_checks(&quote!(::zeste::api), &quote!(#model))
}
