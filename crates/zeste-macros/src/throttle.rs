//! `throttle(..)` in `#[resource]`, `#[view]`, `#[endpoint]` and
//! `#[action]`: its rates read when the code compiles.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{Error, LitStr, Result};

/// `throttle(anonymous = "…", user = "…", scope = "…")` or
/// `throttle(none)`, read.
pub struct Throttle {
    none: bool,
    scope: Option<String>,
    anonymous: Option<(u32, u32)>,
    user: Option<(u32, u32)>,
}

/// A rate as DRF writes it, `100/hour` or `5/10minutes`: the same words
/// as `zeste::api::throttle::parse_rate`, which reads it at run time (each
/// tested on the same cases).
pub fn parse_rate(text: &str) -> std::result::Result<(u32, u32), String> {
    let refused = || {
        format!(
            "`{text}` is not a rate: write a number of requests per second, minute, hour or \
             day (`100/hour`), or per a number of them (`5/10minutes`)"
        )
    };
    let (count, per) = text.trim().split_once('/').ok_or_else(refused)?;
    let count: u32 = count.trim().parse().map_err(|_| refused())?;
    if count == 0 {
        return Err(format!(
            "`{text}`: a rate lets at least one request through; `throttle(none)` takes an \
             operation out of throttling"
        ));
    }
    let per = per.trim();
    let digits = per.chars().take_while(char::is_ascii_digit).count();
    let (times, unit) = per.split_at(digits);
    let times: u32 = match times {
        "" => 1,
        times => times.parse().map_err(|_| refused())?,
    };
    let unit = match unit.trim() {
        "s" | "sec" | "second" | "seconds" => 1,
        "m" | "min" | "minute" | "minutes" => 60,
        "h" | "hour" | "hours" => 3600,
        "d" | "day" | "days" => 86_400,
        _ => return Err(refused()),
    };
    match times.checked_mul(unit) {
        Some(seconds) if seconds > 0 => Ok((count, seconds)),
        _ => Err(refused()),
    }
}

/// Reads `throttle(..)`, `meta` at its name.
pub fn parse(meta: &syn::meta::ParseNestedMeta) -> Result<Throttle> {
    let span = meta.path.span();
    let mut throttle = Throttle {
        none: false,
        scope: None,
        anonymous: None,
        user: None,
    };
    let mut none_at: Option<Span> = None;
    let inside = parenthesized(meta, span)?;
    let parser = syn::meta::parser(|inner| throttle.key(&inner, &mut none_at));
    syn::parse::Parser::parse2(parser, inside)?;
    throttle.check(none_at, span)?;
    Ok(throttle)
}

/// What is inside `throttle(..)`, which has parentheses and something in
/// them.
fn parenthesized(meta: &syn::meta::ParseNestedMeta, span: Span) -> Result<TokenStream> {
    if !meta.input.peek(syn::token::Paren) {
        return Err(Error::new(
            span,
            "`throttle` says its rates: `throttle(anonymous = \"100/hour\", user = \"1000/hour\")`, \
             `throttle(scope = \"…\", user = \"…\")`, or `throttle(none)`",
        ));
    }
    let content;
    syn::parenthesized!(content in meta.input);
    let inside: TokenStream = content.parse()?;
    if inside.is_empty() {
        return Err(Error::new(
            span,
            "an empty `throttle(..)`: give `anonymous = \"…\"`, `user = \"…\"`, `scope = \"…\"`, \
             or `none`",
        ));
    }
    Ok(inside)
}

/// A rate's `"100/hour"`, read when the code compiles.
fn rate(inner: &syn::meta::ParseNestedMeta) -> Result<(u32, u32)> {
    let lit: LitStr = inner.value()?.parse()?;
    parse_rate(&lit.value()).map_err(|why| Error::new(lit.span(), why))
}

impl Throttle {
    /// It counts the operation's requests: not `throttle(none)`.
    pub fn counts(&self) -> bool {
        !self.none
    }

    /// One key inside `throttle(..)`; `none_at` is where `none` is
    /// written.
    fn key(
        &mut self,
        inner: &syn::meta::ParseNestedMeta,
        none_at: &mut Option<Span>,
    ) -> Result<()> {
        if inner.path.is_ident("none") {
            self.none = true;
            *none_at = Some(inner.path.span());
        } else if inner.path.is_ident("anonymous") {
            self.anonymous = Some(rate(inner)?);
        } else if inner.path.is_ident("user") {
            self.user = Some(rate(inner)?);
        } else if inner.path.is_ident("scope") {
            let lit: LitStr = inner.value()?.parse()?;
            let name = lit.value();
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return Err(Error::new(
                    lit.span(),
                    "a scope is a name of letters, digits, `_` and `-`: `scope = \"uploads\"`",
                ));
            }
            self.scope = Some(name);
        } else {
            return Err(inner.error(
                "unknown key: expected `anonymous = \"…\"`, `user = \"…\"`, `scope = \"…\"` or \
                 `none`",
            ));
        }
        Ok(())
    }

    /// `none` alone, or at least a rate or a scope.
    fn check(&self, none_at: Option<Span>, span: Span) -> Result<()> {
        if let Some(at) = none_at
            && (self.scope.is_some() || self.anonymous.is_some() || self.user.is_some())
        {
            return Err(Error::new(
                at,
                "`throttle(none)` takes the operation out of throttling: it has no rate nor scope",
            ));
        }
        if !self.none && self.scope.is_none() && self.anonymous.is_none() && self.user.is_none() {
            return Err(Error::new(
                span,
                "an empty `throttle(..)`: give `anonymous = \"…\"`, `user = \"…\"`, `scope = \"…\"`, \
                 or `none`",
            ));
        }
        Ok(())
    }
    /// Its `zeste::api::throttle::Declared`.
    pub fn tokens(&self) -> TokenStream {
        let throttle = quote!(::zeste::api::throttle);
        if self.none {
            return quote!(#throttle::Declared::None);
        }
        let rate = |rate: Option<(u32, u32)>| match rate {
            Some((count, seconds)) => {
                quote!(::core::option::Option::Some(#throttle::Rate::new(#count, #seconds)))
            }
            None => quote!(::core::option::Option::None),
        };
        let scope = match &self.scope {
            Some(scope) => quote!(::core::option::Option::Some(#scope)),
            None => quote!(::core::option::Option::None),
        };
        let (anonymous, user) = (rate(self.anonymous), rate(self.user));
        quote!(#throttle::Declared::Rates {
            scope: #scope,
            anonymous: #anonymous,
            user: #user,
        })
    }
}

/// `Some(Declared)` of a throttle given, `None` otherwise.
pub fn option(throttle: &Option<Throttle>) -> TokenStream {
    match throttle {
        Some(throttle) => {
            let declared = throttle.tokens();
            quote!(::core::option::Option::Some(#declared))
        }
        None => quote!(::core::option::Option::None),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_rate;

    /// The cases of `zeste::api::throttle`'s test.
    #[test]
    fn rates_read_as_at_run_time() {
        assert_eq!(parse_rate("100/hour"), Ok((100, 3600)));
        assert_eq!(parse_rate("5/minute"), Ok((5, 60)));
        assert_eq!(parse_rate("5/10minutes"), Ok((5, 600)));
        assert_eq!(parse_rate("1/day"), Ok((1, 86_400)));
        assert_eq!(parse_rate("3/s"), Ok((3, 1)));
        assert!(parse_rate("100/hr").is_err());
        assert!(parse_rate("0/hour").is_err());
        assert!(parse_rate("hour").is_err());
    }
}
