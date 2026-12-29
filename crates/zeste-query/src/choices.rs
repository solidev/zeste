//! The values of a column as a Rust `enum`, declared once with their
//! labels: Django's `models.TextChoices`.
//!
//! ```ignore
//! # // from: examples/api/src/models/reservation.rs#choices
//! #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
//! pub enum Status {
//!     #[default]
//!     #[choice("booked", "Booked")]
//!     Booked,
//!     #[choice("cancelled", "Cancelled")]
//!     Cancelled,
//! }
//! ```
//!
//! The derive writes this trait and what a column, an input, a filter and
//! the OpenAPI document need of the type, all from the one declaration.
//!
//! A table often holds values from before its choices were written. An
//! enum that says so keeps them, as they are:
//!
//! ```ignore
//! # // from: examples/api/src/models/train.rs#other
//! /// What a train carries. The fleet was loaded from an older register,
//! /// whose other kinds are kept as they were.
//! #[derive(Debug, Clone, Default, PartialEq, Eq, TextChoices)]
//! pub enum TrainKind {
//!     #[default]
//!     #[choice("passenger", "Passengers")]
//!     Passenger,
//!     #[choice("freight", "Goods")]
//!     Freight,
//!     #[choice(other)]
//!     Other(String),
//! }
//! ```
//!
//! With it, a value that is not a choice is read as `Other("…")`, written
//! back as it was, and sent as it is; without it, such a value is an
//! error when its row is read, that names it. Either way a client can
//! only *send* a choice.

/// A type whose values are a column's choices. Written by
/// `#[derive(TextChoices)]`.
pub trait TextChoices: Sized {
    /// Each choice: its value, as the column holds it, and its label.
    const CHOICES: &'static [(&'static str, &'static str)];
    /// Does it keep the values that are not choices (`#[choice(other)]`)?
    const OPEN: bool;

    /// The value, as the column holds it.
    fn value(&self) -> &str;

    /// The choice of this value. `None` for a value that is not one,
    /// whether the type keeps such values or not.
    fn choice(value: &str) -> Option<Self>;

    /// The value read from a column: its choice, or, for a type that
    /// keeps them, the value as it is. `None` for a value that is not a
    /// choice of a type that keeps none.
    fn from_value(value: &str) -> Option<Self>;

    /// The label of the choice; the value itself when it is not one.
    fn label(&self) -> &str {
        let value = self.value();
        match Self::CHOICES.iter().find(|(choice, _)| *choice == value) {
            Some((_, label)) => label,
            None => value,
        }
    }

    /// The label of the choice in the language `lang` says, from the
    /// crate's catalogue (zeste's feature `translate`: each label is a
    /// text of `locale/<code>.po`); the master's, `label()`, without it.
    fn label_in(&self, lang: impl crate::translate::HasLanguage) -> &str {
        let _ = lang;
        self.label()
    }

    /// Is the value one of the choices? Always, for a type that keeps no
    /// other.
    fn is_choice(&self) -> bool {
        let value = self.value();
        Self::CHOICES.iter().any(|(choice, _)| *choice == value)
    }
}

/// The choices of a type, for a derive that does not know whether it has
/// any: `ChoicesOf::<T>::CHOICES` is the type's when it is a
/// [`TextChoices`], `None` otherwise (with [`NotChoices`] in scope). An
/// inherent constant is taken before a trait's.
pub struct ChoicesOf<T>(std::marker::PhantomData<fn() -> T>);

impl<T: TextChoices> ChoicesOf<T> {
    /// The type's choices.
    pub const CHOICES: Option<crate::meta::Choices> = Some(crate::meta::Choices {
        values: T::CHOICES,
        open: T::OPEN,
    });
}

/// An array of choices (`Vec<T>`, Django's `ArrayField` of a `CharField`
/// with `choices`): the choices of its element. `zeste dbcheck` reads the
/// array's elements (the column's SQL type ends in `[]`).
impl<T: TextChoices> ChoicesOf<Vec<T>> {
    /// The element's choices.
    pub const CHOICES: Option<crate::meta::Choices> = ChoicesOf::<T>::CHOICES;
}

/// What [`ChoicesOf`] gives a type that is not choices: no choices. A trait,
/// so that the inherent constant of a [`TextChoices`] type is taken first.
pub trait NotChoices {
    /// No choices.
    const CHOICES: Option<crate::meta::Choices> = None;
}

impl<T> NotChoices for ChoicesOf<T> {}

/// An enum of choices held in a column of a PostgreSQL enumerated type
/// (`CREATE TYPE record_status AS ENUM (…)`), rather than in a text:
/// written by `#[derive(EnumType)]`. Its choices' values are the type's
/// labels, in order; it keeps no other value (the database refuses them).
#[diagnostic::on_unimplemented(
    message = "cannot tell the SQL type of `{Self}`",
    label = "a column of a type zeste does not know",
    note = "give it, `#[column(sql = \"…\")]`; a text's length, `#[column(max_length = n)]` (an enum of choices, `TextChoices`); or derive `EnumType` for a PostgreSQL enumerated type"
)]
pub trait EnumType: TextChoices {
    /// The type's name in the database (`record_status`).
    const NAME: &'static str;
    /// The name of an array of it (`record_status[]`).
    const ARRAY: &'static str;
}

/// The enumerated type of a column's Rust type, for a derive that does not
/// know whether it is one: `EnumTypeOf::<T>::NAME` is `Some` for an
/// [`EnumType`] (and a `Vec` of one), `None` otherwise (with
/// [`NotEnumType`] in scope), as [`ChoicesOf`].
pub struct EnumTypeOf<T>(std::marker::PhantomData<fn() -> T>);

impl<T: EnumType> EnumTypeOf<T> {
    /// The type's name.
    pub const NAME: Option<&'static str> = Some(T::NAME);
}

impl<T: EnumType> EnumTypeOf<Vec<T>> {
    /// The element's type's name.
    pub const NAME: Option<&'static str> = Some(T::NAME);
}

/// What [`EnumTypeOf`] gives a type that is no enumerated type: `None`.
pub trait NotEnumType {
    /// No enumerated type.
    const NAME: Option<&'static str> = None;
}

impl<T> NotEnumType for EnumTypeOf<T> {}

/// What a client is told of a value that is not a choice: Django REST
/// framework's own words.
pub fn not_a_choice(value: &str) -> String {
    format!("\"{value}\" is not a valid choice.")
}

/// What is logged of a column's value that is not a choice, for a type
/// that keeps none: the value, the type, and what to do.
pub fn not_a_value<T: TextChoices>(value: &str) -> String {
    let choices: Vec<&str> = T::CHOICES.iter().map(|(choice, _)| *choice).collect();
    format!(
        "`{value}` is not a choice of `{}` ({}): the column holds a value from before its \
         choices; add `#[choice(other)] Other(String)` to the type to keep such values",
        std::any::type_name::<T>(),
        choices.join(", ")
    )
}

/// The JSON schema of the type: its values, each with its label. A type
/// that keeps other values is a string whose known values are told, not
/// an enumeration: an answer may hold another.
pub fn schema<T: TextChoices>() -> serde_json::Value {
    let labelled: Vec<String> = T::CHOICES
        .iter()
        .map(|(choice, label)| format!("`{choice}`: {label}"))
        .collect();
    let values: Vec<&str> = T::CHOICES.iter().map(|(choice, _)| *choice).collect();
    // The labels, beside the values: a field's own description replaces
    // the type's.
    let labels: Vec<&str> = T::CHOICES.iter().map(|(_, label)| *label).collect();
    match T::OPEN {
        false => serde_json::json!({
            "type": "string",
            "enum": values,
            "x-enum-descriptions": labels,
            "description": labelled.join("; "),
        }),
        true => serde_json::json!({
            "type": "string",
            "description": format!(
                "{}. A row from before these choices may hold another value; only these are accepted.",
                labelled.join("; ")
            ),
            "x-choices": values,
            "x-enum-descriptions": labels,
        }),
    }
}

/// Are two of these values the same? What the derive refuses when the
/// code compiles.
pub const fn distinct(values: &[&str]) -> bool {
    let mut a = 0;
    while a < values.len() {
        let mut b = a + 1;
        while b < values.len() {
            if same(values[a], values[b]) {
                return false;
            }
            b += 1;
        }
        a += 1;
    }
    true
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}
