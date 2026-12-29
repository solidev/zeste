//! `.cast::<U>()`: a path or an expression converted by the database to
//! another type (`CAST(x AS double precision)`), Django's `Cast`.

use super::{Aggregate, Path, Typed};
use crate::expr::Expr;
use crate::sql_type::SqlType;

macro_rules! cast {
    ($ty:ident) => {
        impl<T, N> $ty<T, N> {
            /// The value converted by the database to a `U`: `CAST(x AS
            /// <U's SQL type>)`, Django's `Cast`. Its nullity is kept (a
            /// null stays one). A value that does not convert (a text
            /// that is no number) is the database's error, when the query
            /// runs.
            pub fn cast<U: SqlType>(self) -> Typed<U, N> {
                Typed::new(Expr::Cast(Box::new(self.into_expr()), U::SQL))
            }
        }
    };
}

cast!(Path);

cast!(Typed);

cast!(Aggregate);

#[cfg(test)]
mod tests;
