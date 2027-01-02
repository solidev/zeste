//! Helpers shared by the derives.

use syn::{GenericArgument, PathArguments, Type};

/// The single type argument of `wrapper<…>`, if `ty` is that wrapper.
pub fn inner<'a>(ty: &'a Type, wrapper: &str) -> Option<&'a Type> {
    let Type::Path(path) = ty else { return None };
    let last = path.path.segments.last()?;
    if last.ident != wrapper {
        return None;
    }
    let PathArguments::AngleBracketed(args) = &last.arguments else {
        return None;
    };
    match args.args.first()? {
        GenericArgument::Type(inner) => Some(inner),
        _ => None,
    }
}

/// Is `ty` exactly the type named `name`? A `String` may be written by its
/// full path: a translated field's columns are (`::std::string::String`).
pub fn is(ty: &Type, name: &str) -> bool {
    let Type::Path(path) = ty else { return false };
    path.path.is_ident(name) || (name == "String" && is_full_string(&path.path))
}

/// `std::string::String` or `alloc::string::String`, from the root or not.
fn is_full_string(path: &syn::Path) -> bool {
    let words: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
    matches!(
        words.iter().map(String::as_str).collect::<Vec<_>>()[..],
        ["std" | "alloc", "string", "String"]
    )
}

/// The JSON schema of a value read from text (a query parameter), told
/// from the name of its type: a number, a boolean, a date, or a string.
pub fn text_schema(ty: &Type) -> proc_macro2::TokenStream {
    let name = match ty {
        Type::Path(path) => path.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    };
    let json = quote::quote!(::zeste::__private::serde_json::json);
    match name.as_deref() {
        Some("i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize" | "isize") => {
            quote::quote!(#json!({ "type": "integer" }))
        }
        Some("f32" | "f64") => quote::quote!(#json!({ "type": "number" })),
        Some("bool") => quote::quote!(#json!({ "type": "boolean" })),
        Some("Date") => quote::quote!(#json!({ "type": "string", "format": "date" })),
        Some("DateTime" | "Timestamp") => {
            quote::quote!(#json!({ "type": "string", "format": "date-time" }))
        }
        Some("Time") => quote::quote!(#json!({ "type": "string", "format": "time" })),
        Some("Interval") => quote::quote!(#json!({ "type": "string", "format": "duration" })),
        // A type of the application's own: what it says of itself when it
        // is a parameter's type (an enum of choices gives its values), a
        // text otherwise.
        _ => quote::quote! {{
            #[allow(unused_imports)]
            use ::zeste::api::parameters::{SchemaByDefault as _, SchemaOfItsOwn as _};
            (&::zeste::api::parameters::SchemaProbe::<#ty>::new()).parameter_schema()
        }},
    }
}

/// What a client is told when a value of this type does not parse, and
/// the same for a comma-separated list of them: Django's messages, as
/// zeste's `Msg`s. A date's are its format's, which the parser says itself
/// (`zeste_api::dates`): its type is known there whatever its name.
pub fn text_messages(ty: &Type) -> (proc_macro2::TokenStream, proc_macro2::TokenStream) {
    let name = match ty {
        Type::Path(path) => path.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    };
    let (one, list) = match name.as_deref() {
        Some(
            "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize" | "isize" | "f32"
            | "f64",
        ) => ("EnterNumber", "EnterNumbers"),
        Some("bool") => ("EnterTrueFalse", "EnterTrueFalses"),
        Some("Interval") => ("EnterDuration", "EnterDurations"),
        _ => ("EnterValue", "EnterValues"),
    };
    let msg = |name: &str| {
        let ident = quote::format_ident!("{name}");
        quote::quote!(::zeste::api::Msg::#ident)
    };
    (msg(one), msg(list))
}

/// The doc comment of an item, for a reader of the API: its lines joined,
/// their one leading space removed, rustdoc's links turned into their text
/// (`` [`Writes`] `` is `` `Writes` ``, `[text](crate::x)` is `text`; a
/// link to a web address is kept). `None` without one.
pub fn doc(attrs: &[syn::Attribute]) -> Option<String> {
    let mut lines = Vec::new();
    for attr in attrs.iter().filter(|a| a.path().is_ident("doc")) {
        if let syn::Meta::NameValue(nv) = &attr.meta
            && let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(s),
                ..
            }) = &nv.value
        {
            let line = s.value();
            lines.push(line.strip_prefix(' ').unwrap_or(&line).to_owned());
        }
    }
    let text = lines.join("\n").trim().to_owned();
    (!text.is_empty()).then(|| unlink(&text))
}

/// Rustdoc's links as their text.
fn unlink(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let label = &after[..close];
        let tail = &after[close + 1..];
        if let Some(target) = tail.strip_prefix('(')
            && let Some(end) = target.find(')')
        {
            let url = &target[..end];
            if url.starts_with("http://") || url.starts_with("https://") {
                out.push_str(&format!("[{label}]({url})"));
            } else {
                out.push_str(label);
            }
            rest = &target[end + 1..];
        } else if label.starts_with('`') && label.ends_with('`') {
            // An intra-doc link: `[`Writes`]`.
            out.push_str(label);
            rest = tail;
        } else {
            out.push('[');
            out.push_str(label);
            out.push(']');
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// A column's name as a type, `(Ch<'i'>, Ch<'d'>)`: what `KeyColumn` is
/// implemented for.
pub fn column_name_type(name: &str) -> proc_macro2::TokenStream {
    let letters = name.chars().map(|c| quote::quote!(::zeste::query::Ch<#c>));
    quote::quote!((#(#letters,)*))
}

/// The tag of the keys of `table`, held as `raw`s: `TableKey<HASH, i64>`,
/// the same type in every crate (`zeste_query::table_hash`, computed
/// here).
pub fn table_key_type(table: &str, raw: &proc_macro2::TokenStream) -> proc_macro2::TokenStream {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in table.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    quote::quote!(::zeste::query::TableKey<#hash, #raw>)
}

/// Is `ty` written the same in any crate: a primitive, `String`, an
/// `Option` or a `Vec` of one, or a path from the root (`::std::…`) or
/// from zeste (`zeste::table_key!(\"…\")`, `zeste::db::geo::Point`)? A
/// field generated from a model writes such a type as the model does, any
/// other through the model's `ColumnValue`.
pub fn portable(ty: &Type) -> bool {
    const NAMES: [&str; 17] = [
        "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize",
        "f32", "f64", "bool", "char", "String",
    ];
    let path = match ty {
        Type::Path(p) if p.qself.is_none() => &p.path,
        Type::Macro(m) => &m.mac.path,
        _ => return false,
    };
    if path.leading_colon.is_some() || path.segments.first().is_some_and(|s| s.ident == "zeste") {
        return true;
    }
    if let Some(item) = inner(ty, "Option").or_else(|| inner(ty, "Vec")) {
        return path.segments.len() == 1 && portable(item);
    }
    path.segments.len() == 1
        && path.segments[0].arguments.is_none()
        && NAMES.iter().any(|n| path.segments[0].ident == n)
}

/// The tokens with the invisible groups a `macro_rules!`'s `$x:ty` makes
/// opened: written into another macro, they would stay one opaque token.
pub fn flatten_invisible(tokens: proc_macro2::TokenStream) -> proc_macro2::TokenStream {
    use proc_macro2::{Delimiter, Group, TokenTree};
    tokens
        .into_iter()
        .flat_map(|tree| match tree {
            TokenTree::Group(g) if g.delimiter() == Delimiter::None => {
                flatten_invisible(g.stream())
            }
            TokenTree::Group(g) => {
                let mut inner = Group::new(g.delimiter(), flatten_invisible(g.stream()));
                inner.set_span(g.span());
                TokenTree::Group(inner).into()
            }
            other => other.into(),
        })
        .collect()
}

/// The struct's field types with their invisible groups opened: a
/// struct written by a `macro_rules!` with `$t:ty` holds each such type in
/// one, which the derives, reading the type's words, would not see into.
pub fn open_field_types(input: &mut syn::DeriveInput) {
    let syn::Data::Struct(data) = &mut input.data else {
        return;
    };
    for field in data.fields.iter_mut() {
        let ty = &field.ty;
        if let Ok(open) = syn::parse2(flatten_invisible(quote::quote!(#ty))) {
            field.ty = open;
        }
    }
}

/// The type of the key column `column` of `model`.
pub fn key_column_type(model: &impl quote::ToTokens, column: &str) -> proc_macro2::TokenStream {
    let name = column_name_type(column);
    quote::quote!(<#model as ::zeste::query::KeyColumn<#name>>::Key)
}

/// Is `ty` a typed key: `Id<…>`, an alias of one (`OperatorId`), a
/// table's (`zeste::table_key!("…")`), or a key column's type as
/// `#[zeste::input]` writes it (`KeyType<M, name>`)? The
/// derives cannot see through an alias: the name says it.
pub fn names_a_key(ty: &Type) -> bool {
    if let Type::Macro(m) = ty {
        // `zeste::table_key!("…")`.
        return m
            .mac
            .path
            .segments
            .last()
            .is_some_and(|s| s.ident == "table_key");
    }
    let Type::Path(path) = ty else { return false };
    path.path.segments.last().is_some_and(|s| {
        s.ident == "Id" || s.ident == "KeyType" || s.ident.to_string().ends_with("Id")
    })
}

#[cfg(test)]
mod doc_tests {
    #[test]
    fn links_become_their_text() {
        assert_eq!(
            super::unlink("see [`Writes`] and [the book](crate::book)"),
            "see `Writes` and the book"
        );
        assert_eq!(
            super::unlink("[zeste](https://example.org) [x]"),
            "[zeste](https://example.org) [x]"
        );
    }
}

#[cfg(test)]
mod table_key_tests {
    #[test]
    fn the_derives_hash_as_zeste_query_does() {
        let tokens = super::table_key_type("structures_storage", &quote::quote!(i64)).to_string();
        let hash = zeste_query::table_hash("structures_storage");
        assert!(tokens.contains(&format!("{hash}u64")), "{tokens}");
    }
}

/// A type whose path ends with `name`, whatever its arguments (`Json`,
/// `zeste::db::types::Json<Stats>`).
pub fn last_ident_is(ty: &Type, name: &str) -> bool {
    matches!(ty, Type::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == name))
}
