//! Trigram similarity (PostgreSQL's `pg_trgm`): how close two texts are,
//! from 0 to 1, Django's `TrigramSimilarity` and
//! `TrigramWordSimilarity`. Behind zeste's feature `trigram`: without it
//! the methods are refused when the code compiles, with a sentence; with
//! it `zeste check` wants a domain declaring the extension `pg_trgm`.

use crate::expr::{Cond, Expr};
use crate::path::{Nullity, Operand, Path, Typed};

/// What the trigram methods ask of the text's nullity: implemented for
/// every nullity with zeste's feature `trigram`, for none without it. So
/// a call without the feature is refused, and says which feature to turn
/// on.
#[diagnostic::on_unimplemented(
    message = "trigram similarity needs zeste's feature `trigram`: `zeste = {{ version = \"…\", features = [\"trigram\"] }}`",
    label = "`similarity`, `word_similarity` and `similar_to` read PostgreSQL's extension `pg_trgm`",
    note = "with the feature, a domain declares the extension: `.extension(\"pg_trgm\")`"
)]
pub trait TrigramFeature {}

#[cfg(feature = "trigram")]
impl<N: Nullity> TrigramFeature for N {}

/// The similarity methods, shared by `Path<String>` and `Typed<String>`.
macro_rules! text_similarity {
    ($ty:ident) => {
        impl<N: Nullity> $ty<String, N> {
            /// How close the text is to `other`, 0 to 1 (`similarity`, a
            /// `real`): the share of their trigrams in common, Django's
            /// `TrigramSimilarity`. `.gt(0.3)` keeps the close ones,
            /// `.desc()` orders the closest first.
            pub fn similarity<O: Operand<String>>(self, other: O) -> Typed<f32, N::Join<O::Null>>
            where
                N: TrigramFeature,
            {
                let args = vec![self.into_expr(), other.into_expr()];
                Typed::new(Expr::Func("similarity", args))
            }

            /// How close `other` is to a part of the text, 0 to 1
            /// (`word_similarity(other, text)`): a short term against a
            /// long label, Django's `TrigramWordSimilarity`.
            pub fn word_similarity<O: Operand<String>>(
                self,
                other: O,
            ) -> Typed<f32, N::Join<O::Null>>
            where
                N: TrigramFeature,
            {
                let args = vec![other.into_expr(), self.into_expr()];
                Typed::new(Expr::Func("word_similarity", args))
            }

            /// Is the text similar to `other`, from `threshold` on (0 to 1)?
            /// `similarity(other).ge(threshold)`, found by a trigram index
            /// (`gin (name gin_trgm_ops)`):
            ///
            /// ```sql
            /// name % $1 AND similarity(name, $1) >= $2
            /// ```
            ///
            /// The operator `%` reads its threshold from a setting of the
            /// server, which the statement carries: sent for its transaction
            /// alone, the one open or a short one of its own. A threshold
            /// out of 0 to 1 is brought back in it; one that is not a number
            /// is 1.
            pub fn similar_to<O: Operand<String>>(self, other: O, threshold: f32) -> Cond
            where
                N: TrigramFeature,
            {
                Cond::Similar {
                    text: self.into_expr(),
                    to: other.into_expr(),
                    threshold: match threshold.is_nan() {
                        true => 1.0,
                        false => threshold.clamp(0.0, 1.0),
                    },
                }
            }
        }
    };
}

text_similarity!(Path);

text_similarity!(Typed);
