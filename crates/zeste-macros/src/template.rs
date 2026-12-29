//! `#[zeste::template("list.html")]`: an askama template beside the Rust
//! file that names it. The macro finds the file in that file's folder,
//! refuses one that is not there, and writes askama's derive with the
//! file's absolute path, the other options given (`block = ..`,
//! `whitespace = ..`) passed on. `{% extends %}` and `{% include %}` are
//! askama's: beside the template first, then `templates/`.

mod args;
pub mod place;

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, Item, Result};

pub use args::Args;

/// The attribute on `item`, the calling file's folder `folder` (`None`
/// when the compiler does not say it: rust-analyzer's macro server).
pub fn expand(args: Args, item: TokenStream, folder: Option<place::Folder>) -> Result<TokenStream> {
    let options = &args.options;
    let item: Item = syn::parse2(item)?;
    if !matches!(item, Item::Struct(_) | Item::Enum(_)) {
        return Err(Error::new_spanned(
            &item,
            "`#[zeste::template]` is on a struct or an enum: what askama renders",
        ));
    }
    let source = match folder {
        Some(folder) => {
            let path = folder.file(&args.file)?;
            quote!(path = #path)
        }
        // No file said (an editor's macro server, rust-analyzer): the file
        // found under `src/` when it is the only one of its name, else an
        // empty template, so that the editor shows no false error;
        // `cargo build` always knows the file and checks it.
        None => match place::found_in_src(&args.file.value()) {
            Some(path) => quote!(path = #path),
            None => {
                let ext = place::extension(&args.file.value());
                quote!(source = "", ext = #ext)
            }
        },
    };
    Ok(quote! {
        #[derive(::askama::Template)]
        #[template(#source #(, #options)*)]
        #item
    })
}
