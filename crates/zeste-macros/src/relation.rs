//! A relation declared apart from its two models, by a crate that sees
//! both: `#[derive(Relation)]` on a unit struct, or `relations! { .. }`
//! for several. Both write the same thing (`emit.rs`'s `expand_one`).

mod emit;

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{Attribute, DeriveInput, Error, Ident, Path, Result, Token, Visibility};

use emit::expand_one;

/// One relation: `from.key -> to as name, back back`.
struct RelationDef {
    /// The doc comments of the relation.
    docs: Vec<Attribute>,
    /// The doc comments of the relation back (`relations!` only).
    back_docs: Vec<Attribute>,
    from: Path,
    key: Ident,
    to: Path,
    name: Ident,
    back: Option<Ident>,
}

/// `Resto` for `structures_models::Resto`.
fn last(path: &Path) -> &Ident {
    &path.segments.last().expect("a path has a segment").ident
}

/// `managed_stations` → `ManagedStations`.
fn camel(name: &Ident) -> String {
    name.to_string()
        .trim_start_matches("r#")
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |c| {
                c.to_uppercase().collect::<String>() + chars.as_str()
            })
        })
        .collect()
}

/// `#[derive(Relation)]`.
pub fn derive(input: DeriveInput) -> Result<TokenStream> {
    match &input.data {
        syn::Data::Struct(data) if matches!(data.fields, syn::Fields::Unit) => {}
        _ => {
            return Err(Error::new(
                input.ident.span(),
                format!(
                    "a relation is declared on a unit struct: `pub struct {};`",
                    input.ident
                ),
            ));
        }
    }
    let attr = input
        .attrs
        .iter()
        .find(|a| a.path().is_ident("relation"))
        .ok_or_else(|| {
            Error::new(
                input.ident.span(),
                "missing #[relation(from = <Model>, key = <its key>, to = <Model>, name = \
                 <relation>, back = <relation>)]",
            )
        })?;
    let docs: Vec<Attribute> = input
        .attrs
        .iter()
        .filter(|a| a.path().is_ident("doc"))
        .cloned()
        .collect();
    let declaration = RelationDef {
        docs,
        ..RelationDef::from_attr(attr)?
    };
    expand_one(&input.vis, &input.ident, &declaration)
}

impl RelationDef {
    /// `#[relation(from = …, key = …, to = …, name = …, back = …)]`: the
    /// relation without its docs; `back` alone may be left out.
    fn from_attr(attr: &Attribute) -> Result<Self> {
        let (mut from, mut key, mut to, mut name, mut back) = (None, None, None, None, None);
        attr.parse_nested_meta(|meta| {
            let is = |k: &str| meta.path.is_ident(k);
            if is("from") {
                from = Some(meta.value()?.parse::<Path>()?);
            } else if is("key") {
                key = Some(meta.value()?.parse::<Ident>()?);
            } else if is("to") {
                to = Some(meta.value()?.parse::<Path>()?);
            } else if is("name") {
                name = Some(meta.value()?.parse::<Ident>()?);
            } else if is("back") {
                back = Some(meta.value()?.parse::<Ident>()?);
            } else {
                return Err(
                    meta.error("unknown key: expected `from`, `key`, `to`, `name` or `back`")
                );
            }
            Ok(())
        })?;
        let missing = |what: &str| Error::new(attr.span(), format!("missing `{what} = …`"));
        Ok(RelationDef {
            docs: Vec::new(),
            back_docs: Vec::new(),
            from: from.ok_or_else(|| missing("from"))?,
            key: key.ok_or_else(|| missing("key"))?,
            to: to.ok_or_else(|| missing("to"))?,
            name: name.ok_or_else(|| missing("name"))?,
            back,
        })
    }
}

impl Parse for RelationDef {
    /// `/// doc` `Resto.location_id -> Location as location, /// doc back restos`
    fn parse(input: ParseStream) -> Result<Self> {
        let docs = input.call(Attribute::parse_outer)?;
        let from = Path::parse_mod_style(input)?;
        input.parse::<Token![.]>()?;
        let key: Ident = input.parse()?;
        input.parse::<Token![->]>()?;
        let to = Path::parse_mod_style(input)?;
        if !input.peek(Token![as]) {
            return Err(input.error(
                "expected `as <relation>`: `Resto.location_id -> Location as location, back \
                 restos;`",
            ));
        }
        input.parse::<Token![as]>()?;
        let name: Ident = input.parse()?;
        let (mut back, mut back_docs) = (None, Vec::new());
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            back_docs = input.call(Attribute::parse_outer)?;
            let word: Ident = input.parse()?;
            if word != "back" {
                return Err(Error::new(
                    word.span(),
                    "expected `back <relation>`: the relation's name from the target",
                ));
            }
            back = Some(input.parse()?);
        }
        Ok(RelationDef {
            docs,
            back_docs,
            from,
            key,
            to,
            name,
            back,
        })
    }
}

/// `relations! { .. }`: each relation as `#[derive(Relation)]` writes it,
/// on a struct named `<From><Name>Relation`, and the crate's
/// `relations()`, which lists them.
pub fn relations(input: TokenStream) -> Result<TokenStream> {
    let declarations = syn::parse::Parser::parse2(
        |input: ParseStream| {
            let mut all = Vec::new();
            while !input.is_empty() {
                all.push(input.parse::<RelationDef>()?);
                if !input.is_empty() {
                    input.parse::<Token![;]>()?;
                }
            }
            Ok(all)
        },
        input,
    )?;
    if declarations.is_empty() {
        return Err(Error::new(
            Span::call_site(),
            "no relation: `Resto.location_id -> Location as location, back restos;`",
        ));
    }
    let vis: Visibility = syn::parse_quote!(pub);
    let mut out = TokenStream::new();
    let mut structs = Vec::new();
    for declaration in &declarations {
        let ident = format_ident!(
            "{}{}Relation",
            last(&declaration.from),
            camel(&declaration.name),
            span = declaration.name.span()
        );
        let docs = &declaration.docs;
        out.extend(quote! {
            #(#docs)*
            pub struct #ident;
        });
        out.extend(expand_one(&vis, &ident, declaration)?);
        structs.push(ident);
    }
    out.extend(quote! {
        /// The relations declared here, for the check of the
        /// application's schema: `app()` gives them, `.relations(…)`.
        pub fn relations() -> ::std::vec::Vec<::zeste::query::Relation> {
            ::std::vec![#(#structs::declared()),*]
        }
    });
    Ok(out)
}
