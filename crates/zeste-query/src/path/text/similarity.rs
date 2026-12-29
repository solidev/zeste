//! Trigram similarity (PostgreSQL's `pg_trgm`): how close two texts are,
//! from 0 to 1, Django's `TrigramSimilarity` and
//! `TrigramWordSimilarity`. Behind zeste's feature `trigram`: without it
//! the methods are refused when the code compiles, with a sentence; with
//! it `zeste check` wants a domain declaring the extension `pg_trgm`.

use crate::expr::Expr;
use crate::path::{Nullity, Operand, Path, Typed};

/// What the trigram methods ask of the text's nullity: implemented for
/// every nullity with zeste's feature `trigram`, for none without it. So
/// a call without the feature is refused, and says which feature to turn
/// on.
#[diagnostic::on_unimplemented(
    message = "trigram similarity needs zeste's feature `trigram`: `zeste = {{ version = \"…\", features = [\"trigram\"] }}`",
    label = "`similarity` and `word_similarity` read PostgreSQL's extension `pg_trgm`",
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
        }
    };
}

text_similarity!(Path);

text_similarity!(Typed);
