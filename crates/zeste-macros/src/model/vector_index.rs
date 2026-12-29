//! A pgvector index on the struct: `#[index(hnsw(embedding, cosine), m =
//! 16, ef_construction = 64)]`, `#[index(ivfflat(embedding, l2), lists =
//! 200)]`, with `dimensions = n` for a column without a dimension,
//! `where = "…"` for a partial one, `name = "…"`. zeste writes its SQL; the
//! column's type gives the operator class (`halfvec_cosine_ops`), and a
//! column that is not a vector is refused when the code compiles.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::{Error, Ident, LitInt, Result, Type};

/// What `#[index(..)]` says of a vector index.
#[derive(Default)]
pub(super) struct VectorArgs {
    /// `hnsw` or `ivfflat`, with its column and distance.
    pub(super) method: Option<(Ident, Ident, Ident)>,
    /// `m`, `ef_construction`, `lists`.
    params: Vec<(Ident, LitInt)>,
    dimensions: Option<LitInt>,
}

/// The distances, in the order of `VectorType::OPS`.
const DISTANCES: [&str; 4] = ["l2", "cosine", "inner_product", "l1"];

impl VectorArgs {
    /// Reads one key of `#[index(..)]` if it is a vector index's: true when
    /// it was.
    pub(super) fn key(&mut self, meta: &ParseNestedMeta) -> Result<bool> {
        let path = &meta.path;
        if path.is_ident("hnsw") || path.is_ident("ivfflat") {
            let method = path.require_ident()?.clone();
            let content;
            syn::parenthesized!(content in meta.input);
            let column: Ident = content.parse()?;
            content.parse::<syn::Token![,]>()?;
            let distance: Ident = content.parse()?;
            if !DISTANCES.contains(&distance.to_string().as_str()) {
                return Err(Error::new(
                    distance.span(),
                    "a vector index's distance is `l2`, `cosine`, `inner_product` or `l1`",
                ));
            }
            self.method = Some((method, column, distance));
        } else if ["m", "ef_construction", "lists"]
            .iter()
            .any(|k| path.is_ident(k))
        {
            let key = path.require_ident()?.clone();
            self.params.push((key, meta.value()?.parse()?));
        } else if path.is_ident("dimensions") {
            self.dimensions = Some(meta.value()?.parse()?);
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// The `IndexDef` of a vector index on the column `column` of type
    /// `ty`, named `name` (an `Option<&str>`), partial on `condition`.
    pub(super) fn emit(
        self,
        span: Span,
        types: &[(String, Type)],
        name: TokenStream,
        condition: TokenStream,
    ) -> Result<TokenStream> {
        let Some((method, column, distance)) = self.method else {
            return Err(Error::new(
                span,
                "`m`, `ef_construction`, `lists` and `dimensions` are a vector index's: \
                 `#[index(hnsw(column, distance), ..)]` or `#[index(ivfflat(column, distance), ..)]`",
            ));
        };
        let column_name = column.to_string();
        let Some((_, ty)) = types.iter().find(|(c, _)| *c == column_name) else {
            return Err(Error::new(
                column.span(),
                format!("the model has no column `{column_name}`"),
            ));
        };
        let hnsw = method == "hnsw";
        let distance_at = DISTANCES.iter().position(|d| distance == d).unwrap_or(0);
        if !hnsw && distance == "l1" {
            return Err(Error::new(
                distance.span(),
                "an IVFFlat index does not serve `l1`: pgvector builds it for `l2`, `cosine` \
                 and `inner_product`; an HNSW index serves `l1`",
            ));
        }
        for (key, _) in &self.params {
            let fits = match hnsw {
                true => key != "lists",
                false => key == "lists",
            };
            if !fits {
                let (index, takes) = match hnsw {
                    true => ("an HNSW", "`m` and `ef_construction`"),
                    false => ("an IVFFlat", "`lists`"),
                };
                return Err(Error::new(
                    key.span(),
                    format!("{index} index takes {takes}"),
                ));
            }
        }
        let method = method.to_string();
        let keys = self.params.iter().map(|(k, _)| k.to_string());
        let values = self.params.iter().map(|(_, v)| v);
        let dimensions = match &self.dimensions {
            Some(n) => quote!(::core::option::Option::Some(#n)),
            None => quote!(::core::option::Option::None),
        };
        let indexed = quote!(<#ty as ::zeste::query::vector::VectorIndexed>);
        Ok(quote! {
            ::zeste::query::IndexDef {
                name: #name,
                columns: &[],
                unique: false,
                sql: ::core::option::Option::None,
                condition: #condition,
                vector: ::core::option::Option::Some(::zeste::query::VectorIndexDef {
                    method: #method,
                    column: #column_name,
                    ops: #indexed::OPS[#distance_at],
                    type_name: #indexed::SQL_NAME,
                    dimensions: #dimensions,
                    with: &[#((#keys, #values)),*],
                }),
            }
        })
    }
}
