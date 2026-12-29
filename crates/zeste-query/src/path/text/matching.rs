//! Matching a text: `like`, `ilike`, and Django's lookups as it writes
//! them on PostgreSQL, case-sensitive (`contains`, `startswith`,
//! `endswith`: `LIKE`) and not (`iexact`, `icontains`, `istartswith`,
//! `iendswith`: `UPPER(text) LIKE UPPER(pattern)`). A lookup's term is a
//! literal text, its `%` and `_` escaped ([`like_escape`]); `like` takes
//! a pattern or an expression.

use super::like_escape;
use crate::expr::{Cond, Op};
use crate::path::{Operand, Path, Typed};

/// `%term%`, `term%` or `%term`, the term escaped.
fn pattern(before: &str, term: &str, after: &str) -> String {
    format!("{before}{}{after}", like_escape(term))
}

/// Matching operators, shared by `Path<String>` and `Typed<String>`.
macro_rules! text_matching {
    ($ty:ident) => {
        impl<N> $ty<String, N> {
            /// `LIKE pattern`: `%` and `_` in it are wildcards.
            pub fn like(self, pattern: impl Operand<String>) -> Cond {
                Cond::Cmp(self.into_expr(), Op::Like, pattern.into_expr())
            }

            /// Case-insensitive `LIKE`.
            pub fn ilike(self, pattern: impl Operand<String>) -> Cond {
                Cond::Cmp(self.into_expr(), Op::ILike, pattern.into_expr())
            }

            /// `term` anywhere in the text, case-sensitive: `LIKE '%term%'`,
            /// Django's `contains`. `%` and `_` in `term` are plain.
            pub fn contains(self, term: impl AsRef<str>) -> Cond {
                self.like(pattern("%", term.as_ref(), "%"))
            }

            /// The text starts with `term`, case-sensitive: `LIKE 'term%'`,
            /// Django's `startswith`.
            pub fn startswith(self, term: impl AsRef<str>) -> Cond {
                self.like(pattern("", term.as_ref(), "%"))
            }

            /// The text ends with `term`, case-sensitive: `LIKE '%term'`,
            /// Django's `endswith`.
            pub fn endswith(self, term: impl AsRef<str>) -> Cond {
                self.like(pattern("%", term.as_ref(), ""))
            }

            /// The whole text, whatever the case: `UPPER(text) = UPPER(value)`,
            /// Django's `iexact` on PostgreSQL.
            pub fn iexact(self, value: impl Into<String>) -> Cond {
                Cond::Cmp(
                    self.upper().into_expr(),
                    Op::Eq,
                    Typed::<String>::text(value).upper().into_expr(),
                )
            }

            /// `term` anywhere in the text, whatever the case: `UPPER(text) LIKE
            /// UPPER('%term%')`, Django's `icontains` (faster than `ILIKE` in a
            /// locale that is not `C`). `%` and `_` in `term` are plain.
            pub fn icontains(self, term: impl AsRef<str>) -> Cond {
                self.upper_like(pattern("%", term.as_ref(), "%"))
            }

            /// The text starts with `term`, whatever the case: Django's
            /// `istartswith`.
            pub fn istartswith(self, term: impl AsRef<str>) -> Cond {
                self.upper_like(pattern("", term.as_ref(), "%"))
            }

            /// The text ends with `term`, whatever the case: Django's
            /// `iendswith`.
            pub fn iendswith(self, term: impl AsRef<str>) -> Cond {
                self.upper_like(pattern("%", term.as_ref(), ""))
            }

            /// `UPPER(text) LIKE UPPER(pattern)`.
            fn upper_like(self, pattern: String) -> Cond {
                self.upper().like(Typed::<String>::text(pattern).upper())
            }
        }
    };
}

text_matching!(Path);

text_matching!(Typed);
