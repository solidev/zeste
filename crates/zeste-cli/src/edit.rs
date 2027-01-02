//! Editing what the tool wrote: a line inserted in a list, never a file
//! rewritten.
//!
//! Rust is edited in a few places only, each a list the tool itself wrote:
//! the chain of `app()`, the `vec!` of `schema()`, the chain of `api()`,
//! the modules of a models crate.
//! They are found with `syn`, and a line of text is inserted; when a list
//! is not as expected, nothing changes and the caller prints the line to
//! add. Manifests are edited with `toml_edit`, which keeps comments and
//! order.
//!
//! - `chain.rs`: the chains of `app()` and `api()`, read and grown;
//! - `insert.rs`: an item in `schema()`'s `vec!`, a `pub mod`, a struct;
//! - `lines.rs`: a model's `mod` and `pub use` in a models crate's `lib.rs`;
//! - `read.rs`: a struct's fields and their attributes, a file's imports;
//! - `models.rs`: the models a file declares, those `schema()` lists;
//! - `manifest.rs`: a dependency added to a manifest.
//!
//! Here, what they share: a file parsed, a function found, a position
//! (line and column) as an offset in the text.

use proc_macro2::LineColumn;
use syn::{Expr, File, Item, ItemFn, Stmt};

mod chain;
mod insert;
mod lines;
mod manifest;
mod models;
mod read;
#[cfg(test)]
mod tests;

pub use chain::{chain_args, chain_insert};
pub use insert::{add_derive, insert_before_fn, mod_insert, vec_insert};
pub use lines::{after_last, below_doc, module_insert};
pub use manifest::{
    add_path_dependency, add_workspace_dependency, add_workspace_feature, copy_dependency,
    manifest, share_dependency,
};
pub use models::{elsewhere_given, elsewhere_models, has_model, models, schema_models};
pub use read::{behaviour_columns, declared_types, imports, struct_fields, type_roots};

/// Why a list could not be edited: said to the user with the line to add.
pub type Refused = String;

/// A Rust file parsed, or why it is not edited.
fn parse(source: &str) -> Result<File, Refused> {
    syn::parse_file(source).map_err(|e| format!("the file does not parse: {e}"))
}

/// The free function `name` of a file.
fn find_fn<'a>(file: &'a File, name: &str) -> Option<&'a ItemFn> {
    file.items.iter().find_map(|item| match item {
        Item::Fn(f) if f.sig.ident == name => Some(f),
        _ => None,
    })
}

/// The expression a function ends with, its value: the list the tool
/// edits.
fn tail(f: &ItemFn) -> Option<&Expr> {
    match f.block.stmts.last()? {
        Stmt::Expr(expr, None) => Some(expr),
        _ => None,
    }
}

/// The byte offset of a line and column (1-based line, column in chars).
fn offset(source: &str, at: LineColumn) -> usize {
    let mut line_start = 0;
    for _ in 1..at.line {
        line_start += source[line_start..].find('\n').map_or(0, |i| i + 1);
    }
    source[line_start..]
        .char_indices()
        .nth(at.column)
        .map_or(source.len(), |(i, _)| line_start + i)
}

/// The byte offset just after the end of line `line` (1-based).
fn after_line(source: &str, line: usize) -> usize {
    let mut at = 0;
    for _ in 0..line {
        match source[at..].find('\n') {
            Some(i) => at += i + 1,
            None => return source.len(),
        }
    }
    at
}

/// The text of line `line` (1-based); empty past the end.
fn line_text(source: &str, line: usize) -> &str {
    source.lines().nth(line - 1).unwrap_or("")
}

/// The spaces a line starts with: an inserted line takes its neighbour's.
fn indent_of(text: &str) -> &str {
    &text[..text.len() - text.trim_start().len()]
}
