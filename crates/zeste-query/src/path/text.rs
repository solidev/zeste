//! The functions of texts, written once by a macro for [`Path`] and
//! [`Typed`]: `upper`, `lower`, `length`, `trim`, `substr`, `replace`,
//! `left`, `right`, `unaccent`. Matching (`like`, Django's lookups) is in
//! [`matching`], trigram similarity in [`similarity`].

use super::{Nullity, Operand, Path, Typed};
use crate::expr::Expr;
use crate::value::Value;

mod matching;
mod similarity;

pub use similarity::TrigramFeature;

/// Escapes what `LIKE` reads as a wildcard (`\`, `%`, `_`), so that a text is
/// matched as written.
pub fn like_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `name(text, args…)`, a text or a number of the text's nullity, joined
/// with the arguments'.
fn function<U, N>(name: &'static str, text: Expr, args: Vec<Expr>) -> Typed<U, N> {
    let mut all = vec![text];
    all.extend(args);
    Typed::new(Expr::Func(name, all))
}

/// Text functions, shared by `Path<String>` and `Typed<String>`.
macro_rules! text_ops {
    ($ty:ident) => {
        impl<N> $ty<String, N> {
            /// The text in capitals (`UPPER`): with `like`, what Django's
            /// case-insensitive lookups are on PostgreSQL.
            pub fn upper(self) -> Typed<String, N> {
                function("upper", self.into_expr(), vec![])
            }

            /// The text in small letters (`LOWER`), Django's `Lower`.
            pub fn lower(self) -> Typed<String, N> {
                function("lower", self.into_expr(), vec![])
            }

            /// How many characters (`LENGTH`), Django's `Length`.
            pub fn length(self) -> Typed<i32, N> {
                function("length", self.into_expr(), vec![])
            }

            /// The text without its spaces at both ends (`TRIM`), Django's
            /// `Trim`.
            pub fn trim(self) -> Typed<String, N> {
                function("btrim", self.into_expr(), vec![])
            }

            /// The text with its accents removed (PostgreSQL `unaccent` extension).
            pub fn unaccent(self) -> Typed<String, N> {
                function("unaccent", self.into_expr(), vec![])
            }

            /// `len` characters from the `from`th, the first being 1
            /// (`SUBSTR`), Django's `Substr`.
            pub fn substr<F: Operand<i32>, L: Operand<i32>>(
                self,
                from: F,
                len: L,
            ) -> Typed<String, <N::Join<F::Null> as Nullity>::Join<L::Null>>
            where
                N: Nullity,
            {
                let args = vec![from.into_expr(), len.into_expr()];
                function("substr", self.into_expr(), args)
            }

            /// Each `from` in the text replaced by `to` (`REPLACE`),
            /// Django's `Replace`.
            pub fn replace<F: Operand<String>, R: Operand<String>>(
                self,
                from: F,
                to: R,
            ) -> Typed<String, <N::Join<F::Null> as Nullity>::Join<R::Null>>
            where
                N: Nullity,
            {
                let args = vec![from.into_expr(), to.into_expr()];
                function("replace", self.into_expr(), args)
            }

            /// The first `n` characters (`LEFT`), Django's `Left`.
            pub fn left<C: Operand<i32>>(self, n: C) -> Typed<String, N::Join<C::Null>>
            where
                N: Nullity,
            {
                function("left", self.into_expr(), vec![n.into_expr()])
            }

            /// The last `n` characters (`RIGHT`), Django's `Right`.
            pub fn right<C: Operand<i32>>(self, n: C) -> Typed<String, N::Join<C::Null>>
            where
                N: Nullity,
            {
                function("right", self.into_expr(), vec![n.into_expr()])
            }
        }
    };
}

text_ops!(Path);

text_ops!(Typed);

impl Typed<String> {
    /// A text literal as a typed expression, to apply a function to it.
    pub fn text(value: impl Into<String>) -> Self {
        Typed::new(Expr::Lit(Value::Text(value.into())))
    }
}

#[cfg(test)]
mod tests;
