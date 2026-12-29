//! A model's embeddings (zeste's feature `embed`):
//!
//! - `#[embed(text = ArticleText, into = embedding, model =
//!   embedding_model, stored_text = embedded_text)]`: a vector of the row
//!   in its own column, made from the text `ArticleText` (a `Row` of the
//!   model implementing `EmbedText`) gives; the model's name and the text
//!   kept beside it when columns are named for them;
//! - `#[embed(into = Embedding, by = article_id, kind = Kind::Rich, text =
//!   RichText)]`: a vector of the row in a side table, one row per source
//!   row and kind;
//! - `#[embeddings(kind = kind, vector = embedding, model =
//!   embedding_model, text = full_libelle)]` on that side table's model.
//!
//! Written: `impl Embedded` (the fillers) and `impl EmbeddingStore`, each
//! column named checked by calling its path.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{DeriveInput, Error, Expr, Ident, Result, Type};

/// One `#[embed(..)]`.
struct Embed {
    text: syn::Path,
    into: Into,
    span: Span,
}

/// Where its vectors go.
#[allow(
    clippy::large_enum_variant,
    reason = "a few per model, read once by the derive"
)]
enum Into {
    /// `into = column, model = column, stored_text = column`.
    Inline {
        vector: Ident,
        model: Option<Ident>,
        stored: Option<Ident>,
    },
    /// `into = Store, by = column, kind = expr`.
    Side {
        store: syn::Path,
        by: Ident,
        kind: Expr,
    },
}

/// The derive's items for `#[embed]` and `#[embeddings]`, or none.
pub(super) fn emit(
    input: &DeriveInput,
    model: &Ident,
    types: &[(String, Type)],
) -> Result<TokenStream> {
    let mut embeds = Vec::new();
    let mut store = None;
    for attr in &input.attrs {
        let ours = attr.path().is_ident("embed") || attr.path().is_ident("embeddings");
        if ours && !cfg!(feature = "embed") {
            {
                return Err(Error::new_spanned(
                    attr,
                    "`#[embed]` and `#[embeddings]` need zeste's feature `embed`: `zeste = { version = \"…\", features = [\"embed\"] }`",
                ));
            }
        }
        if attr.path().is_ident("embed") {
            embeds.push(parse_embed(attr)?);
        } else if attr.path().is_ident("embeddings") {
            store = Some(store_impl(attr, model, types)?);
        }
    }
    let fillers = (!embeds.is_empty()).then(|| {
        let fillers = embeds.iter().map(|e| filler(e, model, types));
        let fillers: Result<Vec<_>> = fillers.collect();
        fillers.map(|fillers| {
            quote! {
                impl ::zeste::embed::Embedded for #model {
                    fn fillers() -> ::std::vec::Vec<::zeste::embed::Filler> {
                        ::std::vec![#(#fillers),*]
                    }
                }
            }
        })
    });
    let fillers = fillers.transpose()?;
    Ok(quote!(#fillers #store))
}

fn parse_embed(attr: &syn::Attribute) -> Result<Embed> {
    let (mut text, mut into, mut model, mut stored, mut by, mut kind) =
        (None, None, None, None, None, None);
    attr.parse_nested_meta(|meta| {
        let key = |k: &str| meta.path.is_ident(k);
        if key("text") {
            text = Some(meta.value()?.parse::<syn::Path>()?);
        } else if key("into") {
            into = Some(meta.value()?.parse::<syn::Path>()?);
        } else if key("model") {
            model = Some(meta.value()?.parse::<Ident>()?);
        } else if key("stored_text") {
            stored = Some(meta.value()?.parse::<Ident>()?);
        } else if key("by") {
            by = Some(meta.value()?.parse::<Ident>()?);
        } else if key("kind") {
            kind = Some(meta.value()?.parse::<Expr>()?);
        } else {
            return Err(meta.error(
                "expected `text = Row`, `into = …`, and inline `model = column`, `stored_text = column`, \
                 or for a side table `by = column`, `kind = …`",
            ));
        }
        Ok(())
    })?;
    let span = proc_macro2::Span::call_site();
    let text = text.ok_or_else(|| Error::new_spanned(attr, "`#[embed]` says what its text is: `text = Row`, a `Row` of the model implementing `zeste::embed::EmbedText`"))?;
    let into = into.ok_or_else(|| Error::new_spanned(attr, "`#[embed]` says where its vectors go: `into = column`, or `into = Store, by = column, kind = …`"))?;
    let into = match (by, kind) {
        (Some(by), Some(kind)) if model.is_none() && stored.is_none() => Into::Side {
            store: into,
            by,
            kind,
        },
        (None, None) => {
            let vector = into.get_ident().cloned().ok_or_else(|| {
                Error::new_spanned(&into, "an inline `into` is a column of the model; a side table takes `by = column, kind = …`")
            })?;
            Into::Inline {
                vector,
                model,
                stored,
            }
        }
        _ => {
            return Err(Error::new_spanned(
                attr,
                "a side table's `#[embed]` takes `by = column` and `kind = …`, and its columns are told \
                 by its `#[embeddings(..)]`, not `model` or `stored_text`",
            ));
        }
    };
    Ok(Embed { text, into, span })
}

/// The type of the column `name`, for its vector's writing.
fn column_type<'a>(types: &'a [(String, Type)], name: &Ident) -> Result<&'a Type> {
    types
        .iter()
        .find(|(c, _)| name == c)
        .map(|(_, t)| t)
        .ok_or_else(|| Error::new(name.span(), format!("the model has no column `{name}`")))
}

/// One filler.
fn filler(embed: &Embed, model: &Ident, types: &[(String, Type)]) -> Result<TokenStream> {
    let (e, q, text) = (quote!(::zeste::embed), quote!(::zeste::query), &embed.text);
    let (name, target) = match &embed.into {
        Into::Inline {
            vector,
            model: name_column,
            stored,
        } => inline(model, types, vector, name_column, stored)?,
        Into::Side { store, by, kind } => side(model, store, by, kind),
    };
    let run = format_ident!("__zeste_fill");
    let _ = embed.span;
    Ok(quote! {{
        fn #run<'a>(
            db: &'a ::zeste::db::Db,
            embeddings: &'a #e::Embeddings,
            force: bool,
        ) -> ::zeste::api::BoxFuture<'a, ::core::result::Result<#e::Filled, #e::FillError>> {
            ::std::boxed::Box::pin(async move {
                let target = #target;
                let query = #q::Query::<#model>::all().select(#text::columns());
                #e::fill::<#model, #text>(db, embeddings, query, &target, force).await
            })
        }
        #e::Filler { name: #name, run: #run }
    }})
}

/// `Some("column")` for a column of the model, `None` without one.
fn optional_column(types: &[(String, Type)], column: &Option<Ident>) -> Result<TokenStream> {
    match column {
        Some(c) => {
            column_type(types, c)?;
            let c = c.to_string();
            Ok(quote!(::core::option::Option::Some(#c)))
        }
        None => Ok(quote!(::core::option::Option::None)),
    }
}

/// An inline target's name and `Target`: the model's own columns.
fn inline(
    model: &Ident,
    types: &[(String, Type)],
    vector: &Ident,
    name_column: &Option<Ident>,
    stored: &Option<Ident>,
) -> Result<(TokenStream, TokenStream)> {
    let (e, q) = (quote!(::zeste::embed), quote!(::zeste::query));
    let ty = column_type(types, vector)?;
    let (model_column, stored_column) = (
        optional_column(types, name_column)?,
        optional_column(types, stored)?,
    );
    let vector_name = vector.to_string();
    let name = quote!(::std::format!("{}.{}", <#model as #q::Model>::TABLE, #vector_name));
    let target = quote! {
        #e::Target {
            table: <#model as #q::Model>::TABLE,
            key: <#model as #q::Model>::PK,
            kind: ::core::option::Option::None,
            vector: #vector_name,
            model: #model_column,
            text: #stored_column,
            write: <#ty as #e::VectorColumn>::write,
        }
    };
    Ok((name, target))
}

/// A side table's target: its name and `Target`, the columns from its
/// `#[embeddings]`.
fn side(model: &Ident, store: &syn::Path, by: &Ident, kind: &Expr) -> (TokenStream, TokenStream) {
    let (e, q) = (quote!(::zeste::embed), quote!(::zeste::query));
    let by_name = by.to_string();
    let kind_name = quote!(#kind).to_string();
    let kind_name = kind_name
        .rsplit(':')
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let name = quote!(
        ::std::format!("{}.{}.{}", <#store as #q::Model>::TABLE, <#model as #q::Model>::TABLE, #kind_name)
    );
    let target = quote! {{
        // The column of the source's key exists on the side table.
        let _ = #store::#by();
        #e::Target {
            table: <#store as #q::Model>::TABLE,
            key: #by_name,
            kind: ::core::option::Option::Some((
                <#store as #e::EmbeddingStore>::KIND,
                #q::ToValue::to_value(#kind),
            )),
            vector: <#store as #e::EmbeddingStore>::VECTOR,
            model: <#store as #e::EmbeddingStore>::MODEL,
            text: <#store as #e::EmbeddingStore>::TEXT,
            write: <#store as #e::EmbeddingStore>::write,
        }
    }};
    (name, target)
}

/// `#[embeddings(kind = …, vector = …, model = …, text = …)]`.
fn store_impl(
    attr: &syn::Attribute,
    model: &Ident,
    types: &[(String, Type)],
) -> Result<TokenStream> {
    let (mut kind, mut vector, mut name, mut text) = (None, None, None, None);
    attr.parse_nested_meta(|meta| {
        let value = || -> Result<Ident> { meta.value()?.parse() };
        if meta.path.is_ident("kind") {
            kind = Some(value()?);
        } else if meta.path.is_ident("vector") {
            vector = Some(value()?);
        } else if meta.path.is_ident("model") {
            name = Some(value()?);
        } else if meta.path.is_ident("text") {
            text = Some(value()?);
        } else {
            return Err(
                meta.error("expected `kind`, `vector`, `model` and `text`: columns of the model")
            );
        }
        Ok(())
    })?;
    let kind = kind.ok_or_else(|| {
        Error::new_spanned(
            attr,
            "`#[embeddings]` names its kind's column: `kind = column`",
        )
    })?;
    let vector = vector.ok_or_else(|| {
        Error::new_spanned(
            attr,
            "`#[embeddings]` names its vector's column: `vector = column`",
        )
    })?;
    column_type(types, &kind)?;
    let ty = column_type(types, &vector)?;
    let (name, text) = (
        optional_column(types, &name)?,
        optional_column(types, &text)?,
    );
    let (kind, vector) = (kind.to_string(), vector.to_string());
    Ok(quote! {
        impl ::zeste::embed::EmbeddingStore for #model {
            const KIND: &'static str = #kind;
            const VECTOR: &'static str = #vector;
            const MODEL: ::core::option::Option<&'static str> = #name;
            const TEXT: ::core::option::Option<&'static str> = #text;
            fn write(v: ::zeste::db::types::Vector) -> ::zeste::query::Value {
                <#ty as ::zeste::embed::VectorColumn>::write(v)
            }
        }
    })
}
