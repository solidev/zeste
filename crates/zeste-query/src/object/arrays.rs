//! What a bulk write can send of an array column: each row's array as
//! its text (`{"a","b \"c\"",NULL}`), cast back by the database, since
//! `unnest` cannot give the rows of a two-dimensional array. An element
//! type written as text is an [`ArrayText`]; the derive names the element
//! types of a model's array columns ([`Object::Arrays`](super::Object)),
//! and a bulk write asks that each be one: a type zeste cannot write as
//! text (a geometry, an address, an enum of PostgreSQL's) is refused
//! when the code compiles.

/// An element type of an array column that a bulk write sends as text.
#[diagnostic::on_unimplemented(
    message = "a bulk write sends an array column's elements as text, and `{Self}` cannot be written as one",
    label = "an element type of one of the model's array columns",
    note = "write these rows one by one (`insert`, `save`), or by a statement of your own (`execute_sql`)"
)]
pub trait ArrayText {}

/// The element types of a model's array columns, a tuple: each an
/// [`ArrayText`].
#[diagnostic::on_unimplemented(
    message = "a bulk write sends an array column's elements as text, and `{Self}` are not all written as one",
    label = "the element types of the model's array columns"
)]
pub trait ArrayTexts {}

macro_rules! texts {
    ($($t:ty),* $(,)?) => {$(impl ArrayText for $t {})*};
}

texts!(
    String,
    i16,
    i32,
    i64,
    f32,
    f64,
    bool,
    uuid::Uuid,
    jiff::civil::Date,
    jiff::civil::DateTime,
    jiff::civil::Time,
    jiff::Timestamp,
    crate::interval::Interval,
    serde_json::Value,
);

#[cfg(feature = "decimal")]
impl ArrayText for rust_decimal::Decimal {}

impl<T: ArrayText> ArrayText for Option<T> {}

macro_rules! tuples {
    ($($name:ident),*) => {
        impl<$($name: ArrayText),*> ArrayTexts for ($($name,)*) {}
    };
}

tuples!();
tuples!(A);
tuples!(A, B);
tuples!(A, B, C);
tuples!(A, B, C, D);
tuples!(A, B, C, D, E);
tuples!(A, B, C, D, E, F);
tuples!(A, B, C, D, E, F, G);
tuples!(A, B, C, D, E, F, G, H);
tuples!(A, B, C, D, E, F, G, H, I);
tuples!(A, B, C, D, E, F, G, H, I, J);
tuples!(A, B, C, D, E, F, G, H, I, J, K);
tuples!(A, B, C, D, E, F, G, H, I, J, K, L);
