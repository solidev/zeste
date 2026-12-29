//! `#[derive(EnumType)]`: an enum of choices held in a column of a
//! PostgreSQL enumerated type (`CREATE TYPE record_status AS ENUM (…)`).
//!
//! The enum is read as `TextChoices` reads it (`ChoicesDef`), a variant
//! without `#[choice(..)]` taking its name in snake case; then checked
//! for what PostgreSQL refuses (a label over 63 bytes, another value
//! kept); then its items are the choices' (`choices/emit.rs`, which reads
//! `enum_type` for the SQL type and the reading), plus `impl EnumType`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Error, LitStr, Result};

use crate::choices::{ChoicesDef, Unsaid};

/// The longest name or label PostgreSQL keeps (`NAMEDATALEN` - 1).
const LONGEST: usize = 63;

/// The derive: the choices, the type's name, the checks, the items.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let mut def = ChoicesDef::parse(&input, Unsaid::Snake)?;
    def.check()?;
    if let Some(other) = def.others().next() {
        return Err(Error::new(
            other.span(),
            "a PostgreSQL enumerated type holds only its labels: no variant keeps other values \
             (an enum of choices on a text column, `TextChoices`, does)",
        ));
    }
    for (_, value, _) in def.choices() {
        if value.value().len() > LONGEST {
            return Err(Error::new(
                value.span(),
                "a label of a PostgreSQL enumerated type is 63 bytes at most",
            ));
        }
    }
    let name = type_name(&input)?;
    def.enum_type = Some(name.clone());
    let items = def.emit();
    let (q, ident) = (quote!(::zeste::query), &input.ident);
    let array = format!("{name}[]");
    Ok(quote! {
        #items
        impl #q::EnumType for #ident {
            const NAME: &'static str = #name;
            const ARRAY: &'static str = #array;
        }
    })
}

/// `#[enum_type(name = "…")]`, or the enum's name in snake case
/// (`RecordStatus`: `record_status`). A plain lower-case identifier, so
/// that the SQL never quotes it.
fn type_name(input: &DeriveInput) -> Result<String> {
    let mut name = None;
    for attr in input
        .attrs
        .iter()
        .filter(|a| a.path().is_ident("enum_type"))
    {
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("name") {
                return Err(meta.error("expected `name = \"…\"`"));
            }
            name = Some(meta.value()?.parse::<LitStr>()?);
            Ok(())
        })?;
    }
    let (text, span) = match &name {
        Some(lit) => (lit.value(), lit.span()),
        None => (
            crate::choices::snake(&input.ident.to_string()),
            input.ident.span(),
        ),
    };
    let plain = text
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !plain || text.len() > LONGEST {
        return Err(Error::new(
            span,
            format!(
                "`{text}`: the name of an enumerated type is a lower-case identifier of 63 bytes \
                 at most (`record_status`): give it, #[enum_type(name = \"…\")]"
            ),
        ));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use syn::parse_quote;

    fn says(result: Result<TokenStream>, expected: &str) {
        let error = result.expect_err("an error").to_string();
        assert!(error.contains(expected), "{error}");
    }

    #[test]
    fn its_name_and_its_values() {
        let out = expand(parse_quote!(
            enum RecordStatus {
                InProgress,
                #[choice("KO", "Inactif")]
                Ko,
            }
        ))
        .unwrap()
        .to_string();
        assert!(out.contains("\"record_status\""), "{out}");
        assert!(out.contains("\"record_status[]\""), "{out}");
        assert!(out.contains("\"in_progress\""), "{out}");
        assert!(out.contains("\"In progress\""), "{out}");
    }

    #[test]
    fn its_refusals() {
        says(
            expand(parse_quote!(
                enum Mood {
                    Ok,
                    #[choice(other)]
                    Other(String),
                }
            )),
            "no variant keeps other values",
        );
        says(
            expand(parse_quote!(
                #[enum_type(name = "Mood")]
                enum Mood {
                    Ok,
                }
            )),
            "a lower-case identifier",
        );
        let long = "x".repeat(64);
        says(
            expand(parse_quote!(
                enum Mood {
                    #[choice(#long)]
                    Ok,
                }
            )),
            "63 bytes at most",
        );
    }
}
