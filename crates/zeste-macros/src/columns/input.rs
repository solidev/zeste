//! `#[zeste::input(model = M, ..)]`: the struct written again with a field
//! per column the input may write, then `#[derive(Debug, Input)]` and the
//! `#[input(..)]` it reads.
//!
//! What a generated field gets from its column is what a developer writes
//! by hand (`input/keys.rs`): its type (`Option<Option<T>>` when
//! nullable), `max_length`, `allow_blank` (nullable text, or text whose
//! default is empty), a key's relation name and `fk`, `optional` for a
//! `db_default`, `default` for a Rust one, and the model's unique sets on
//! the struct. A field written with a column's name takes the same keys
//! under its own; `allow_blank = false` turns that rule off, `fk = false`
//! the key's check. `fk = false` on the struct gives no field `fk`.

mod keys;

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::{Error, Field, Ident, ItemStruct, Result};

use super::data::ModelColumns;
use super::spec::Spec;
use super::written::{self, Written};
use super::{refuse_derives, struct_fields};

/// The keys that make a written field no column's: it writes none, or
/// another one.
const OTHERS: [&str; 3] = ["skip", "m2m", "column"];

/// The struct, its columns generated.
pub(super) fn expand(
    model: ModelColumns,
    args: TokenStream,
    item: ItemStruct,
) -> Result<TokenStream> {
    let spec = Spec::parse(args, &["fk"], &["validate", "unique"])?;
    refuse_derives(&item, "input", &["Debug", "Input"])?;
    let (mut item, fields) = struct_fields(item)?;
    let written = written::classify(fields, &model, &[], "input", &OTHERS, |ident| {
        format!(
            "`{}` is not a column of `{}`: a field that writes none says so (`skip`, \
             `m2m = …`), or `column = …` names the column",
            ident.unraw(),
            model.name
        )
    })?;
    // A binary column only when named (Django's `BinaryField` is not
    // editable).
    let named_only = |i: usize| !model.columns[i].binary;
    let why_not = |i| unwritable(&model, i);
    let chosen = super::select::choose(&model, &spec, &written, why_not, named_only)?;
    let mut out: Vec<Field> = Vec::new();
    let mut generated: Vec<Ident> = Vec::new();
    for index in chosen.before.iter().copied() {
        out.push(keys::generated(&model, &spec, index)?);
        generated.push(model.columns[index].field().clone());
    }
    for w in written {
        out.push(match w {
            Written::Override(field, index) => {
                if let Some(why) = unwritable(&model, index) {
                    let name = field.ident.as_ref().expect("named").unraw().to_string();
                    return Err(Error::new_spanned(&field.ident, why.replace("{}", &name)));
                }
                keys::overridden(&model, &spec, field, index)?
            }
            Written::Other(field) => {
                written::no_inference(
                    &field,
                    "`_` takes a column's type: this field writes no column of its name, its \
                     type is written",
                )?;
                field
            }
        });
    }
    for index in chosen.after.iter().copied() {
        out.push(keys::generated(&model, &spec, index)?);
        generated.push(model.columns[index].field().clone());
    }
    let uniques = keys::unique_sets(&model, &spec, &out);
    item.fields = syn::Fields::Named(syn::parse_quote!({ #(#out),* }));
    let derive_args = spec.derive_args();
    Ok(quote! {
        #[derive(::core::fmt::Debug, ::zeste::Input)]
        #[input(#derive_args #(, #uniques)* , generated(#(#generated),*))]
        #item
    })
}

/// Why an input does not write the column, `{}` its name: the model's key
/// (unless the model gives it, `manual_key`), a generated column, a
/// column read through SQL.
fn unwritable(model: &ModelColumns, index: usize) -> Option<&'static str> {
    let column = &model.columns[index];
    let key = column.pk && !model.manual_key;
    (key || column.generated || column.read).then_some(
        "`{}` is not written by an input: the model's key, a generated column or one read \
         through SQL",
    )
}
