//! What `#[zeste::i18n]` writes beside the struct: each translated field's
//! accessors on the object, and its expression on `Model::i18n()`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::ItemStruct;

use super::object::accessors;
use super::texts::expression;
use super::{Args, Translated};

/// The methods of every translated field, and the struct of their
/// expressions (`ArticleTexts`).
pub fn methods(
    item: &ItemStruct,
    fields: &[Translated],
    codes: &[String],
    configs: &[String],
    args: &Args,
) -> TokenStream {
    let name = &item.ident;
    let vis = &item.vis;
    let texts = format_ident!("{name}Texts");
    let texts_only: Vec<&Translated> = fields.iter().filter(|f| f.is_text()).collect();
    let accessors = texts_only.iter().map(|f| accessors(f, codes, args.status));
    let expressions = fields.iter().map(|f| match f.vector {
        true => crate::i18n::texts::search(name, f, codes, configs),
        false => expression(name, f, codes, args.status),
    });
    let statuses = args.status.then(|| status_struct(item, &texts_only));
    let doc = format!(
        "The translated fields of [`{name}`] as expressions, along preferred languages: \
         `{name}::i18n().field(langs)`."
    );
    quote! {
        impl #name {
            #(#accessors)*

            /// The translated fields as expressions, along preferred
            /// languages: `Model::i18n().title(langs)`, a filter, an
            /// ordering or a column of a query.
            pub fn i18n() -> #texts {
                #texts
            }
        }

        #[doc = #doc]
        #[derive(Debug, Clone, Copy)]
        #vis struct #texts;

        impl #texts {
            #(#expressions)*
        }

        #statuses
    }
}

/// `ArticleI18n`: each translated field's status in one language, the
/// typed JSON of `i18n_<code>`.
fn status_struct(item: &ItemStruct, fields: &[&Translated]) -> TokenStream {
    let vis = &item.vis;
    let status = format_ident!("{}I18n", item.ident);
    let names = fields.iter().map(|f| &f.name);
    let doc = format!(
        "The status of each translated field of [`{}`] in one language (its `i18n_<code>` \
         column): `None` for a field whose translation has none.",
        item.ident
    );
    quote! {
        #[doc = #doc]
        #[::zeste::json]
        #[derive(Debug, Clone, Default, PartialEq)]
        #vis struct #status {
            #(
                #[serde(default, skip_serializing_if = "Option::is_none")]
                pub #names: ::core::option::Option<::zeste::i18n::Entry>,
            )*
        }
    }
}

/// `L` is the workspace's list: as many languages (`Languages` checked
/// their codes against it).
pub(super) fn same_list(codes: &[String]) -> TokenStream {
    let count = codes.len();
    let said = format!(
        "a translated field is read with the application's languages, those of \
         `[workspace.metadata.zeste] languages` ({})",
        codes.join(", ")
    );
    quote!(const { ::core::assert!(<L as ::zeste::i18n::Language>::CODES.len() == #count, #said) };)
}

/// The model's behaviour: `""` written as `NULL` in every language but the
/// master; with statuses, a change of a master's text makes its field's
/// translations `stale`.
pub fn behaviour(
    item: &ItemStruct,
    fields: &[Translated],
    codes: &[String],
    args: &Args,
) -> TokenStream {
    let model = &item.ident;
    let writes = format_ident!("__ZesteI18n{model}");
    let q = quote!(::zeste::query);
    let fields: Vec<&Translated> = fields.iter().filter(|f| f.is_text()).collect();
    let columns: Vec<String> = fields
        .iter()
        .flat_map(|f| codes[1..].iter().map(move |c| format!("{}_{c}", f.name)))
        .collect();
    let stale = codes[1..].iter().filter(|_| args.status).map(|code| {
        let status = format!("i18n_{code}");
        let parts = fields.iter().map(|f| {
            let master = format!("{}_{}", f.name, codes[0]);
            let key = f.name.to_string();
            let path = format!("'{{{key},status}}'");
            quote!((#master, #key, #path))
        });
        quote!(let update = ::zeste::i18n::stale(update, #status, &[#(#parts),*]);)
    });
    quote! {
        #[doc(hidden)]
        pub struct #writes;

        impl #q::ModelBehaviour<#model> for #writes {
            fn inserting(insert: #q::Insert<#model>) -> #q::Insert<#model> {
                let mut insert = insert;
                for column in [#(#columns),*] {
                    if ::core::matches!(insert.literal(column), ::core::option::Option::Some(#q::Value::Text(text)) if text.is_empty()) {
                        insert = insert.value(#q::Prefix::root::<#model>().col::<::std::string::String>(column), ::core::option::Option::<::std::string::String>::None);
                    }
                }
                insert
            }

            fn updating(update: #q::Update<#model>) -> #q::Update<#model> {
                let mut update = update;
                for column in [#(#columns),*] {
                    if ::core::matches!(update.literal(column), ::core::option::Option::Some(#q::Value::Text(text)) if text.is_empty()) {
                        update = update.set(#q::Prefix::root::<#model>().col::<::std::string::String>(column), ::core::option::Option::<::std::string::String>::None);
                    }
                }
                #(#stale)*
                update
            }
        }
    }
}
