//! What the attributes that generate fields from a model read of it
//! (`#[zeste::serializer]`, `#[zeste::input]`, the `columns` module):
//!
//! - `__zeste_default_<name>()`, a column's Rust `default`;
//! - `ColumnValue<name>` for each key column and each column whose type
//!   is not written the same everywhere (`BrandType`, `Timestamp`):
//!   the type a generated field names where the model's own may not be in
//!   scope;
//! - the model's macro: a hidden `macro_rules!` exported under a name of
//!   its own (`__zeste_columns_<table>_<hash>`), re-exported beside the
//!   struct under the model's name, which holds the columns and hands
//!   them, with what it is called with, to `zeste::__private::with_columns!`.
//!
//! The data's shape is `columns::data`'s, which reads it.
//!
//! And, for the check of a resource that creates (its input, behaviours
//! and hooks write every column a creation needs), `Model::REQUIRED` and
//! `Model::BEHAVIOUR_WRITES`.

use proc_macro2::{Punct, Spacing, TokenStream};
use quote::{format_ident, quote};

use crate::model::{Column, ModelDef, RelationKind};
use crate::util::{column_name_type, flatten_invisible, portable};

/// `impl ColumnValue<name>` for each key column and each column of a type
/// that is not portable.
pub(super) fn column_values(model: &ModelDef) -> TokenStream {
    let ident = &model.ident;
    let impls = model
        .columns
        .iter()
        .filter(|c| c.key_prefix.is_some() || !portable(&c.value_type))
        .map(|c| {
            let (ty, name) = (&c.path_type, column_name_type(&c.name));
            quote!(impl ::zeste::query::ColumnValue<#name> for #ident { type Value = #ty; })
        });
    quote!(#(#impls)*)
}

/// The model's macro and its re-export under the model's name.
pub(super) fn columns_macro(model: &ModelDef) -> TokenStream {
    let (ident, vis) = (&model.ident, &model.vis);
    let hidden = hidden_name(model);
    let dollar = Punct::new('$', Spacing::Alone);
    let header = header(model);
    let columns = model.columns.iter().map(|c| column(model, c));
    let uniques = uniques(model);
    quote! {
        // A model in a function (a doctest's) has its macro there too.
        #[allow(non_local_definitions)]
        #[doc(hidden)]
        #[macro_export]
        macro_rules! #hidden {
            (#dollar(#dollar rest:tt)*) => {
                ::zeste::__private::with_columns! {
                    [#header]
                    [#(#columns)*]
                    [#uniques]
                    #dollar(#dollar rest)*
                }
            };
        }
        #[doc(hidden)]
        #[allow(unused_imports)]
        #vis use #hidden as #ident;
    }
}

/// `__zeste_columns_<table>_<hash>`: exported macros share their crate's
/// root, so the name is the table's, with a hash of the model's name and
/// place for two models of one table in one crate (tests do it).
fn hidden_name(model: &ModelDef) -> syn::Ident {
    let table: String = model
        .table
        .value()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let start = model.ident.span().start();
    let place = format!("{}:{}:{}", model.ident, start.line, start.column);
    let mut hash: u32 = 0x811c_9dc5;
    for byte in place.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format_ident!("__zeste_columns_{table}_{hash:08x}")
}

/// `model(Brand) table("catalog_brand") manual_key?`.
fn header(model: &ModelDef) -> TokenStream {
    let (ident, table) = (&model.ident, &model.table);
    let manual = model.args.manual_key.then(|| quote!(manual_key));
    quote!(model(#ident) table(#table) #manual)
}

/// One column: `{ field (Type) flags… }`.
fn column(model: &ModelDef, c: &Column) -> TokenStream {
    let field = &c.field;
    let value = &c.value_type;
    let ty = flatten_invisible(quote!(#value));
    let named = [
        (c.schema.nullable, quote!(nullable)),
        (c.name == model.pk.value(), quote!(pk)),
        (c.key_prefix.is_some(), quote!(key)),
        (crate::util::is(&c.value_type, "String"), quote!(text)),
        (blank_default(c), quote!(blank_default)),
        (last_is(&c.value_type, "File"), quote!(file)),
        (last_is(&c.value_type, "Timestamp"), quote!(time)),
        (last_is(&c.value_type, "Bytes"), quote!(binary)),
        (c.schema.default.is_some(), quote!(db_default)),
        (c.rust_default.is_some(), quote!(default)),
        (c.schema.generated.is_some(), quote!(generated)),
        (c.schema.read.is_some(), quote!(read)),
        (c.schema.unique, quote!(unique)),
        (portable(&c.value_type), quote!(portable)),
    ];
    let mut flags: Vec<TokenStream> = named
        .into_iter()
        .filter_map(|(on, flag)| on.then_some(flag))
        .collect();
    if let Some(relation) = relation_of(model, c) {
        flags.push(quote!(fk(#relation)));
    }
    if let Some(n) = &c.max_length {
        flags.push(quote!(max_length(#n)));
    }
    if let Some(format) = &c.format {
        let word = format.word();
        flags.push(quote!(format(#word)));
    }
    if let Some(doc) = &c.doc {
        flags.push(quote!(doc(#doc)));
    }
    quote!({ #field (#ty) #(#flags)* })
}

/// The relation a key column is sent under: its `#[fk(Model)]`'s, or,
/// for a key declared by its table, the column without `_id`.
fn relation_of(model: &ModelDef, c: &Column) -> Option<syn::Ident> {
    let by_model = model.relations.iter().find_map(|r| match &r.kind {
        RelationKind::Fk { column, .. } if *column == c.name => Some(r.name.clone()),
        _ => None,
    });
    let by_table = || {
        model.by_table.iter().find(|k| k.column == c.name).map(|_| {
            let stem = c.name.strip_suffix("_id").unwrap_or(&c.name);
            syn::Ident::new(stem, c.field.span())
        })
    };
    by_model.or_else(by_table)
}

/// A type named so, whatever its path: `Timestamp` (what `times =
/// local` formats), `File` (`zeste::db::types::File`, an input's upload).
fn last_is(ty: &syn::Type, name: &str) -> bool {
    matches!(ty, syn::Type::Path(p)
        if p.path.segments.last().is_some_and(|s| s.ident == name))
}

/// A text whose default is empty: an input lets it be blank, as Django's
/// `blank=True` that goes with `default=""`.
fn blank_default(c: &Column) -> bool {
    let sql = c.schema.default.as_ref().map(syn::LitStr::value);
    let sql_empty = sql.is_some_and(|sql| sql.starts_with("''"));
    let rust_empty = c.rust_default.as_ref().is_some_and(|value| {
        let words = quote!(#value).to_string().replace(' ', "");
        [
            "String::new()",
            "String::default()",
            "Default::default()",
            "\"\".into()",
            "\"\".to_owned()",
            "\"\".to_string()",
            "String::from(\"\")",
        ]
        .contains(&words.as_str())
    });
    crate::util::is(&c.value_type, "String") && (sql_empty || rust_empty)
}

/// The model's unique sets without a condition: `unique("a", "b")`
/// each.
fn uniques(model: &ModelDef) -> TokenStream {
    let sets = model
        .declared_uniques
        .iter()
        .filter(|u| u.condition.is_none())
        .map(|u| {
            let names = &u.columns;
            quote!(unique(#(#names),*))
        });
    quote!(#(#sets)*)
}

/// `__zeste_default_<name>()` for each column with a Rust `default`: what a
/// generated input writes on a creation, typed by the column (a mistake is
/// the model's).
pub(super) fn defaults(model: &ModelDef) -> TokenStream {
    let functions: Vec<TokenStream> = model
        .columns
        .iter()
        .filter_map(|c| {
            let (value, ty) = (c.rust_default.as_ref()?, &c.path_type);
            let function = format_ident!("__zeste_default_{}", c.name);
            Some(quote! {
                #[doc(hidden)]
                pub fn #function() -> #ty {
                    #value
                }
            })
        })
        .collect();
    if functions.is_empty() {
        return TokenStream::new();
    }
    let ident = &model.ident;
    quote!(impl #ident { #(#functions)* })
}

/// `REQUIRED`, `SENT` (each column's name as sent: a key's relation)
/// and `BEHAVIOUR_WRITES` (each behaviour's `WRITES`), in `impl Model`.
pub(super) fn creation(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let required = model
        .columns
        .iter()
        .filter(|c| required(model, c))
        .map(|c| {
            let column = &c.name;
            let sent = relation_of(model, c).map_or_else(|| c.name.clone(), |r| r.to_string());
            let sentence = format!(
                "a creation of `{}` needs `{column}` (NOT NULL, no default), and neither the \
             resource's input nor a behaviour writes it: write it in the input, give the column \
             a `db_default`, or say that the hooks write it, `hooks_write({sent})`",
                model.ident
            );
            quote!(#q::Required { column: #column, sent: #sent, sentence: #sentence })
        });
    let ident = &model.ident;
    let behaviours = model
        .args
        .behaviours
        .iter()
        .map(|b| quote!(<#b as #q::ModelBehaviour<#ident>>::WRITES));
    let sent = model.columns.iter().map(|c| {
        let column = &c.name;
        let sent = relation_of(model, c).map_or_else(|| c.name.clone(), |r| r.to_string());
        quote!((#column, #sent))
    });
    quote! {
        const REQUIRED: &'static [#q::Required] = &[#(#required),*];
        const SENT: &'static [(&'static str, &'static str)] = &[#(#sent),*];
        const BEHAVIOUR_WRITES: &'static [&'static [&'static str]] = &[#(#behaviours),*];
    }
}

/// A column a creation must write: `NOT NULL`, no default, not made by
/// the database (an identity key, a generated column).
fn required(model: &ModelDef, c: &Column) -> bool {
    let own_key = c.name == model.pk.value() && !model.args.manual_key;
    !c.schema.nullable && c.schema.default.is_none() && c.schema.generated.is_none() && !own_key
}

/// Each `#[column(format = ..)]` held to its column's type: a format that is
/// not for it does not compile.
pub(super) fn formats(model: &ModelDef) -> TokenStream {
    let formats = (model.columns.iter())
        .filter_map(|c| Some(c.format.as_ref()?.kind(&c.value_type)))
        .map(|kind| quote!(const _: fn() = || #kind;));
    quote!(#(#formats)*)
}
