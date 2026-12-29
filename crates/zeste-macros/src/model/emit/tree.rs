//! A tree's walks, for `#[model(tree = "parent")]`: where a walk starts
//! (`TreeStart`, for the model's keys, typed or raw: an impl per type,
//! here where the model is local; another table's key has none), and the
//! model's functions that walk it (`descendants`, `tree`, `subtree`,
//! `ancestry`, `paths`…), written into the model's `impl` beside its
//! columns (`path.rs`).

use proc_macro2::TokenStream;
use quote::quote;

use crate::model::ModelDef;

/// `impl TreeModel` (its parent's column), and `impl TreeStart` for the
/// model's key, its raw key, and their vectors.
pub(super) fn starts(model: &ModelDef) -> TokenStream {
    if model.args.tree.is_none() {
        return TokenStream::new();
    }
    let (q, ident) = (quote!(::zeste::query), &model.ident);
    let raw = model.key().and_then(|c| c.raw_key.clone());
    let mut keys = vec![quote!(#q::KeyOf<#ident>)];
    if let Some(raw) = raw {
        keys.push(quote!(#raw));
    }
    let parent = model.args.tree.clone().expect("a tree");
    quote! {
        impl #q::tree::TreeModel for #ident {
            const PARENT: &'static str = #parent;
        }
        #(
            impl #q::tree::TreeStart<#ident> for #keys {
                fn into_start(self) -> #q::tree::Start {
                    #q::tree::Start::from(#q::KeyFor::<#q::KeyOf<#ident>>::into_key(self))
                }
            }
            impl #q::tree::TreeStart<#ident> for ::std::vec::Vec<#keys> {
                fn into_start(self) -> #q::tree::Start {
                    #q::tree::Start::from(
                        self.into_iter()
                            .map(#q::KeyFor::<#q::KeyOf<#ident>>::into_key)
                            .collect::<::std::vec::Vec<#q::KeyOf<#ident>>>(),
                    )
                }
            }
        )*
    }
}

/// The tree's functions on the model; nothing without a tree. One
/// `quote!` (C4's allow-list: the functions of one `impl`).
pub(super) fn methods(model: &ModelDef) -> TokenStream {
    let Some(parent) = model.args.tree.clone() else {
        return TokenStream::new();
    };
    let (q, model) = (quote!(::zeste::query), &model.ident);
    let cte = format!("{}_tree", model.to_string().to_lowercase());
    let cte_up = format!("{}_up", model.to_string().to_lowercase());
    let cte_down = format!("{}_down", model.to_string().to_lowercase());
    let doc = format!(
        "The `{model}` `root` and everything below it, as a recursive CTE whose rows \
         are `Descent<{model}>`s: `below.c().key()`, `below.c().depth()`."
    );
    quote! {
        #[doc = #doc]
        pub fn descendants(root: impl #q::KeyFor<#q::KeyOf<#model>>) -> #q::Cte<#q::tree::Descent<#model>> {
            // The same query as for several rows: it ends even when
            // a row is, by mistake, above itself.
            #q::tree::descendants::<#model>(#cte, #parent, ::std::vec![#q::KeyFor::into_key(root)])
        }

        /// Every row with its place in the tree, siblings ordered by
        /// `order`: join it with `Query::with_tree` and order by it to
        /// list the rows depth-first.
        pub fn tree<T, N: #q::Nullity>(order: #q::Typed<T, N>) -> #q::Tree<#model> {
            #q::Tree::new(#cte, #parent, order)
        }

        /// The same, siblings ordered by a text: `order` is converted to
        /// `text`, which a `varchar(n)` column needs to be collected
        /// along the path.
        pub fn tree_by_text<T, N: #q::Nullity>(order: #q::Typed<T, N>) -> #q::Tree<#model> {
            Self::tree(order.wrap::<::std::string::String>("CAST({} AS text)"))
        }

        /// The rows above each of the rows `ids`, themselves included:
        /// a recursive CTE whose rows are `Ascent`s (`start`, `key`,
        /// `parent`, `height`).
        pub fn ancestors_of(ids: impl ::core::iter::IntoIterator<Item = impl #q::KeyFor<#q::KeyOf<#model>>>) -> #q::Cte<#q::tree::Ascent<#model>> {
            #q::tree::ancestors::<#model>(#cte_up, #parent, ids.into_iter().map(#q::KeyFor::into_key).collect::<::std::vec::Vec<#q::KeyOf<#model>>>())
        }

        /// The rows below each of the rows `ids`, themselves included:
        /// a recursive CTE whose rows are `Descent`s (`start`, `key`,
        /// `depth`).
        pub fn descendants_of(ids: impl ::core::iter::IntoIterator<Item = impl #q::KeyFor<#q::KeyOf<#model>>>) -> #q::Cte<#q::tree::Descent<#model>> {
            #q::tree::descendants::<#model>(#cte_down, #parent, ids.into_iter().map(#q::KeyFor::into_key).collect::<::std::vec::Vec<#q::KeyOf<#model>>>())
        }

        /// The rows below `start` (ids, or a sub-query of keys:
        /// another walk) and those rows themselves, at any depth: a
        /// sub-query for `in_sub`, one walk of the tree. Options
        /// narrow it: `max_down`, `down_to_level`, `at_level`,
        /// `without_self`, `stop_at`.
        pub fn subtree(start: impl #q::tree::TreeStart<#model>) -> #q::tree::Subtree<#model> {
            #q::tree::Subtree::new(#parent, start.into_start())
        }

        /// The rows above `start`, and those rows themselves: options
        /// `max_up`, `up_to_level`, `at_level`, `without_self`.
        pub fn ancestry(start: impl #q::tree::TreeStart<#model>) -> #q::tree::Ancestry<#model> {
            #q::tree::Ancestry::new(#parent, start.into_start())
        }

        /// The subtree of the rows matching `cond`: "the row's node, or
        /// one of its ancestors, matches" is "the row's node is in
        /// it", one walk down from the matching rows.
        pub fn subtree_where(cond: #q::Cond) -> #q::tree::Subtree<#model> {
            #q::tree::Subtree::new(#parent, #q::tree::Start::Where(cond))
        }

        /// The ancestry of the rows matching `cond`.
        pub fn ancestry_where(cond: #q::Cond) -> #q::tree::Ancestry<#model> {
            #q::tree::Ancestry::new(#parent, #q::tree::Start::Where(cond))
        }

        /// For each of `ids`, its ancestors from the root down to
        /// itself, with the value of `column`: what a row's path in an
        /// answer is made of (one query). A row missing from the table
        /// is missing from the map.
        pub async fn paths<T>(
            db: &::zeste::db::Db,
            ids: impl ::core::iter::IntoIterator<Item = impl #q::KeyFor<#q::KeyOf<#model>>>,
            column: #q::Path<T>,
        ) -> ::core::result::Result<
            ::std::collections::HashMap<#q::KeyOf<#model>, ::std::vec::Vec<(#q::KeyOf<#model>, T)>>,
            ::zeste::db::Error,
        >
        where
            (#q::KeyOf<#model>, i64, #q::KeyOf<#model>, T): ::zeste::db::FromRow,
        {
            let ids: ::std::vec::Vec<#q::KeyOf<#model>> = ids.into_iter().map(#q::KeyFor::into_key).collect();
            let query = #q::tree::paths::<#model, T>(#parent, ids, column);
            let mut out: ::std::collections::HashMap<#q::KeyOf<#model>, ::std::vec::Vec<(#q::KeyOf<#model>, T)>> =
                ::std::collections::HashMap::new();
            for (start, _height, id, value) in db.rows(&query).await? {
                out.entry(start).or_default().push((id, value));
            }
            ::core::result::Result::Ok(out)
        }
    }
}
