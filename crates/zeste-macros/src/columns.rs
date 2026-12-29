//! Fields generated from a model's columns: `#[zeste::serializer(..)]` and
//! `#[zeste::input(..)]`.
//!
//! A proc macro reads only its own item, so the columns come through the
//! model's macro (`model/emit/columns.rs`), a `macro_rules!` of the model's
//! name:
//!
//! 1. [`attribute`]: `#[zeste::serializer(model = Brand, ..)] struct …`
//!    becomes `Brand! { serializer (model = Brand, ..) struct … }`;
//! 2. the model's macro calls [`with_columns`] with its columns first
//!    (`data.rs` reads them);
//! 3. the target writes the struct again, its fields generated and
//!    merged with those written (`spec.rs`: the arguments; `written.rs`:
//!    the fields written; `select.rs`: which columns, in which order),
//!    under the derive it is: `serializer.rs`, `input.rs` (and
//!    `input/keys.rs`, what a column gives an input's field).
//!
//! What is generated is what a developer writes by hand, the same keys:
//! the derives do not know it was generated.

mod data;
mod i18n_one;
mod input;
mod select;
mod serializer;
mod spec;
mod written;

use proc_macro2::TokenStream;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{Error, Field, Ident, ItemStruct, Path, Result};

use data::{ColumnData, ModelColumns};

/// `#[zeste::serializer(..)]`, `#[zeste::input(..)]`: the struct handed to
/// the model's macro, which `model = …` names.
pub fn attribute(target: &str, args: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let model = spec::model_of(&args)?;
    let target = Ident::new(target, proc_macro2::Span::call_site());
    Ok(quote!(#model! { #target (#args) #item }))
}

/// What the model's macro calls: its columns, the target, its arguments,
/// the struct.
struct Call {
    model: ModelColumns,
    target: Ident,
    args: TokenStream,
    item: ItemStruct,
}

impl Parse for Call {
    fn parse(input: ParseStream) -> Result<Self> {
        let model = input.parse()?;
        let target = input.parse()?;
        let args;
        syn::parenthesized!(args in input);
        Ok(Call {
            model,
            target,
            args: args.parse()?,
            item: input.parse()?,
        })
    }
}

/// `zeste::__private::with_columns!`: the struct written by its target.
pub fn with_columns(input: TokenStream) -> Result<TokenStream> {
    let call: Call = syn::parse2(input)?;
    match call.target.to_string().as_str() {
        "serializer" => serializer::expand(call.model, call.args, call.item),
        "input" => input::expand(call.model, call.args, call.item),
        _ => Err(Error::new(call.target.span(), "unknown target")),
    }
}

/// The struct's fields, taken out of it: a unit struct has none.
fn struct_fields(mut item: ItemStruct) -> Result<(ItemStruct, Vec<Field>)> {
    let fields = match std::mem::replace(&mut item.fields, syn::Fields::Unit) {
        syn::Fields::Named(named) => named.named.into_iter().collect(),
        syn::Fields::Unit => Vec::new(),
        syn::Fields::Unnamed(f) => {
            return Err(Error::new(
                f.span(),
                "the fields of a serializer or an input are named",
            ));
        }
    };
    item.semi_token = None;
    Ok((item, fields))
}

/// The struct derives what the attribute derives: the derive below it
/// would see the struct before its fields are generated.
fn refuse_derives(item: &ItemStruct, attribute: &str, derived: &[&str]) -> Result<()> {
    for attr in item.attrs.iter().filter(|a| a.path().is_ident("derive")) {
        let paths = attr.parse_args_with(
            syn::punctuated::Punctuated::<Path, syn::Token![,]>::parse_terminated,
        )?;
        for path in paths {
            if derived
                .iter()
                .any(|d| path.segments.last().is_some_and(|s| s.ident == d))
            {
                let list = match derived {
                    [a, b] => format!("`{a}` and `{b}`"),
                    [a, b, c] => format!("`{a}`, `{b}` and `{c}`"),
                    _ => format!("`{}`", derived.join("`, `")),
                };
                return Err(Error::new(
                    path.span(),
                    format!(
                        "`#[zeste::{attribute}]` derives {list} itself: remove them from `#[derive(..)]`"
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// A column's type without its `Option`: as the model writes it when it
/// reads the same everywhere, through `ColumnType<M, name>` otherwise.
fn column_type(model_path: &Path, column: &ColumnData) -> TokenStream {
    if column.portable {
        return column.ty.clone();
    }
    let name = crate::util::column_name_type(&column.name());
    match column.key {
        true => quote!(::zeste::query::KeyType<#model_path, #name>),
        false => quote!(::zeste::query::ColumnType<#model_path, #name>),
    }
}

/// A generated field's doc: the column, its type in words, its length,
/// then the model's doc comment.
fn column_doc(model: &ModelColumns, column: &ColumnData) -> String {
    let ty = words(&column.ty);
    let ty = match column.nullable {
        true => format!("Option<{ty}>"),
        false => ty,
    };
    let mut doc = format!(
        " The column `{}` of `{}`: `{ty}`",
        column.name(),
        model.name
    );
    if let Some(n) = &column.max_length {
        doc.push_str(&format!(", at most {n} characters"));
    }
    doc.push('.');
    if let Some(own) = &column.doc {
        doc.push_str("\n\n");
        doc.push_str(&own.value());
    }
    doc
}

/// A type's tokens as a developer writes them: `Vec<String>`, not
/// `Vec < String >`.
fn words(ty: &TokenStream) -> String {
    let mut out = ty.to_string();
    for (spaced, tight) in [
        (" :: ", "::"),
        (" <", "<"),
        ("< ", "<"),
        (" >", ">"),
        (" !", "!"),
        ("! ", "!"),
        ("( ", "("),
        (" )", ")"),
        (" ,", ","),
    ] {
        out = out.replace(spaced, tight);
    }
    out
}
