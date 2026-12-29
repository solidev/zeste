//! [`Money`]: an amount in cents, a column type of this crate's own
//! (`bigint` in PostgreSQL), as a third party would add one.

use std::error::Error;

use zeste::db::{FromSql, Type};

// ANCHOR: money
/// An amount, in cents. `Default` is asked by the model derive (a row
/// read partially fills the columns it did not read with it).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Money(pub i64);

/// Sent as a parameter of a query (`spent > $1`): its cents.
impl zeste::query::ToValue for Money {
    fn to_value(self) -> zeste::query::Value {
        zeste::query::Value::Int(self.0)
    }
}

/// Read from the database: an `i64`.
impl<'a> FromSql<'a> for Money {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Money, Box<dyn Error + Sync + Send>> {
        i64::from_sql(ty, raw).map(Money)
    }

    fn accepts(ty: &Type) -> bool {
        <i64 as FromSql>::accepts(ty)
    }
}
// ANCHOR_END: money
