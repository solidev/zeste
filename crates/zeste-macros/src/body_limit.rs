//! `body_limit = "2 GiB"` on `#[action(..)]` and `#[resource(..)]`: the
//! largest body the route reads, in bytes, KiB, MiB or GiB. A size that
//! does not read, or `0`, does not compile.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, LitStr, Result};

/// The size `lit` says, in bytes.
pub fn parse(lit: &LitStr) -> Result<u64> {
    let value = lit.value();
    let refused = || {
        Error::new(
            lit.span(),
            format!(
                "`body_limit = \"{value}\"` is not a size: write a number of bytes, or of KiB, \
                 MiB or GiB (`\"64 MiB\"`, `\"2 GiB\"`), more than 0"
            ),
        )
    };
    let text = value.trim();
    let digits = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(digits);
    let number: u64 = number.parse().map_err(|_| refused())?;
    let unit = match unit.trim() {
        "" => 1,
        "KiB" => 1 << 10,
        "MiB" => 1 << 20,
        "GiB" => 1 << 30,
        _ => return Err(refused()),
    };
    match number.checked_mul(unit) {
        Some(bytes) if bytes > 0 => Ok(bytes),
        _ => Err(refused()),
    }
}

/// `Option<u64>` in the code written: the size, or `None`.
pub fn tokens(limit: Option<u64>) -> TokenStream {
    match limit {
        Some(bytes) => quote!(::core::option::Option::Some(#bytes)),
        None => quote!(::core::option::Option::None),
    }
}
