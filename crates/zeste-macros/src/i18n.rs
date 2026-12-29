//! `#[zeste::i18n]`: a model's translated fields. Above the model's
//! derives, it writes each field marked `#[i18n]` as one column per
//! language of `[workspace.metadata.zeste] languages` (`title` is
//! `title_fr`, `title_en`, …: the master's of the declared type, the others
//! `Option<String>`), the field's other attributes copied to each. The
//! derives then see plain columns.
//!
//! Beside the struct (`i18n/emit.rs`): `obj.title(langs)` and
//! `obj.title_only(lang)`, and `Model::i18n().title(langs)`, the field as
//! an expression along the languages.

mod columns;
mod emit;
mod object;
pub(crate) mod texts;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{Error, Fields, Ident, ItemStruct, Result};

use crate::metadata;

/// Translated fields without zeste's feature `i18n`: the sentence that
/// says to turn it on.
pub(crate) fn featured(span: proc_macro2::Span) -> syn::Result<()> {
    match cfg!(feature = "i18n") {
        true => Ok(()),
        false => Err(syn::Error::new(
            span,
            "translated fields and languages need zeste's feature `i18n`: \
             `zeste = { version = \"…\", features = [\"i18n\"] }`",
        )),
    }
}

/// A translated field, as written.
pub struct Translated {
    /// Its name: `title`.
    pub name: Ident,
    /// `Option<String>`: no language's column is required.
    pub optional: bool,
    /// A stored full-text vector (`TsVector`), made by the database in
    /// each language's configuration: no accessor, a search.
    pub vector: bool,
}

impl Translated {
    /// A text: it has accessors, an expression, a status.
    pub fn is_text(&self) -> bool {
        !self.vector
    }
}

/// What `#[zeste::i18n(..)]` says.
#[derive(Default)]
pub struct Args {
    /// `status`: each field's translation status, per language.
    pub status: bool,
}

/// The attribute: the struct with its translated fields written as
/// columns, then their methods.
pub fn attribute(args: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let args = parse_args(args)?;
    let mut item: ItemStruct = syn::parse2(item)?;
    let (codes, manifest) =
        metadata::languages().map_err(|why| Error::new(item.ident.span(), why))?;
    let configs = metadata::text_search(&codes);
    let translated = columns::rewrite(&mut item, &codes, &configs)?;
    if translated.is_empty() {
        return Err(Error::new(
            item.ident.span(),
            "`#[zeste::i18n]` translates the fields marked `#[i18n]`: none is",
        ));
    }
    if args.status {
        status_columns(&mut item, &codes)?;
    }
    let writes = format_ident!("__ZesteI18n{}", item.ident);
    item.attrs
        .push(syn::parse_quote!(#[model(behaviours(#writes))]));
    let methods = emit::methods(&item, &translated, &codes, &configs, &args);
    let behaviour = emit::behaviour(&item, &translated, &codes, &args);
    let tracked = metadata::tracked(&manifest);
    Ok(quote!(#item #methods #behaviour #tracked))
}

fn parse_args(args: TokenStream) -> Result<Args> {
    let mut parsed = Args::default();
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("status") {
            parsed.status = true;
            Ok(())
        } else {
            Err(meta.error("expected `status`, or nothing: `#[zeste::i18n]`"))
        }
    });
    syn::parse::Parser::parse2(parser, args)?;
    Ok(parsed)
}

/// `i18n_<code>` for each language but the master: the status of each
/// field's translation there, a typed JSON (`ArticleI18n`), `{}` by
/// default.
fn status_columns(item: &mut ItemStruct, codes: &[String]) -> Result<()> {
    let status = format_ident!("{}I18n", item.ident);
    let Fields::Named(named) = &mut item.fields else {
        return Err(Error::new(item.span(), "a model has named fields"));
    };
    for code in &codes[1..] {
        let name = format_ident!("i18n_{code}");
        let doc = format!(" The status of each field's `{code}` translation.");
        named.named.push(syn::parse_quote! {
            #[doc = #doc]
            #[column(db_default = "'{}'")]
            pub #name: ::zeste::query::Json<#status>
        });
    }
    Ok(())
}
