//! `#[zeste::template("list.html", block = "rows")]`'s arguments: the
//! file, relative to the Rust file's folder, then askama's options as
//! they are.

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Error, LitStr, Meta, Token};

/// What the attribute says.
pub struct Args {
    /// The template's file, from the Rust file's folder.
    pub file: LitStr,
    /// askama's other options (`block = "rows"`), passed on.
    pub options: Vec<Meta>,
}

const SHAPE: &str = "`#[zeste::template(\"list.html\")]` names its file: a string, relative to \
                     the folder of this Rust file (askama's options after it: `block = \"rows\"`)";

impl Parse for Args {
    fn parse(input: ParseStream) -> syn::Result<Args> {
        if !input.peek(LitStr) {
            return Err(Error::new(input.span(), SHAPE));
        }
        let file: LitStr = input.parse()?;
        let mut options = Vec::new();
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            let rest = Punctuated::<Meta, Token![,]>::parse_terminated(input)?;
            for option in rest {
                if option.path().is_ident("path") || option.path().is_ident("source") {
                    return Err(Error::new_spanned(
                        option,
                        "the file is the first argument: `#[zeste::template(\"list.html\")]`, \
                         beside this Rust file",
                    ));
                }
                options.push(option);
            }
        }
        Ok(Args { file, options })
    }
}
