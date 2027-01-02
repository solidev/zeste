//! `walk = "300ms"` on `#[resource(..)]`: how long a page's rows may be
//! looked for along the index of its order. A time that does not read, or
//! `0`, does not compile.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, LitStr, Result};

/// The time `lit` says, in milliseconds.
pub fn parse(lit: &LitStr) -> Result<u64> {
    milliseconds(&lit.value()).ok_or_else(|| {
        Error::new(
            lit.span(),
            format!(
                "`walk = \"{}\"` is not a time: write a number of milliseconds or of seconds \
                 (`\"300ms\"`, `\"2s\"`), more than 0",
                lit.value()
            ),
        )
    })
}

fn milliseconds(text: &str) -> Option<u64> {
    let text = text.trim();
    let digits = text.find(|c: char| !c.is_ascii_digit())?;
    let (number, unit) = text.split_at(digits);
    let unit = match unit.trim() {
        "ms" => 1,
        "s" => 1000,
        _ => return None,
    };
    let time = number.parse::<u64>().ok()?.checked_mul(unit)?;
    (time > 0).then_some(time)
}

/// `Option<Duration>` in the code written: the time, or `None`.
pub fn tokens(walk: Option<u64>) -> TokenStream {
    match walk {
        Some(ms) => quote!(::core::option::Option::Some(
            ::core::time::Duration::from_millis(#ms)
        )),
        None => quote!(::core::option::Option::None),
    }
}

#[cfg(test)]
mod tests {
    use super::milliseconds;

    #[test]
    fn a_time_is_a_number_and_its_unit() {
        assert_eq!(milliseconds("300ms"), Some(300));
        assert_eq!(milliseconds(" 2 s "), Some(2000));
        for wrong in ["", "300", "0ms", "1.5s", "2min", "ms", "-1s"] {
            assert_eq!(milliseconds(wrong), None, "{wrong}");
        }
    }
}
