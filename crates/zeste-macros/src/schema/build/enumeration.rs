//! An enum's schema, one side: each variant (unless this side skips it)
//! under its name on the wire, with what it holds, tagged as serde tags
//! it; and whether the enum is sent as an object whatever the variant.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::ext::IdentExt as _;
use syn::{Error, Fields, Result};

use super::{Side, described_type, left_out, object_parts, schema_of, text, tuple_items};
use crate::schema::Field;
use crate::schema::parse::{fields, variant};

impl Side<'_> {
    /// An enum: its variants, tagged as serde tags them.
    pub(super) fn enumeration(&mut self, data: &syn::DataEnum) -> Result<TokenStream> {
        let c = self.c;
        let api = quote!(::zeste::api);
        let description = text(&c.description);
        let tagging = match (&c.tag, &c.content, c.untagged) {
            (_, _, true) => quote!(#api::openapi::derive::Tagging::Untagged),
            (Some(tag), Some(content), false) => {
                quote!(#api::openapi::derive::Tagging::Adjacent(#tag, #content))
            }
            (Some(tag), None, false) => {
                quote!(#api::openapi::derive::Tagging::Internal(#tag))
            }
            (None, _, false) => quote!(#api::openapi::derive::Tagging::External),
        };
        let mut variants = Vec::new();
        // Sent as an object whatever the variant: told variant by variant.
        let mut all_objects = true;
        for v in &data.variants {
            if let Some((variant, object)) = self.variant(v)? {
                variants.push(variant);
                all_objects &= object;
            }
        }
        self.is_object = all_objects && !data.variants.is_empty();
        Ok(quote! {{
            let mut schema = #api::openapi::derive::Enum::new(#tagging);
            #(#variants)*
            schema.build(#description)
        }})
    }

    /// A variant, added to the enum's schema under its name on the wire,
    /// and whether it is sent as an object; `None` when this side skips
    /// it.
    fn variant(&mut self, v: &syn::Variant) -> Result<Option<(TokenStream, bool)>> {
        let (c, read) = (self.c, self.read);
        let attrs = variant(v)?;
        let skipped = match read {
            true => attrs.skip_read,
            false => attrs.skip,
        };
        if skipped {
            return Ok(None);
        }
        let own = v.ident.unraw().to_string();
        let (renamed, rename_all) = match read {
            true => (&attrs.read_rename, c.read_rename_all),
            false => (&attrs.rename, c.rename_all),
        };
        let wire = match (renamed, rename_all) {
            (Some(name), _) => name.clone(),
            (None, Some(rule)) => rule.variant(&own),
            (None, None) => own,
        };
        let untagged = attrs.untagged || c.untagged;
        let rule = attrs.rename_all.or(c.rename_all_fields);
        let read_rule = attrs.read_rename_all.or(c.read_rename_all_fields);
        let fs = fields(&v.fields, rule, read_rule)?;
        let (content, object) = self.content(v, &fs, untagged)?;
        let description = text(&attrs.description);
        let variant = quote! {{
            let content = #content;
            schema.variant(#wire, content, #untagged, #description);
        }};
        Ok(Some((variant, object)))
    }

    /// What a variant holds: nothing, fields, one value or a tuple; and
    /// whether, tagged, it is sent as an object.
    fn content(
        &mut self,
        v: &syn::Variant,
        fs: &[Field],
        untagged: bool,
    ) -> Result<(TokenStream, bool)> {
        let (c, read) = (self.c, self.read);
        let api = quote!(::zeste::api);
        let sent: Vec<&Field> = fs.iter().filter(|f| !left_out(f, read)).collect();
        // serde merges the tag into the variant's keys.
        let internal = c.tag.is_some() && c.content.is_none() && !untagged;
        Ok(match &v.fields {
            Fields::Unit => {
                let tagged_object = !untagged && (c.tag.is_some());
                (quote!(#api::openapi::derive::Content::Unit), tagged_object)
            }
            Fields::Named(_) => {
                let object = syn::Ident::new("fields", Span::call_site());
                let parts = object_parts(&object, fs, c, read, &mut self.objects);
                let content = quote! {{
                    let mut fields = #api::openapi::derive::Object::new();
                    #parts
                    #api::openapi::derive::Content::Fields(fields)
                }};
                (content, true)
            }
            Fields::Unnamed(_) if sent.len() == 1 && v.fields.len() == 1 => {
                let f = sent[0];
                let (ty, _) = described_type(f, c, false);
                if internal {
                    self.objects.push((ty.clone(), f.span));
                }
                let schema = schema_of(&ty, f.span, read);
                let content = quote!(#api::openapi::derive::Content::Value(#schema));
                (content, !untagged)
            }
            Fields::Unnamed(_) => {
                if internal {
                    return Err(Error::new_spanned(
                        &v.ident,
                        "`#[serde(tag = ..)]` cannot hold a tuple variant: serde sends \
                         the tag among the variant's keys",
                    ));
                }
                let items = tuple_items(fs, c, read);
                let content = quote!(#api::openapi::derive::Content::Value(
                    #api::openapi::derive::tuple(::std::vec![#(#items),*])));
                (content, !untagged)
            }
        })
    }
}
