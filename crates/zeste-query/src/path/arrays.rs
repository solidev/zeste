//! The operators of array columns: containment and overlap (`@>`, `&&`),
//! of texts, of integers and of choices, and the aggregates that build an
//! array (`array_agg`).

use super::{Path, Typed};
use crate::expr::{Cond, Expr, Op};
use crate::value::Value;

impl<N> Path<Vec<String>, N> {
    /// The array as text (`{a,b}`), to search in: what Django's `icontains`
    /// does on an array column (`CAST(col AS text)`).
    pub fn as_text(self) -> Typed<String, N> {
        Typed::new(Expr::Wrapped(
            "CAST({} AS text)",
            Box::new(self.into_expr()),
        ))
    }
}

impl<N> Path<i64, N> {
    /// The values of the rows of the query, as a sorted array: an aggregate.
    pub fn array_agg(self) -> Typed<Vec<i64>> {
        Typed::new(Expr::OrderedAgg(
            "ARRAY_AGG",
            Box::new(self.into_expr()),
            vec![],
        ))
    }
}

/// The texts of the rows of the query, as a sorted array: an aggregate,
/// Django's `ArrayAgg` of a text.
macro_rules! text_array_agg {
    ($ty:ident) => {
        impl<N> $ty<String, N> {
            /// The texts of the rows of the query, as a sorted array: an
            /// aggregate, read as a `Vec<String>`.
            pub fn array_agg(self) -> Typed<Vec<String>> {
                Typed::new(Expr::OrderedAgg(
                    "ARRAY_AGG",
                    Box::new(self.into_expr()),
                    vec![],
                ))
            }
        }
    };
}

text_array_agg!(Path);

text_array_agg!(Typed);

impl<T: crate::TypedKey, N> Path<T, N> {
    /// The keys of the rows of the query, as a sorted array: an aggregate,
    /// read as a `Vec` of the column's keys (`Vec<WagonId>`).
    pub fn array_agg(self) -> Typed<Vec<T>> {
        Typed::new(Expr::OrderedAgg(
            "ARRAY_AGG",
            Box::new(self.into_expr()),
            vec![],
        ))
    }
}

impl<N> Path<Vec<String>, N> {
    /// The array column holds every one of `values` (`@>`): Django's
    /// `contains` on an `ArrayField`.
    pub fn contains<S: Into<String>>(self, values: impl IntoIterator<Item = S>) -> Cond {
        let values = values.into_iter().map(Into::into).collect();
        Cond::Cmp(
            self.into_expr(),
            Op::Contains,
            Expr::Lit(Value::TextArray(values)),
        )
    }

    /// The array column holds at least one of `values` (`&&`): Django's
    /// `overlap`.
    pub fn overlaps<S: Into<String>>(self, values: impl IntoIterator<Item = S>) -> Cond {
        let values = values.into_iter().map(Into::into).collect();
        Cond::Cmp(
            self.into_expr(),
            Op::Overlaps,
            Expr::Lit(Value::TextArray(values)),
        )
    }
}

/// `contains` and `overlaps` on an array of choices
/// ([`TextChoices`](crate::TextChoices)): the values compared are the
/// type's, so a value that is not a choice does not compile, and is never
/// sent by a client (its input refuses it, a 400).
impl<T: crate::TextChoices, N> Path<Vec<T>, N> {
    /// The array column holds every one of `values` (`@>`): Django's
    /// `contains` on an `ArrayField`.
    pub fn contains<V: ChoiceOf<T>>(self, values: impl IntoIterator<Item = V>) -> Cond {
        Cond::Cmp(
            self.into_expr(),
            Op::Contains,
            Expr::Lit(Value::TextArray(choice_values(values))),
        )
    }

    /// The array column holds at least one of `values` (`&&`): Django's
    /// `overlap`.
    pub fn overlaps<V: ChoiceOf<T>>(self, values: impl IntoIterator<Item = V>) -> Cond {
        Cond::Cmp(
            self.into_expr(),
            Op::Overlaps,
            Expr::Lit(Value::TextArray(choice_values(values))),
        )
    }
}

/// What an array of choices `T` is compared with: its choices.
#[diagnostic::on_unimplemented(
    message = "an array of `{T}` is compared with its choices, not with `{Self}`",
    label = "not a `{T}`"
)]
pub trait ChoiceOf<T> {
    /// The choice's value, as the column holds it.
    fn choice_value(&self) -> String;
}

impl<T: crate::TextChoices> ChoiceOf<T> for T {
    fn choice_value(&self) -> String {
        self.value().to_owned()
    }
}

fn choice_values<T, V: ChoiceOf<T>>(values: impl IntoIterator<Item = V>) -> Vec<String> {
    values.into_iter().map(|v| v.choice_value()).collect()
}

/// `contains` and `overlaps` on an array of integers. The values are sent
/// as one array parameter, converted to the column's type
/// (`smallint[]`, `integer[]`, `bigint[]`) by the database layer: the
/// column is compared as it is, an index on it usable.
macro_rules! int_array_ops {
    ($($int:ty),*) => {$(
        impl<N> Path<Vec<$int>, N> {
            /// The array column holds every one of `values` (`@>`).
            pub fn contains(self, values: impl IntoIterator<Item = i64>) -> Cond {
                Cond::Cmp(
                    self.into_expr(),
                    Op::Contains,
                    Expr::Lit(Value::IntArray(values.into_iter().collect())),
                )
            }

            /// The array column holds at least one of `values` (`&&`).
            pub fn overlaps(self, values: impl IntoIterator<Item = i64>) -> Cond {
                Cond::Cmp(
                    self.into_expr(),
                    Op::Overlaps,
                    Expr::Lit(Value::IntArray(values.into_iter().collect())),
                )
            }
        }
    )*};
}

int_array_ops!(i16, i32, i64);
