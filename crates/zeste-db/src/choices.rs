//! Reading a column whose values are choices
//! ([`zeste_query::TextChoices`]): what `#[derive(TextChoices)]` calls.

use tokio_postgres::types::{FromSql, Type};
use zeste_query::TextChoices;

/// The value of a text column, as a `T`. A value that is not a choice is
/// kept by a type that keeps them; for one that does not, it is an error
/// that names the value and says how to keep it.
pub fn from_sql<T: TextChoices>(
    ty: &Type,
    raw: &[u8],
) -> Result<T, Box<dyn std::error::Error + Sync + Send>> {
    let value = <&str as FromSql>::from_sql(ty, raw)?;
    T::from_value(value).ok_or_else(|| zeste_query::choices::not_a_value::<T>(value).into())
}

/// The column types a choice is read from: those of a text.
pub fn accepts(ty: &Type) -> bool {
    <&str as FromSql>::accepts(ty)
}

/// The column types a value of an enumerated type (`#[derive(EnumType)]`)
/// is read from: an enumerated type's. Its binary form is its label, read
/// by [`from_sql`] as a text's.
pub fn accepts_enum(ty: &Type) -> bool {
    matches!(ty.kind(), tokio_postgres::types::Kind::Enum(_))
}
