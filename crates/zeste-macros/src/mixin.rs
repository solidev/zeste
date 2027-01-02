//! Field groups: fields written once and included in several structs.
//!
//! `field_group!` keeps the fields in a `macro_rules!` macro of the group's
//! name. `#[with_fields(group)]` calls that macro with the struct, and the
//! macro calls [`splice`], which writes the struct again with the fields
//! added. The derives of the struct then see them as its own: nothing in
//! them knows about groups.

use proc_macro2::{Group, Punct, Spacing, TokenStream, TokenTree};
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    Attribute, Error, FieldsNamed, Ident, ItemStruct, LitStr, Path, Result, Token, braced,
    parenthesized,
};

/// `name { fields }`, or `pub name { fields }` for a group other crates
/// include too, its doc comment before it. zeste's own begin with `#[off("behaviours")]` when the
/// feature they are of (and the module) is not on: a struct that includes
/// one is given its fields, so that nothing else fails, and an error.
struct GroupDef {
    docs: Vec<Attribute>,
    off: Option<LitStr>,
    public: bool,
    name: Ident,
    fields: TokenStream,
}

impl Parse for GroupDef {
    fn parse(input: ParseStream) -> Result<Self> {
        let attrs = input.call(Attribute::parse_outer)?;
        let (docs, attrs): (Vec<_>, Vec<_>) =
            attrs.into_iter().partition(|a| a.path().is_ident("doc"));
        let off = match attrs.as_slice() {
            [] => None,
            [one] if one.path().is_ident("off") => Some(one.parse_args()?),
            [other, ..] => {
                return Err(Error::new_spanned(
                    other,
                    "a group is a name and its fields, with no attribute but a doc comment",
                ));
            }
        };
        let public = input.parse::<Option<Token![pub]>>()?.is_some();
        let name = input.parse()?;
        let content;
        braced!(content in input);
        let fields: TokenStream = content.parse()?;
        // Checked here, so that a mistake is reported where it is written.
        syn::parse2::<FieldsNamed>(quote!({ #fields }))?;
        Ok(GroupDef {
            docs,
            off,
            public,
            name,
            fields,
        })
    }
}

/// `field_group!`: the group kept as a hidden `macro_rules!`, used under
/// its name, which `#[with_fields]` calls with the struct.
pub fn field_group(input: TokenStream) -> Result<TokenStream> {
    let GroupDef {
        docs,
        off,
        public,
        name,
        fields,
    } = syn::parse2(input)?;
    let hidden = format_ident!("__zeste_fields_{name}");
    let dollar = Punct::new('$', Spacing::Alone);
    let off = off.map(|feature| {
        let feature = feature.value();
        format!(
            "`zeste::{feature}::{name}` needs zeste's feature `{feature}`: \
             `zeste = {{ workspace = true, features = [\"{feature}\"] }}`"
        )
    });
    // A group for other crates is an exported macro, which Rust puts at the
    // root of its crate whatever the module it is written in.
    let (export, visibility) = match public {
        true => (quote!(#[macro_export]), quote!(pub)),
        false => (quote!(), quote!(pub(crate))),
    };
    // Without a comment, the group is not in the crate's documentation.
    let docs = match docs.is_empty() {
        true => quote!(#[doc(hidden)]),
        false => quote!(#(#docs)*),
    };
    Ok(quote! {
        #[doc(hidden)]
        #export
        macro_rules! #hidden {
            (#dollar(#dollar rest:tt)*) => {
                ::zeste::__private::splice! { #off { #fields } #dollar(#dollar rest)* }
            };
        }
        #[allow(unused_imports)]
        #docs
        #visibility use #hidden as #name;
    })
}

/// One group named by `#[with_fields(..)]`: `group` or `group(Name = Type)`.
struct Use {
    group: Path,
    replace: TokenStream,
}

impl Parse for Use {
    fn parse(input: ParseStream) -> Result<Self> {
        let group = input.parse()?;
        let replace = if input.peek(syn::token::Paren) {
            let content;
            parenthesized!(content in input);
            content.parse()?
        } else {
            TokenStream::new()
        };
        Ok(Use { group, replace })
    }
}

/// `#[with_fields(..)]`: the struct handed to each group's macro in turn,
/// which hands it to [`splice`] with its fields.
pub fn with_fields(args: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let uses: Punctuated<Use, Token![,]> =
        syn::parse::Parser::parse2(Punctuated::parse_terminated, args)?;
    let mut uses = uses.into_iter();
    let Some(Use { group, replace }) = uses.next() else {
        return Err(Error::new(
            proc_macro2::Span::call_site(),
            "`with_fields` names at least one group",
        ));
    };
    // The other groups are left to the next expansion.
    let rest: Vec<TokenStream> = uses
        .map(|Use { group, replace }| match replace.is_empty() {
            true => quote!(#group),
            false => quote!(#group(#replace)),
        })
        .collect();
    let next = (!rest.is_empty()).then(|| quote!(#[::zeste::with_fields(#(#rest),*)]));
    Ok(quote!(#group! { (#replace) #next #item }))
}

/// `{ fields } ( Name = Type, … ) struct`, after the error of a group that
/// is off.
struct Splice {
    off: Option<LitStr>,
    fields: TokenStream,
    replace: Vec<(Ident, TokenStream)>,
    item: ItemStruct,
}

impl Parse for Splice {
    fn parse(input: ParseStream) -> Result<Self> {
        let off = input.parse()?;
        let fields;
        braced!(fields in input);
        let fields = fields.parse()?;
        let pairs;
        parenthesized!(pairs in input);
        let mut replace = Vec::new();
        while !pairs.is_empty() {
            let name: Ident = pairs.parse()?;
            pairs.parse::<Token![=]>()?;
            let mut value = TokenStream::new();
            while !pairs.is_empty() && !pairs.peek(Token![,]) {
                value.extend([pairs.parse::<TokenTree>()?]);
            }
            if pairs.peek(Token![,]) {
                pairs.parse::<Token![,]>()?;
            }
            replace.push((name, value));
        }
        Ok(Splice {
            off,
            fields,
            replace,
            item: input.parse()?,
        })
    }
}

/// Replaces each identifier that is a name of `replace` by its tokens.
fn substitute(tokens: TokenStream, replace: &[(Ident, TokenStream)]) -> TokenStream {
    tokens
        .into_iter()
        .flat_map(|tree| match tree {
            TokenTree::Ident(ident) => match replace.iter().find(|(name, _)| *name == ident) {
                Some((_, value)) => value.clone(),
                None => TokenTree::Ident(ident).into(),
            },
            TokenTree::Group(group) => {
                let mut inner = Group::new(group.delimiter(), substitute(group.stream(), replace));
                inner.set_span(group.span());
                TokenTree::Group(inner).into()
            }
            other => other.into(),
        })
        .collect()
}

/// The struct written again with a group's fields added, its type names
/// replaced as `group(Name = Type)` says.
pub fn splice(input: TokenStream) -> Result<TokenStream> {
    let Splice {
        off,
        fields,
        replace,
        mut item,
    } = syn::parse2(input)?;
    let fields = substitute(fields, &replace);
    let added: FieldsNamed = syn::parse2(quote!({ #fields }))?;
    let syn::Fields::Named(own) = &mut item.fields else {
        return Err(Error::new_spanned(
            &item.ident,
            "fields are added to a struct with named fields",
        ));
    };
    for field in added.named {
        if let Some(name) = &field.ident
            && own.named.iter().any(|f| f.ident.as_ref() == Some(name))
        {
            return Err(Error::new_spanned(
                &item.ident,
                format!("`{name}` is a field of the struct and of a group it includes"),
            ));
        }
        own.named.push(field);
    }
    let off = off.map(|why| Error::new_spanned(&item.ident, why.value()).into_compile_error());
    Ok(quote!(#off #item))
}
