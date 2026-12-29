//! `#[zeste::serializer(.., i18n = one)]`: each translated field answered
//! once, under its name (`title`), in the request's languages
//! (`ctx.langs()`), instead of a field per language (`title_fr`,
//! `title_en`). A field is translated when the generated fields hold a
//! text column for every language of `[workspace.metadata.zeste]
//! languages` (`#[zeste::i18n]` writes them so).

use syn::{Error, Field, Ident, Path, Result};

use crate::metadata;

/// The fields, each translated field's columns replaced, where its
/// master's column was, by one field read in the request's languages.
pub fn fields(model: &Path, fields: Vec<Field>) -> Result<Vec<Field>> {
    let (codes, _) =
        metadata::languages().map_err(|why| Error::new(proc_macro2::Span::call_site(), why))?;
    let named = |f: &Field| {
        f.ident
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default()
    };
    let names: Vec<String> = fields.iter().map(named).collect();
    let master = &codes[0];
    let bases: Vec<String> = names
        .iter()
        .filter_map(|name| name.strip_suffix(&format!("_{master}")))
        .filter(|base| {
            codes
                .iter()
                .all(|code| names.contains(&format!("{base}_{code}")))
        })
        .map(str::to_owned)
        .collect();
    if bases.is_empty() {
        return Err(Error::new(
            proc_macro2::Span::call_site(),
            format!(
                "`i18n = one`: `{}` has no translated field among the fields generated (a text \
                 column per language, `title_{}`…: `#[i18n]` on the model's field)",
                quote::quote!(#model),
                codes.join("`, `title_")
            ),
        ));
    }
    let translated = |name: &str| {
        bases
            .iter()
            .any(|base| codes.iter().any(|c| name == format!("{base}_{c}")))
    };
    let mut out = Vec::new();
    for field in fields {
        let name = named(&field);
        match name.strip_suffix(&format!("_{master}")) {
            Some(base) if bases.iter().any(|b| b == base) => out.push(one(model, &field, base)?),
            _ if translated(&name) => {}
            _ => out.push(field),
        }
    }
    Ok(out)
}

/// The field `base`, read along the request's languages: its master's
/// doc and nullability, an annotation of the model's expression.
fn one(model: &Path, master: &Field, base: &str) -> Result<Field> {
    let ident = Ident::new(
        base,
        master
            .ident
            .as_ref()
            .map_or_else(proc_macro2::Span::call_site, Ident::span),
    );
    let at = quote::format_ident!("__zeste_i18n_{base}_at");
    let docs = master.attrs.iter().filter(|a| a.path().is_ident("doc"));
    let ty = &master.ty;
    Ok(syn::parse_quote! {
        #(#docs)*
        #[annotated(expr = #model::i18n().#at(&ctx.lang_indexes()))]
        pub #ident: #ty
    })
}
