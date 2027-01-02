//! What an export writes: `impl Export`, its parts in the fields' order
//! (a `ColumnDef` that reads a field of the output, as JSON, or by a
//! function; a `ColumnsDef` whose function makes several), then the
//! checks that each field of the output a column reads is one.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::ext::IdentExt;
use syn::{Ident, LitStr};

use super::{ColumnArgs, ExportArgs, Part};

/// `impl Export` for `name`, and the checks of the fields it reads.
pub(super) fn all(name: &Ident, args: &ExportArgs, parts: &[Part]) -> TokenStream {
    let api = quote!(::zeste::api);
    let of = &args.of;
    let mut defs = Vec::new();
    let mut checks = Vec::new();
    for part in parts {
        let (def, needs) = match part {
            Part::Column { ident, c } => column(args, ident, c),
            Part::Columns { with, c } => columns(args, with, c),
        };
        defs.push(def);
        checks.extend(needs.iter().map(|field| {
            let message = format!("`{field}` is not a field of the exported output");
            quote! {
                const _: () = ::core::assert!(#api::export::has_field(<#of as #api::Serializer>::FIELDS, #field), #message);
            }
        }));
    }
    let export_name = args.name.clone().unwrap_or_else(|| lit(&name.to_string()));
    let sheet = args.sheet.clone().unwrap_or_else(|| lit(&name.to_string()));
    quote! {
        impl #api::export::Export for #name {
            type Of = #of;
            fn def() -> #api::export::ExportDef<#of> {
                #api::export::ExportDef {
                    name: #export_name,
                    sheet: #sheet,
                    parts: ::std::vec![#(#defs),*],
                }
            }
        }
        #(#checks)*
    }
}

/// A string literal, for a name the export makes up.
fn lit(s: &str) -> LitStr {
    LitStr::new(s, Span::call_site())
}

/// The column's style and header style: its own, else the export's.
fn style_of(args: &ExportArgs, c: &ColumnArgs) -> (TokenStream, TokenStream) {
    let opt_lit =
        |l: &Option<LitStr>, default: &Option<LitStr>| match l.as_ref().or(default.as_ref()) {
            Some(l) => quote!(::core::option::Option::Some(#l)),
            None => quote!(::core::option::Option::None),
        };
    (
        opt_lit(&c.style, &args.style),
        opt_lit(&c.header_style, &args.header_style),
    )
}

/// The column's width, if it gives one.
fn width_of(c: &ColumnArgs) -> TokenStream {
    match c.width {
        Some(w) => quote!(::core::option::Option::Some(#w)),
        None => quote!(::core::option::Option::None),
    }
}

/// A `ColumnDef`, and the output's fields it reads: what `from` names (the
/// field of its name by default) is read as JSON; `with`'s function reads
/// the typed output.
fn column(args: &ExportArgs, ident: &Ident, c: &ColumnArgs) -> (TokenStream, Vec<String>) {
    let (api, of) = (quote!(::zeste::api), &args.of);
    let key = c
        .key
        .clone()
        .unwrap_or_else(|| lit(&ident.unraw().to_string()));
    let label = c
        .label
        .clone()
        .unwrap_or_else(|| lit(&ident.unraw().to_string()));
    let (style, header) = style_of(args, c);
    let width = width_of(c);
    let mut needs = c.needs.clone();
    let read = match &c.with {
        Some(with) => quote! {
            #api::export::Read::Typed({
                fn read(o: &#of) -> #api::export::Cell {
                    ::core::convert::Into::<#api::export::Cell>::into(#with(o))
                }
                read
            })
        },
        None => {
            let path = match c.from.is_empty() {
                true => vec![ident.unraw().to_string()],
                false => c.from.clone(),
            };
            needs.insert(0, path[0].clone());
            let segments = path.iter().map(|s| lit(s));
            quote!(#api::export::Read::Json(&[#(#segments),*]))
        }
    };
    let names = needs.iter().map(|n| lit(n));
    let def = quote! {
        #api::export::Part::Column(#api::export::ColumnDef {
            key: #key,
            label: #label,
            width: #width,
            style: #style,
            header_style: #header,
            needs: &[#(#names),*],
            read: #read,
        })
    };
    (def, needs)
}

/// A `ColumnsDef`: the columns `with`'s function makes, and the output's
/// fields it reads.
fn columns(args: &ExportArgs, with: &syn::Path, c: &ColumnArgs) -> (TokenStream, Vec<String>) {
    let (api, of) = (quote!(::zeste::api), &args.of);
    let (style, header) = style_of(args, c);
    let width = width_of(c);
    let needs = c.needs.iter().map(|n| lit(n));
    let def = quote! {
        #api::export::Part::Columns(#api::export::ColumnsDef {
            needs: &[#(#needs),*],
            style: #style,
            header_style: #header,
            width: #width,
            read: {
                fn read(o: &#of) -> ::std::vec::Vec<(::std::string::String, ::std::string::String, #api::export::Cell)> {
                    #with(o)
                }
                read
            },
        })
    };
    (def, c.needs.clone())
}
