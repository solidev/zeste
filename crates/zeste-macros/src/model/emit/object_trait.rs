//! `impl Object` of a model with a key: its insert, its update of some
//! columns, each column's value (what the upserts and the bulk writes
//! take), the element types of its array columns, and `impl ColumnOf`
//! of its column enum.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::model::uniques::written;
use crate::model::{Column, ModelDef};
use crate::util::inner;

/// The impls, `key` the model's key column.
pub(super) fn object_impl(model: &ModelDef, key: &Column) -> TokenStream {
    let q = quote!(::zeste::query);
    let ident = &model.ident;
    let (column_enum, unique_enum) = (
        format_ident!("{ident}Column"),
        format_ident!("{ident}Unique"),
    );
    let valued: Vec<&Column> = model
        .columns
        .iter()
        .filter(|c| c.name == key.name || written(model, &c.name))
        .collect();
    let names = valued.iter().map(|c| &c.name);
    let values = valued.iter().map(|c| {
        let (method, field) = (&c.method, &c.field);
        quote!(#q::object::operand(Self::#method(), ::core::clone::Clone::clone(&self.#field)))
    });
    let arrays = arrays(&valued);
    quote! {
        impl #q::Object for #ident {
            type Column = #column_enum;
            type Unique = #unique_enum;
            type Arrays = (#(#arrays,)*);

            fn column_name(column: #column_enum) -> &'static str {
                column.name()
            }

            fn insert_of(&self) -> #q::Insert<Self> {
                self.__insert()
            }

            fn update_of(&self, columns: &[#column_enum]) -> #q::Update<Self> {
                self.__update(columns)
            }

            fn value_of(&self, column: &str) -> ::core::option::Option<#q::Expr> {
                match column {
                    #(#names => ::core::option::Option::Some(#values),)*
                    _ => ::core::option::Option::None,
                }
            }
        }

        impl #q::ColumnOf<#ident> for #column_enum {
            fn column(self) -> #column_enum {
                self
            }
        }
    }
}

/// The element types of the written array columns (a `Vec<T>`; a
/// `Vec<u8>` is refused, a binary column is `Bytes`): a bulk write sends
/// each as text.
fn arrays(valued: &[&Column]) -> Vec<syn::Type> {
    valued
        .iter()
        .filter_map(|c| syn::parse2::<syn::Type>(c.path_type.clone()).ok())
        .filter_map(|ty| inner(&ty, "Vec").cloned())
        .filter(|element| !crate::util::is(element, "u8"))
        .collect()
}
