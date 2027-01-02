//! A row and a CTE. `CteRow` and the `{Row}Columns` struct: a CTE whose
//! rows are this row reads its columns through them (`cte.c()`), and a
//! union of such rows names its columns by them. `#[row(cte)]`: a row
//! without a model, whose columns a query gives; what a recursive CTE's
//! rows are.

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::Ident;
use syn::ext::IdentExt;
use syn::spanned::Spanned;

use super::{Field, RowDef, Source};
use crate::util::inner;

/// The fields read from a query: all but `skip`.
fn read_fields(fields: &[Field]) -> impl Iterator<Item = &Field> {
    fields.iter().filter(|f| !matches!(f.source, Source::Skip))
}

/// `CteRow` and the struct of a CTE's columns, `{Row}Columns`: one method
/// per read field, a `Typed<T>`, or a `Typed<T, Null>` for an
/// `Option<T>`.
pub(super) fn columns(row: &RowDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let (name, vis, fields) = (&row.ident, &row.vis, &row.fields);
    let columns = format_ident!("{}Columns", name);
    let doc = format!(
        "The columns of a CTE whose rows are `{name}`s, typed by its fields: what \
         `cte.c()` gives."
    );
    let names: Vec<String> = read_fields(fields)
        .map(|f| f.ident.unraw().to_string())
        .collect();
    let methods = read_fields(fields).map(|field| {
        let (ident, ty) = (&field.ident, &field.ty);
        let column = ident.unraw().to_string();
        let (value, nullity) = match inner(ty, "Option") {
            Some(inner) => (inner, quote!(#q::Null)),
            None => (ty, quote!(#q::NotNull)),
        };
        let doc = field.doc.iter();
        quote_spanned! {ident.span()=>
            #(#[doc = #doc])*
            pub fn #ident(&self) -> #q::Typed<#value, #nullity> {
                #q::row::cte_column(&self.alias, #column)
            }
        }
    });
    quote! {
        #[doc = #doc]
        #[derive(Debug, Clone)]
        #vis struct #columns {
            alias: ::std::string::String,
        }

        // A row that is never a CTE's leaves them unused.
        #[allow(dead_code)]
        impl #columns {
            #(#methods)*
        }

        impl #q::CteRow for #name {
            type Columns = #columns;
            const NAMES: &'static [&'static str] = &[#(#names),*];
            fn columns_of(alias: &str) -> #columns {
                #columns { alias: ::std::string::String::from(alias) }
            }
        }

        impl #q::UnionRow for #name {
            const NAMES: ::core::option::Option<&'static [&'static str]> =
                ::core::option::Option::Some(<#name as #q::CteRow>::NAMES);
        }
    }
}

/// A row of a model and a CTE: a row that nests another has several
/// columns for one field, so a CTE's columns cannot be named by its
/// fields; a union of its rows is still allowed, without names.
pub(super) fn of_model(row: &RowDef) -> TokenStream {
    let name = &row.ident;
    let nests = row
        .fields
        .iter()
        .any(|f| matches!(f.source, Source::Nested(_)));
    if nests {
        quote!(impl ::zeste::query::UnionRow for #name {})
    } else {
        columns(row)
    }
}

/// `#[row(cte)]`: a row without a model, whose columns a query gives
/// (`Below::columns((…))`), each held to its field. What a recursive CTE's
/// rows are: its step reads the CTE itself, which no model's path reaches.
pub(super) fn without_model(row: &RowDef) -> TokenStream {
    let (name, fields) = (&row.ident, &row.fields);
    let q = quote!(::zeste::query);
    let read: Vec<&Field> = read_fields(fields).collect();
    let params: Vec<Ident> = (0..read.len()).map(|i| format_ident!("__A{}", i)).collect();
    let bounds = read.iter().zip(&params).map(|(field, param)| {
        let ty = &field.ty;
        quote_spanned!(ty.span()=> #ty: #q::ReadAs<#param>)
    });
    let mut reads = Vec::new();
    let mut index = 0usize;
    for field in fields {
        let (ident, ty) = (&field.ident, &field.ty);
        match field.source {
            Source::Skip => reads.push(quote!(#ident: ::core::default::Default::default())),
            _ => {
                reads.push(quote!(#ident: ::zeste::db::get::<#ty>(row, start + #index)?));
                index += 1;
            }
        }
    }
    let columns_doc = format!(
        "The columns given, in `{name}`'s fields' order, each read by its field: selected, \
         they make a query's rows `{name}`s."
    );
    let cte_columns = columns(row);
    quote! {
        impl #name {
            #[doc = #columns_doc]
            pub fn columns<__L: #q::SelectList>(columns: __L) -> #q::RowColumns<#name>
            where
                #name: #q::Fits<__L::Out>,
            {
                #q::RowColumns::__new(#q::SelectList::into_items(columns))
            }
        }

        impl<#(#params),*> #q::Fits<(#(#params,)*)> for #name where #(#bounds),* {}

        impl<__M> #q::RowOf<__M> for #name {}

        impl #q::ReadsRow<#name> for #name {}

        impl #q::Output for #name {
            type Select = #q::Selected<#name>;
            fn of(select: #q::Select) -> #q::Selected<#name> {
                #q::Selected::__typed(select)
            }
        }

        impl<__M: #q::Model> #q::Readable<#name> for #q::Query<__M, #name> {
            type Shape = #q::Whole;
            fn as_select(&self) -> &#q::Select {
                #q::Query::as_select(self)
            }
        }

        impl<__M> #q::ChunkRow<__M> for #name {
            type Row = #name;
        }

        impl ::zeste::db::FromRow for #name {
            #[allow(unused_variables)]
            fn from_row(
                row: &::zeste::db::Row,
                start: usize,
            ) -> ::core::result::Result<Self, ::zeste::db::Error> {
                ::core::result::Result::Ok(#name { #(#reads),* })
            }
        }

        #cte_columns
    }
}
