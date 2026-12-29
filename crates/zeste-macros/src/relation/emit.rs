//! What one relation writes, for `#[derive(Relation)]` and `relations!`
//! alike: the struct's `declared()`, the checks the compiler makes of it,
//! its two hops and four traits ([`expand_one`]).

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Error, Ident, Result, Visibility};

use super::{RelationDef, camel, last};

/// `StationManagerRelation` → `STATION_MANAGER_RELATION`.
fn screaming(name: &Ident) -> String {
    let mut out = String::new();
    for (at, c) in name.to_string().chars().enumerate() {
        if c.is_uppercase() && at > 0 {
            out.push('_');
        }
        out.extend(c.to_uppercase());
    }
    out
}

/// The names of the four traits a relation gives: the model's and its
/// path's, each way.
fn trait_names(declaration: &RelationDef) -> Vec<Ident> {
    let (from, to) = (last(&declaration.from), last(&declaration.to));
    let name = camel(&declaration.name);
    let mut names = vec![
        format_ident!("{from}{name}"),
        format_ident!("{from}Path{name}"),
    ];
    if let Some(back) = &declaration.back {
        let back = camel(back);
        names.push(format_ident!("{to}{back}"));
        names.push(format_ident!("{to}Path{back}"));
    }
    names
}

/// What a relation writes: the struct's `declared()`, the checks of what
/// the compiler can check, its two hops and four traits.
pub(super) fn expand_one(vis: &Visibility, ident: &Ident, d: &RelationDef) -> Result<TokenStream> {
    let traits = trait_names(d);
    if let Some(taken) = traits.iter().find(|t| *t == ident) {
        return Err(Error::new(
            ident.span(),
            format!(
                "`{taken}` is the name of a trait the relation gives (`{}`, `{}`…): name the \
                 struct `{taken}Relation`",
                traits[0], traits[1]
            ),
        ));
    }
    let r = Written::new(vis, ident, d, traits);
    let pieces = [
        r.declared(),
        r.table_check(),
        r.name_check(),
        r.back_check(),
        r.forward(),
        r.backward(),
    ];
    Ok(quote!(#(#pieces)*))
}

/// A relation being written: what its items share.
struct Written<'a> {
    vis: &'a Visibility,
    /// The struct the relation is declared on.
    ident: &'a Ident,
    d: &'a RelationDef,
    /// [`trait_names`]'s.
    traits: Vec<Ident>,
    /// The two models' names (`Resto`, `Location`).
    from_ident: &'a Ident,
    to_ident: &'a Ident,
    /// The key's column (`location_id`).
    column: String,
    /// `<From as KeyByTable<…>>`: the key, as the model declares it.
    key_trait: TokenStream,
    name_str: String,
}

impl<'a> Written<'a> {
    /// The relation's shared pieces: its column, its key's trait.
    fn new(vis: &'a Visibility, ident: &'a Ident, d: &'a RelationDef, traits: Vec<Ident>) -> Self {
        let q = quote!(::zeste::query);
        let (from, key) = (&d.from, &d.key);
        let column = key.to_string().trim_start_matches("r#").to_owned();
        let key_name = crate::util::column_name_type(&column);
        Written {
            vis,
            ident,
            d,
            traits,
            from_ident: last(&d.from),
            to_ident: last(&d.to),
            key_trait: quote_spanned!(key.span()=> <#from as #q::KeyByTable<#key_name>>),
            column,
            name_str: d.name.to_string(),
        }
    }

    /// The static of a hop: `STATION_MANAGER_RELATION_FORWARD` or `_BACK`.
    fn hop(&self, way: &str) -> Ident {
        let screaming = screaming(self.ident);
        format_ident!("{screaming}_{way}")
    }

    /// `declared()`: the relation, as the check of the application's
    /// schema sees it.
    fn declared(&self) -> TokenStream {
        let q = quote!(::zeste::query);
        let (ident, from, to) = (self.ident, &self.d.from, &self.d.to);
        let (column, name_str) = (&self.column, &self.name_str);
        let declared_by = format!("{}.{column} -> {}", self.from_ident, self.to_ident);
        let back_value = match &self.d.back {
            Some(back) => {
                let back = back.to_string();
                quote!(::core::option::Option::Some(#back))
            }
            None => quote!(::core::option::Option::None),
        };
        quote! {
            impl #ident {
                /// The relation, as the check of the application's schema
                /// sees it: what the crate's `relations()` lists, and
                /// `app()` gives with `.relations(…)`.
                pub const fn declared() -> #q::Relation {
                    #q::Relation {
                        declared_by: #declared_by,
                        table: <#from as #q::Model>::TABLE,
                        column: #column,
                        target: <#to as #q::Model>::TABLE,
                        name: #name_str,
                        back: #back_value,
                    }
                }
            }
        }
    }

    /// Checked when the code compiles: the key is one of `from`'s keys by
    /// table, to `to`'s table.
    fn table_check(&self) -> TokenStream {
        let q = quote!(::zeste::query);
        let (to, key_trait) = (&self.d.to, &self.key_trait);
        let wrong_table = format!(
            "`{}.{}` points to another table than `{}`'s: `to` is the \
             model whose table its #[fk(table = \"…\")] names",
            self.from_ident, self.column, self.to_ident
        );
        quote_spanned! {to.span()=>
            const _: () = ::core::assert!(
                #q::same_name(#key_trait::TABLE, <#to as #q::Model>::TABLE),
                #wrong_table
            );
        }
    }

    /// The relation's name is free on `from`.
    fn name_check(&self) -> TokenStream {
        let q = quote!(::zeste::query);
        let (from, name, name_str) = (&self.d.from, &self.d.name, &self.name_str);
        let taken_name = format!(
            "`{}` has a `{name}` of its own (a column, a relation, a method of its \
             paths): give the relation another `name`",
            self.from_ident
        );
        quote_spanned! {name.span()=>
            const _: () = ::core::assert!(
                !#q::names_hold(<#from as #q::Navigable>::NAMES, #name_str),
                #taken_name
            );
        }
    }

    /// The name back is free on `to`.
    fn back_check(&self) -> TokenStream {
        let q = quote!(::zeste::query);
        let Some(back) = &self.d.back else {
            return TokenStream::new();
        };
        let to = &self.d.to;
        let back_str = back.to_string();
        let taken = format!(
            "`{}` has a `{back}` of its own (a column, a relation, a method of its \
             paths): give the relation back another name",
            self.to_ident
        );
        quote_spanned! {back.span()=>
            const _: () = ::core::assert!(
                !#q::names_hold(<#to as #q::Navigable>::NAMES, #back_str),
                #taken
            );
        }
    }

    /// Along the key: the hop, and the traits that give `from` and its
    /// path the relation's method.
    fn forward(&self) -> TokenStream {
        let q = quote!(::zeste::query);
        let (vis, docs, from, to, name) = (
            self.vis,
            &self.d.docs,
            &self.d.from,
            &self.d.to,
            &self.d.name,
        );
        let (key_trait, column, name_str) = (&self.key_trait, &self.column, &self.name_str);
        let forward_hop = self.hop("FORWARD");
        let (on_model, on_path) = (&self.traits[0], &self.traits[1]);
        let from_ident = self.from_ident;
        let forward_doc = format!(
            "`{from_ident}::{name}()`, `{from_ident}Path::{name}()`: the relation along \
             `{from_ident}.{column}`, to `{}`.",
            self.to_ident
        );
        quote! {
            #[doc(hidden)]
            #vis static #forward_hop: #q::Hop = #q::Hop {
                name: #name_str,
                from_col: #column,
                to_table: <#to as #q::Model>::TABLE,
                to_col: #key_trait::KEY,
                kind: #q::HopKind::Fk { nullable: #key_trait::NULLABLE },
            };

            #(#docs)*
            ///
            #[doc = #forward_doc]
            #vis trait #on_model {
                #(#docs)*
                fn #name() -> <#to as #q::Navigable>::Path<#key_trait::Along<#q::NotNull>>;
            }
            impl #on_model for #from {
                fn #name() -> <#to as #q::Navigable>::Path<#key_trait::Along<#q::NotNull>> {
                    <#to as #q::Navigable>::at(#q::Prefix::root::<#from>().hop(&#forward_hop))
                }
            }

            #(#docs)*
            ///
            #[doc = #forward_doc]
            #vis trait #on_path<N: #q::Nullity> {
                #(#docs)*
                fn #name(&self) -> <#to as #q::Navigable>::Path<#key_trait::Along<N>>;
            }
            impl<N: #q::Nullity> #on_path<N> for <#from as #q::Navigable>::Path<N> {
                fn #name(&self) -> <#to as #q::Navigable>::Path<#key_trait::Along<N>> {
                    <#to as #q::Navigable>::at(#q::ModelPath::__at(self).hop(&#forward_hop))
                }
            }
        }
    }

    /// Back, from the target: the rows that hold its key; nothing without
    /// a name back.
    fn backward(&self) -> TokenStream {
        let q = quote!(::zeste::query);
        let Some(back) = &self.d.back else {
            return TokenStream::new();
        };
        let (vis, back_docs, from, to, name) = (
            self.vis,
            &self.d.back_docs,
            &self.d.from,
            &self.d.to,
            &self.d.name,
        );
        let (key_trait, column) = (&self.key_trait, &self.column);
        let back_hop = self.hop("BACK");
        let (on_model, on_path) = (&self.traits[2], &self.traits[3]);
        let back_str = back.to_string();
        let (from_ident, to_ident) = (self.from_ident, self.to_ident);
        let doc = format!(
            "`{to_ident}::{back}()`, `{to_ident}Path::{back}()`: the `{from_ident}`s whose \
             `{column}` is this one, the relation `{from_ident}::{name}` walked back."
        );
        quote! {
            #[doc(hidden)]
            #vis static #back_hop: #q::Hop = #q::Hop {
                name: #back_str,
                from_col: #key_trait::KEY,
                to_table: <#from as #q::Model>::TABLE,
                to_col: #column,
                kind: #q::HopKind::Reverse,
            };

            #(#back_docs)*
            #[doc = #doc]
            #vis trait #on_model {
                #(#back_docs)*
                #[doc = #doc]
                fn #back() -> <#from as #q::Navigable>::Path<#q::Many>;
            }
            impl #on_model for #to {
                fn #back() -> <#from as #q::Navigable>::Path<#q::Many> {
                    <#from as #q::Navigable>::at(#q::Prefix::root::<#to>().hop(&#back_hop))
                }
            }

            #(#back_docs)*
            #[doc = #doc]
            #vis trait #on_path<N: #q::Nullity> {
                #(#back_docs)*
                #[doc = #doc]
                fn #back(&self) -> <#from as #q::Navigable>::Path<<N as #q::Nullity>::OrMany>;
            }
            impl<N: #q::Nullity> #on_path<N> for <#to as #q::Navigable>::Path<N> {
                fn #back(&self) -> <#from as #q::Navigable>::Path<<N as #q::Nullity>::OrMany> {
                    <#from as #q::Navigable>::at(#q::ModelPath::__at(self).hop(&#back_hop))
                }
            }
        }
    }
}
