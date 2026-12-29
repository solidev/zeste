//! `libraries!()`: an application's translations of its libraries (zeste,
//! a plugin, any crate with its own catalogue), Django's `LOCALE_PATHS`:
//! each `locale/<library>/<code>.po` of the crate that calls it, read and
//! checked when it compiles (its syntax, each translation's values among
//! its text's, each plural's forms), written as a table the libraries'
//! calls read first, by their texts' keys.

use std::path::{Path, PathBuf};

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use zeste_po::{Entry, PluralForms};

use super::catalogue::option;
use super::catalogues::{File, at};
use super::placeholders::{self, Piece};
use crate::metadata;

/// The macro.
pub fn libraries() -> syn::Result<TokenStream> {
    let fail = |why: String| syn::Error::new(Span::call_site(), why);
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let mut tracked = Vec::new();
    let mut entries = Vec::new();
    let mut rules = Vec::new();
    for (library, code) in files(&dir.join("locale")) {
        let name = format!("locale/{library}/{code}.po");
        let file = at(&dir, &code, name, &mut tracked).map_err(fail)?;
        let written = written(&library, &file, &mut rules).map_err(fail)?;
        entries.extend(written);
    }
    let tracked = tracked.iter().map(|p| metadata::tracked(p));
    let lib = quote!(::zeste::query::translate::library);
    Ok(quote!({
        #(#tracked)*
        #(#rules)*
        static LIBRARIES: #lib::Libraries = #lib::Libraries::new(&[#(#entries),*]);
        &LIBRARIES
    }))
}

/// Each library's folder and each language's file in it, sorted.
fn files(locale: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for library in std::fs::read_dir(locale).into_iter().flatten().flatten() {
        if !library.path().is_dir() {
            continue;
        }
        let name = library.file_name().to_string_lossy().into_owned();
        for file in std::fs::read_dir(library.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let file = file.file_name().to_string_lossy().into_owned();
            if let Some(code) = file.strip_suffix(".po") {
                out.push((name.clone(), code.to_owned()));
            }
        }
    }
    out.sort();
    out
}

/// The entries of one file, checked; a plural's rule written in `rules`.
fn written(
    library: &str,
    file: &File,
    rules: &mut Vec<TokenStream>,
) -> Result<Vec<TokenStream>, String> {
    let Some(catalogue) = &file.catalogue else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for entry in catalogue
        .entries
        .iter()
        .filter(|e| !e.is_header() && e.is_translated())
    {
        values_checked(entry, file)?;
        let text = match &entry.plural {
            Some(_) => forms(entry, file, rules)?,
            None => {
                let pieces = parts(&entry.strs[0]);
                quote!(::zeste::query::translate::library::Text::Single(&[#(#pieces),*]))
            }
        };
        let (code, id) = (&file.code, &entry.id);
        let key = zeste_po::key(library, entry.context.as_deref(), id);
        let (context, plural) = (
            option(entry.context.as_deref()),
            option(entry.plural.as_deref()),
        );
        out.push(quote!(::zeste::query::translate::library::Entry {
            library: #library, code: #code, context: #context, id: #id, plural: #plural,
            key: #key, text: #text,
        }));
    }
    Ok(out)
}

/// A plural's forms, as many as the file's rule says, and its rule
/// written as a function.
fn forms(entry: &Entry, file: &File, rules: &mut Vec<TokenStream>) -> Result<TokenStream, String> {
    let rule: PluralForms = file.plural_forms()?;
    if entry.strs.len() != rule.count {
        return Err(format!(
            "{}, line {}: `{}` has {} forms, and its `Plural-Forms` says {}",
            file.name,
            entry.line,
            entry.id,
            entry.strs.len(),
            rule.count
        ));
    }
    let name = format_ident!("__zeste_rule_{}", rules.len());
    let body: TokenStream = rule.to_rust().parse().expect("a plural rule in Rust");
    rules.push(quote!(fn #name(n: u64) -> usize { #body }));
    let forms = entry.strs.iter().map(|form| {
        let pieces = parts(form);
        quote!(&[#(#pieces),*])
    });
    Ok(quote!(::zeste::query::translate::library::Text::Forms(#name, &[#(#forms),*])))
}

/// Each value a translation names is one of its text's (the library's
/// `msgid`, and its plural), in its text's format (the library formats
/// it).
fn values_checked(entry: &Entry, file: &File) -> Result<(), String> {
    let mut given = placeholders::formats(&entry.id);
    given.extend(entry.plural.iter().flat_map(|p| placeholders::formats(p)));
    let at = |why: String| format!("{}, line {}: {why}", file.name, entry.line);
    for text in &entry.strs {
        placeholders::names(text).map_err(at)?;
        for (name, format) in placeholders::formats(text) {
            let Some((_, theirs)) = given.iter().find(|(n, _)| *n == name) else {
                return Err(at(format!(
                    "`{{{name}}}` is not a value of `{}`: a translation names its text's values",
                    entry.id
                )));
            };
            if *theirs != format {
                return Err(at(format!(
                    "`{}` is written `{}` in `{}`: a translation keeps its text's format",
                    as_written(&name, &format),
                    as_written(&name, theirs),
                    entry.id
                )));
            }
        }
    }
    Ok(())
}

/// A value as a text writes it: `{n}`, `{n:>3}`.
fn as_written(name: &str, format: &str) -> String {
    match format.is_empty() {
        true => format!("{{{name}}}"),
        false => format!("{{{name}:{format}}}"),
    }
}

/// A translation's pieces, as tokens.
fn parts(text: &str) -> Vec<TokenStream> {
    let part = quote!(::zeste::query::translate::library::Part);
    placeholders::pieces(text)
        .into_iter()
        .map(|piece| match piece {
            Piece::Text(text) => quote!(#part::Lit(#text)),
            Piece::Value(name) => quote!(#part::Value(#name)),
        })
        .collect()
}
