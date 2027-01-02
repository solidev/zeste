//! The schema of the type, one side at a time: as serde sends it, or as
//! it reads it ([`build`]). Called twice by `expand`; what it returns is
//! the body of `schema` or `read_schema`, and the types flattened into it.
//! [`Side`] gathers them on the way: a struct's shapes here (an object, a
//! wrapper, a tuple, `null`), an enum's in `enumeration.rs`.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::ext::IdentExt as _;
use syn::spanned::Spanned as _;
use syn::{Data, DeriveInput, Error, Fields, Result, Type};

mod enumeration;

use super::parse::fields;
use super::{Built, Container, Field};

/// A description, as the `Option<&str>` the run-time builders take.
fn text(description: &Option<String>) -> TokenStream {
    match description {
        Some(text) => quote!(::core::option::Option::Some(#text)),
        None => quote!(::core::option::Option::None),
    }
}

/// Is `path` (`skip_serializing_if`'s) `Option::is_none`?
fn is_none(path: &str) -> bool {
    matches!(
        path,
        "Option::is_none" | "std::option::Option::is_none" | "core::option::Option::is_none"
    )
}

/// The type a field is described as, and whether it may be absent: as
/// it is sent, or (`read`) as serde reads it, where an `Option`, or a
/// field with a `default`, may be absent.
fn described_type(f: &Field, c: &Container, read: bool) -> (Type, bool) {
    let ty = f.as_ty.clone().unwrap_or_else(|| f.ty.clone());
    if read {
        let optional = f.default || c.default || crate::util::inner(&f.ty, "Option").is_some();
        return (ty, optional);
    }
    match &f.skip_if {
        Some(path) if is_none(path) => match crate::util::inner(&ty, "Option") {
            Some(inner) => (inner.clone(), true),
            None => (ty, true),
        },
        Some(_) => (ty, true),
        None => (ty, false),
    }
}

/// `<T as JsonSchema>::schema(components)`, or its `read_schema`.
fn schema_of(ty: &Type, span: Span, read: bool) -> TokenStream {
    let api = quote!(::zeste::api);
    match read {
        true => quote_spanned!(span=> <#ty as #api::openapi::JsonSchema>::read_schema(components)),
        false => quote_spanned!(span=> <#ty as #api::openapi::JsonSchema>::schema(components)),
    }
}

/// The schema of a field's value, of the type `ty`, with its limits. A
/// type they are not for is refused once, on the side the field is sent
/// (read, when it is not sent).
fn value_of(f: &Field, ty: &Type, read: bool) -> TokenStream {
    let schema = schema_of(ty, f.span, read);
    if f.limits.span().is_none() {
        return schema;
    }
    let limits = f.limits.tokens();
    let kinds = (!read || f.skip).then(|| f.limits.kinds(ty));
    quote!({
        #kinds
        ::zeste::api::openapi::limits::limited(#schema, &#limits)
    })
}

/// Is the field left out (not sent, or not read)?
fn left_out(f: &Field, read: bool) -> bool {
    match read {
        true => f.skip_read,
        false => f.skip,
    }
}

/// The statements that add the named `fields` to `object`, and the
/// types that must be objects (the flattened ones).
fn object_parts(
    object: &syn::Ident,
    fields: &[Field],
    c: &Container,
    read: bool,
    objects: &mut Vec<(Type, Span)>,
) -> TokenStream {
    let mut out = Vec::new();
    for f in fields.iter().filter(|f| !left_out(f, read)) {
        let (ty, optional) = described_type(f, c, read);
        let schema = value_of(f, &ty, read);
        if f.flatten {
            let flattened = f.as_ty.clone().unwrap_or_else(|| f.ty.clone());
            objects.push((flattened, f.span));
            out.push(quote! {{
                let schema = #schema;
                #object.flatten(components, schema, #optional);
            }});
        } else {
            let name = match read {
                true => &f.read_name,
                false => &f.name,
            };
            let required = !optional;
            let description = text(&f.description);
            out.push(quote! {{
                let schema = #schema;
                #object.property(#name, schema, #required, #description);
            }});
        }
    }
    quote!(#(#out)*)
}

/// The schemas of a tuple's fields, in order.
fn tuple_items(fields: &[Field], c: &Container, read: bool) -> Vec<TokenStream> {
    let api = quote!(::zeste::api);
    fields
        .iter()
        .filter(|f| !left_out(f, read))
        .map(|f| {
            let (ty, _) = described_type(f, c, read);
            let description = text(&f.description);
            let schema = value_of(f, &ty, read);
            quote!(#api::openapi::derive::described(#schema, #description))
        })
        .collect()
}

/// The schema of the type as serde sends it, or (`read`) as it reads it.
pub(super) fn build(input: &DeriveInput, c: &Container, read: bool) -> Result<Built> {
    let mut side = Side {
        input,
        c,
        read,
        objects: Vec::new(),
        is_object: false,
        named: true,
    };
    let body = side.body()?;
    Ok(Built {
        body,
        objects: side.objects,
        is_object: side.is_object,
        named: side.named,
    })
}

/// One side being built: what [`Built`] gathers on the way.
struct Side<'a> {
    input: &'a DeriveInput,
    c: &'a Container,
    /// As serde reads the type, not as it sends it.
    read: bool,
    objects: Vec<(Type, Span)>,
    is_object: bool,
    named: bool,
}

impl Side<'_> {
    /// The schema's body; the type's fields and variants are parsed here,
    /// on each side, so that a field's error comes when the side that
    /// reaches it does.
    fn body(&mut self) -> Result<TokenStream> {
        // `into` changes what is sent, `from` what is read.
        let other = match self.read {
            true => &self.c.from,
            false => &self.c.into,
        };
        if let Some(other) = other {
            self.named = false;
            return Ok(schema_of(other, other.span(), self.read));
        }
        match &self.input.data {
            Data::Union(_) => Err(Error::new_spanned(
                &self.input.ident,
                "a union has no JSON schema: derive `JsonSchema` on a struct or an enum",
            )),
            Data::Struct(data) => self.structure(&data.fields),
            Data::Enum(data) => self.enumeration(data),
        }
    }

    /// A struct: an object, a transparent or newtype wrapper (what it
    /// holds), a tuple, or `null`.
    fn structure(&mut self, data: &Fields) -> Result<TokenStream> {
        let (c, read) = (self.c, self.read);
        let api = quote!(::zeste::api);
        let json_ = quote!(::zeste::__private::serde_json);
        let description = text(&c.description);
        let fs = fields(data, c.rename_all, c.read_rename_all)?;
        let sent: Vec<&Field> = fs.iter().filter(|f| !left_out(f, read)).collect();
        if c.transparent {
            self.named = false;
            let Some(f) = sent.first() else {
                return Err(Error::new_spanned(
                    &self.input.ident,
                    "`transparent` needs a field",
                ));
            };
            let (ty, _) = described_type(f, c, false);
            return Ok(value_of(f, &ty, read));
        }
        Ok(match data {
            Fields::Named(_) => self.object(&fs),
            Fields::Unnamed(_) if sent.len() == 1 && data.len() == 1 => {
                // A newtype: serde sends what it holds.
                self.named = false;
                let f = sent[0];
                let (ty, _) = described_type(f, c, false);
                let inner = value_of(f, &ty, read);
                quote!(#api::openapi::derive::described(#inner, #description))
            }
            Fields::Unnamed(_) => {
                self.named = false;
                let items = tuple_items(&fs, c, read);
                quote!(#api::openapi::derive::described(
                    #api::openapi::derive::tuple(::std::vec![#(#items),*]), #description))
            }
            Fields::Unit => {
                self.named = false;
                quote!(#api::openapi::derive::described(
                    #json_::json!({ "type": "null" }), #description))
            }
        })
    }

    /// A struct of named fields: an object, with the tag `#[serde(tag)]`
    /// puts in it, closed when `deny_unknown_fields` refuses other keys.
    fn object(&mut self, fs: &[Field]) -> TokenStream {
        let (c, read) = (self.c, self.read);
        let api = quote!(::zeste::api);
        let description = text(&c.description);
        self.is_object = true;
        let object = syn::Ident::new("object", Span::call_site());
        let parts = object_parts(&object, fs, c, read, &mut self.objects);
        let tag = c.tag.as_ref().map(|tag| {
            let value = c
                .rename
                .clone()
                .unwrap_or_else(|| self.input.ident.unraw().to_string());
            quote!(object.tag(#tag, #value);)
        });
        let closed = (read && c.deny_unknown).then(|| quote!(object.close();));
        quote! {{
            let mut object = #api::openapi::derive::Object::new();
            #tag
            #parts
            #closed
            object.build(#description)
        }}
    }
}
