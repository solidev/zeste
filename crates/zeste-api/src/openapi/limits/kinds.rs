//! Which types take which limits, so that a length on a number does not
//! compile: a text, a number, a whole number; an `Option`, a list or a
//! pointer of them.

use std::borrow::Cow;

/// A text, or an `Option` or a list of texts: what `max_length`,
/// `min_length`, `format = "email"` and `"uri"` are for.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a text: `max_length`, `min_length` and the formats `email` and `uri` are a text's",
    label = "not a text, nor an `Option` or a list of texts",
    note = "a type of yours written as a text says its limits on its own field, or `#[schema(as = String)]` here"
)]
pub trait TextLimits {}

/// A number, or an `Option` or a list of numbers: what `min` and `max` are
/// for.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a number: `min` and `max` are a number's",
    label = "not a number, nor an `Option` or a list of numbers",
    note = "a text's length is `min_length` and `max_length`"
)]
pub trait NumberLimits {}

/// A whole number, or an `Option` or a list of them: what `format =
/// "money-cents"` is for.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a whole number: an amount in `money-cents` is a number of cents",
    label = "not an integer, nor an `Option` or a list of integers"
)]
pub trait WholeLimits {}

/// The containers a limit goes through.
macro_rules! through {
    ($($kind:ident),+) => {$(
        impl<T: $kind> $kind for Option<T> {}
        impl<T: $kind> $kind for Vec<T> {}
        impl<T: $kind, const N: usize> $kind for [T; N] {}
        impl<T: $kind, S> $kind for std::collections::HashSet<T, S> {}
        impl<T: $kind> $kind for std::collections::BTreeSet<T> {}
        impl<T: $kind + ?Sized> $kind for Box<T> {}
        impl<T: $kind + ?Sized> $kind for &T {}
        impl<T: $kind + ?Sized> $kind for std::sync::Arc<T> {}
    )+};
}

through!(TextLimits, NumberLimits, WholeLimits);

impl TextLimits for String {}
impl TextLimits for str {}
impl<T: TextLimits + ToOwned + ?Sized> TextLimits for Cow<'_, T> {}

macro_rules! whole {
    ($($ty:ty),+) => {
        $(impl WholeLimits for $ty {}
        impl NumberLimits for $ty {})+
    };
}

whole!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl NumberLimits for f32 {}
impl NumberLimits for f64 {}
