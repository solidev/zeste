//! A nested field's part of `load`: its child serializer's rows read for
//! the whole page at once, then built with the selection inside, from
//! where its source says (the targets of a foreign key, maybe through a
//! link; the rows pointing to this one; those linked by a many-to-many);
//! and a list's filterset, ordering and search, which narrow its rows to
//! what the request asks in parentheses.
//!
//! Called by `loaded.rs` (the load), `defs.rs` and `schema.rs` (the
//! filters' names).

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Expr, Ident, Path, Type};

use super::api;
use crate::serializer::{Field, Kind, SerializerDef, Source};

/// A nested field's load, run when the field is selected.
pub(super) fn load(serializer: &SerializerDef, field: &Field) -> Option<TokenStream> {
    let (
        Kind::Nested {
            source,
            query: base,
            from,
            filters,
            ordering,
            search,
            ..
        },
        Some((child, _)),
    ) = (&field.kind, field.child())
    else {
        return None;
    };
    let api = api();
    let load = Load {
        query: quote!(::zeste::query),
        child_model: quote!(<#child as #api::Serializer>::Model),
        api,
        serializer,
        field,
        child,
    };
    let base = load.base(base, (filters, ordering, search));
    let body = match source {
        Source::One { key, via: None } => load.one(key),
        Source::One {
            key,
            via: Some((link, link_key)),
        } => load.via(key, link, link_key),
        Source::Many { by } => load.many(by, from, &base),
        Source::M2m { hop } => load.m2m(hop, from, &base),
    };
    let json = field.json();
    Some(quote! {
        if fields.has(#json) {
            // The request's selection inside, or the derive's.
            let selection = fields.child(#json, ctx.user.as_ref(), &ctx.params);
            #body
        }
    })
}

/// What every source's load is written with.
struct Load<'a> {
    api: TokenStream,
    query: TokenStream,
    serializer: &'a SerializerDef,
    field: &'a Field,
    /// The child serializer.
    child: &'a Type,
    child_model: TokenStream,
}

impl Load<'_> {
    /// The targets of a foreign key.
    fn one(&self, key: &Ident) -> TokenStream {
        let (api, query, child, child_model) =
            (&self.api, &self.query, self.child, &self.child_model);
        let ident = &self.field.ident;
        quote! {
            let rows = ctx.db.load_one(
                #query::Query::<#child_model>::all(),
                rows.iter()
                    .filter_map(|row| #api::Key::key(&row.#key))
                    .map(#api::nested::IntoKey::<#query::KeyOf<#child_model>>::into_key)
                    .collect::<::std::vec::Vec<_>>(),
            ).await?;
            loaded.#ident = #api::nested::build_one::<#child, _>(ctx, rows, &selection).await?;
        }
    }

    /// The targets of a link's foreign key, the link a foreign key's target.
    fn via(&self, key: &Ident, link: &Path, link_key: &Ident) -> TokenStream {
        let (api, query, child, child_model) =
            (&self.api, &self.query, self.child, &self.child_model);
        let ident = &self.field.ident;
        quote! {
            // Two foreign keys away: the links, then their targets.
            let links = ctx.db.load_one(
                #query::Query::<#link>::all(),
                rows.iter()
                    .filter_map(|row| #api::Key::key(&row.#key))
                    .map(#api::nested::IntoKey::<#query::KeyOf<#link>>::into_key)
                    .collect::<::std::vec::Vec<_>>(),
            ).await?;
            let targets = ctx.db.load_one(
                #query::Query::<#child_model>::all(),
                links.values()
                    .filter_map(|link| #api::Key::key(&link.#link_key))
                    .map(#api::nested::IntoKey::<#query::KeyOf<#child_model>>::into_key)
                    .collect::<::std::vec::Vec<_>>(),
            ).await?;
            let built = #api::nested::build_one::<#child, _>(ctx, targets, &selection).await?;
            loaded.#ident = links
                .into_iter()
                .filter_map(|(id, link)| {
                    let target = #api::nested::IntoKey::<#query::KeyOf<#child_model>>::into_key(
                        #api::Key::key(&link.#link_key)?,
                    );
                    ::core::option::Option::Some((id, built.get(&target)?.clone()))
                })
                .collect();
        }
    }

    /// The rows whose column `by` holds this row's key.
    fn many(&self, by: &Expr, from: &Ident, base: &TokenStream) -> TokenStream {
        let (api, query, child, child_model) =
            (&self.api, &self.query, self.child, &self.child_model);
        let (ident, model) = (&self.field.ident, &self.serializer.model);
        quote! {
            let key = #query::Prefix::root::<#child_model>()
                .col::<#query::KeyOf<#child_model>>(<#child_model as #query::Model>::PK);
            // The column `by` may be a raw key (declared by its
            // table's name) to a model whose keys are typed.
            let by = #by;
            let keys = #api::nested::keys_of(
                &by,
                rows.iter()
                    .map(|row| #api::nested::IntoKey::into_key(::core::clone::Clone::clone(&row.#from)))
                    .collect(),
            );
            let groups = ctx.db.load_many(#base.order_by([key.asc()]), by, keys).await?;
            loaded.#ident = #api::nested::build_many::<#child, _>(ctx, groups, &selection)
                .await?
                .into_iter()
                .map(|(key, built)| (#api::nested::IntoKey::<#query::KeyOf<#model>>::into_key(key), built))
                .collect();
        }
    }

    /// The rows linked to this one by the many-to-many `hop`.
    fn m2m(&self, hop: &Path, from: &Ident, base: &TokenStream) -> TokenStream {
        let (api, query, child, child_model) =
            (&self.api, &self.query, self.child, &self.child_model);
        let ident = &self.field.ident;
        quote! {
            let key = #query::Prefix::root::<#child_model>()
                .col::<#query::KeyOf<#child_model>>(<#child_model as #query::Model>::PK);
            let groups = ctx.db.load_m2m(
                #base.order_by([key.asc()]),
                &#hop,
                rows.iter()
                    .map(|row| ::core::clone::Clone::clone(&row.#from))
                    .collect::<::std::vec::Vec<_>>(),
            ).await?;
            loaded.#ident = #api::nested::build_many::<#child, _>(ctx, groups, &selection).await?;
        }
    }

    /// The query a list's rows are read from: `query = …`, or all the
    /// child's model rows (a scoped model has no default query: the field
    /// must name one); narrowed by the request's filters, ordering and
    /// search when the field takes them.
    fn base(
        &self,
        base: &Option<Expr>,
        (filters, ordering, search): (&Option<Type>, &Option<Expr>, &Option<Expr>),
    ) -> TokenStream {
        let (api, query, child_model) = (&self.api, &self.query, &self.child_model);
        let base = match base {
            Some(expr) => quote!(#expr),
            None => quote!(#query::Query::<#child_model>::new()),
        };
        let json = self.field.json();
        match nested_filters(api, filters, ordering, search) {
            Some((ty, ordering, search)) => quote! {
                #api::nested::filtered::<#child_model, #ty>(
                    ctx,
                    #base,
                    fields.filters(#json),
                    #ordering,
                    #search,
                )?
            },
            None => base,
        }
    }
}

/// A list's filterset type and the names its filters take, when it takes
/// any: what `FIELDS` gives the field set to check a request's, and what
/// the document says of them.
pub(super) fn filter_names(field: &Field) -> Option<(TokenStream, TokenStream)> {
    let (
        Kind::Nested {
            filters,
            ordering,
            search,
            ..
        },
        Some((child, _)),
    ) = (&field.kind, field.child())
    else {
        return None;
    };
    let api = api();
    let child_model = quote!(<#child as #api::Serializer>::Model);
    let (ty, _, _) = nested_filters(&api, filters, ordering, search)?;
    let (by, find) = (ordering.is_some(), search.is_some());
    let names = quote! {
        #api::nested::filter_names::<#child_model, #ty>(#by, #find)
    };
    Some((ty, names))
}

/// A nested list's filterset (`()` when it names none), ordering and
/// search, as the generated code passes them.
fn nested_filters(
    api: &TokenStream,
    filters: &Option<Type>,
    ordering: &Option<Expr>,
    search: &Option<Expr>,
) -> Option<(TokenStream, TokenStream, TokenStream)> {
    if filters.is_none() && ordering.is_none() && search.is_none() {
        return None;
    }
    let filters = match filters {
        Some(ty) => quote!(#ty),
        None => quote!(()),
    };
    let ordering = match ordering {
        Some(expr) => quote!(::core::option::Option::Some((#expr) as fn() -> #api::Ordering)),
        None => quote!(::core::option::Option::None),
    };
    let search = match search {
        Some(expr) => quote! {
            ::core::option::Option::Some((#expr) as fn() -> ::std::vec::Vec<#api::SearchField>)
        },
        None => quote!(::core::option::Option::None),
    };
    Some((filters, ordering, search))
}

/// The key a foreign key's nested rows are found by in `…Loaded`: what
/// the row's key points to, the target or the link to it.
pub(super) fn pointed(child: &Type, via: &Option<(Path, Ident)>) -> TokenStream {
    let api = api();
    match via {
        Some((link, _)) => quote!(::zeste::query::KeyOf<#link>),
        None => quote!(::zeste::query::KeyOf<<#child as #api::Serializer>::Model>),
    }
}
