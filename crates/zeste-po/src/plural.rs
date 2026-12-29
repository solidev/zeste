//! The header's `Plural-Forms: nplurals=3; plural=(n==1 ? 0 : …);`: how
//! many forms a plural has in the file's language, and which one a count
//! takes. The expression is C's, as gettext reads it ([`Expr`]); the
//! macros turn it into Rust ([`PluralForms::to_rust`]), so that nothing
//! is read when the program runs.

mod expr;
mod rust;

pub use expr::Expr;

/// A language's plural rule.
#[derive(Debug, Clone, PartialEq)]
pub struct PluralForms {
    /// `nplurals`: how many forms a plural has (`msgstr[0]`…).
    pub count: usize,
    /// `plural`: the form of a count `n`, from `0`.
    pub rule: Expr,
}

impl PluralForms {
    /// The rule of a header's value: `nplurals=2; plural=(n > 1);`.
    pub fn parse(value: &str) -> Result<PluralForms, String> {
        let mut count = None;
        let mut rule = None;
        for part in value.split(';').map(str::trim).filter(|p| !p.is_empty()) {
            let (name, text) = part
                .split_once('=')
                .ok_or_else(|| format!("`Plural-Forms`: `{part}` is not `name=value`"))?;
            match name.trim() {
                "nplurals" => count = Some(nplurals(text)?),
                "plural" => {
                    rule = Some(Expr::parse(text).map_err(|why| format!("`Plural-Forms`: {why}"))?)
                }
                other => {
                    return Err(format!(
                        "`Plural-Forms`: `{other}` is neither `nplurals` nor `plural`"
                    ));
                }
            }
        }
        match (count, rule) {
            (Some(count), Some(rule)) => Ok(PluralForms { count, rule }),
            _ => Err("`Plural-Forms` says `nplurals=N; plural=EXPRESSION;`".to_owned()),
        }
    }

    /// The form a count takes: the rule's value, the last form when the
    /// rule goes beyond it.
    pub fn index(&self, n: u64) -> usize {
        usize::try_from(self.rule.eval(n))
            .unwrap_or(usize::MAX)
            .min(self.count - 1)
    }
}

/// `nplurals`'s value: a count from 1.
fn nplurals(text: &str) -> Result<usize, String> {
    match text.trim().parse::<usize>() {
        Ok(count) if count >= 1 => Ok(count),
        _ => Err(format!(
            "`Plural-Forms`: `nplurals={}` is not a count of forms",
            text.trim()
        )),
    }
}

#[cfg(test)]
mod tests;
