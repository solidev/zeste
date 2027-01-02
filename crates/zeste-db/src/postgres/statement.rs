//! Statements written by hand, their parameters' and their rows' types
//! said ([`Statement`]): run as any query, and **checked against the
//! database** by `zeste dbcheck` (each prepared there: its parameters and
//! its columns compared with the types), and by `zeste check` without one
//! (its `$n` against its parameters). sqlx's guarantee, for zeste's escape
//! hatch.
//!
//! ```ignore
//! # // from: examples/queries/src/statements.rs#statement
//! pub static BOOKED: Statement<(i64,), (String, i32)> = Statement::new(
//!     "booked",
//!     "SELECT s.name, count(*)::int4 \
//!      FROM railway_reservation r \
//!      JOIN railway_journey j ON j.id = r.journey_id \
//!      JOIN railway_station s ON s.id = j.origin_id \
//!      WHERE j.train_id = $1 GROUP BY s.name ORDER BY s.name",
//! );
//!
//! /// The seats booked on a train, by the station it leaves from.
//! pub async fn booked(db: &Db, train: i64) -> Result<Vec<(String, i32)>, Error> {
//!     db.fetch(&BOOKED, (train,)).await
//! }
//!
//! # // from: examples/queries/src/lib.rs#statements
//! .statements(vec![&statements::BOOKED])
//! ```

use std::marker::PhantomData;
use std::time::Instant;

use tokio_postgres::types::{FromSql, ToSql, Type};

use super::row::FromRow;
use super::{Db, Info};
use crate::Error;

/// A statement written by hand: its name, its SQL (`$1`, `$2`… for its
/// parameters), the types of its parameters (`P`, a tuple) and of its rows
/// (`R`, a tuple).
pub struct Statement<P, R> {
    name: &'static str,
    sql: &'static str,
    _types: PhantomData<fn(P) -> R>,
}

impl<P, R> Statement<P, R> {
    /// A statement: its name (what a check names), its SQL.
    pub const fn new(name: &'static str, sql: &'static str) -> Statement<P, R> {
        Statement {
            name,
            sql,
            _types: PhantomData,
        }
    }

    /// Its SQL.
    pub fn sql(&self) -> &'static str {
        self.sql
    }
}

/// The types of a statement's parameters: a tuple, each a `ToSql`.
pub trait Params: Send + Sync {
    /// How many.
    const COUNT: usize;
    /// For each parameter the database prepared, its problem: `None` when
    /// the Rust type sends it.
    fn problems(types: &[Type]) -> Vec<Option<String>>;
    /// The parameters, to send.
    fn refs(&self) -> Vec<&(dyn ToSql + Sync)>;
}

/// The types of a statement's rows: a tuple, each a `FromSql`.
pub trait Columns {
    /// How many.
    const COUNT: usize;
    /// For each column the database prepared, its problem.
    fn problems(types: &[Type]) -> Vec<Option<String>>;
}

fn problem(accepts: bool, rust: &str, ty: &Type) -> Option<String> {
    (!accepts).then(|| format!("`{rust}` is not read from or written as a `{}`", ty.name()))
}

macro_rules! tuples {
    ($($name:ident : $at:tt),+ ; $count:expr) => {
        impl<$($name: ToSql + Sync + Send),+> Params for ($($name,)+) {
            const COUNT: usize = $count;
            fn problems(types: &[Type]) -> Vec<Option<String>> {
                vec![$(types.get($at).and_then(|ty| problem(<$name as ToSql>::accepts(ty), std::any::type_name::<$name>(), ty))),+]
            }
            fn refs(&self) -> Vec<&(dyn ToSql + Sync)> {
                vec![$(&self.$at),+]
            }
        }

        impl<$($name: for<'a> FromSql<'a>),+> Columns for ($($name,)+) {
            const COUNT: usize = $count;
            fn problems(types: &[Type]) -> Vec<Option<String>> {
                vec![$(types.get($at).and_then(|ty| problem(<$name as FromSql>::accepts(ty), std::any::type_name::<$name>(), ty))),+]
            }
        }
    };
}

tuples!(A: 0; 1);
tuples!(A: 0, B: 1; 2);
tuples!(A: 0, B: 1, C: 2; 3);
tuples!(A: 0, B: 1, C: 2, D: 3; 4);
tuples!(A: 0, B: 1, C: 2, D: 3, E: 4; 5);
tuples!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5; 6);
tuples!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6; 7);
tuples!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7; 8);

/// No parameter.
impl Params for () {
    const COUNT: usize = 0;
    fn problems(_: &[Type]) -> Vec<Option<String>> {
        Vec::new()
    }
    fn refs(&self) -> Vec<&(dyn ToSql + Sync)> {
        Vec::new()
    }
}

/// A statement as the checks see it, whatever its types.
pub trait Checked: Send + Sync {
    /// Its name.
    fn name(&self) -> &'static str;
    /// Its SQL.
    fn sql(&self) -> &'static str;
    /// What `zeste check` says without a database: a `$n` beyond its
    /// parameters, or a parameter no `$n` uses.
    fn problems(&self) -> Vec<String>;
    /// What `zeste dbcheck` says of it as the database prepared it.
    fn prepared(&self, params: &[Type], columns: &[(String, Type)]) -> Vec<String>;
}

impl<P: Params, R: Columns> Checked for Statement<P, R> {
    fn name(&self) -> &'static str {
        self.name
    }

    fn sql(&self) -> &'static str {
        self.sql
    }

    fn problems(&self) -> Vec<String> {
        let used = placeholders(self.sql);
        match used == P::COUNT {
            true => Vec::new(),
            false => vec![format!(
                "the statement `{}` uses ${used} at most, and says {} parameters",
                self.name,
                P::COUNT
            )],
        }
    }

    fn prepared(&self, params: &[Type], columns: &[(String, Type)]) -> Vec<String> {
        let mut out = Vec::new();
        let name = self.name;
        if params.len() != P::COUNT {
            out.push(format!(
                "the statement `{name}` takes {} parameters, and says {}",
                params.len(),
                P::COUNT
            ));
        }
        for (at, said) in P::problems(params).into_iter().enumerate() {
            if let Some(said) = said {
                out.push(format!(
                    "the statement `{name}`'s parameter ${}: {said}",
                    at + 1
                ));
            }
        }
        if columns.len() != R::COUNT {
            let names: Vec<&str> = columns.iter().map(|(n, _)| n.as_str()).collect();
            out.push(format!(
                "the statement `{name}` answers {} columns ({}), and its rows read {}",
                columns.len(),
                names.join(", "),
                R::COUNT
            ));
        }
        let types: Vec<Type> = columns.iter().map(|(_, t)| t.clone()).collect();
        for (at, said) in R::problems(&types).into_iter().enumerate() {
            if let Some(said) = said {
                out.push(format!(
                    "the statement `{name}`'s column `{}`: {said}",
                    columns[at].0
                ));
            }
        }
        out
    }
}

/// The highest `$n` of `sql` (outside quotes).
fn placeholders(sql: &str) -> usize {
    let bytes = sql.as_bytes();
    let (mut at, mut most, mut quoted) = (0, 0, false);
    while at < bytes.len() {
        match bytes[at] {
            b'\'' => quoted = !quoted,
            b'$' if !quoted => {
                let digits: String = sql[at + 1..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                if let Ok(n) = digits.parse::<usize>() {
                    most = most.max(n);
                }
            }
            _ => {}
        }
        at += 1;
    }
    most
}

impl Db {
    /// The rows of `statement` with `params`, read as its `R`.
    pub async fn fetch<P: Params, R: FromRow>(
        &self,
        statement: &Statement<P, R>,
        params: P,
    ) -> Result<Vec<R>, Error> {
        // Under a limit, in a transaction of its own that carries it.
        if self.limit.is_some() {
            let body = async |db: &Db| db.fetch(statement, params).await;
            return Box::pin(self.wrapped(body)).await;
        }
        let started = Instant::now();
        let client = self.client().await?;
        let result = client.pg().query(statement.sql, &params.refs()).await;
        client.done(result.is_ok()).await?;
        let outcome = result.map_err(Error::from);
        self.report(
            Info::RAW,
            statement.sql,
            started,
            outcome.as_ref().map(|rows| rows.len() as u64),
        );
        outcome?.iter().map(|row| R::from_row(row, 0)).collect()
    }

    /// `sql` as the database prepares it: its parameters' types, its
    /// columns' names and types. What `zeste dbcheck` compares a
    /// [`Statement`] with.
    pub async fn prepare_types(
        &self,
        sql: &str,
    ) -> Result<(Vec<Type>, Vec<(String, Type)>), Error> {
        let client = self.client().await?;
        let prepared = client.pg().prepare(sql).await;
        client.done(prepared.is_ok()).await?;
        let prepared = prepared?;
        let columns = prepared
            .columns()
            .iter()
            .map(|c| (c.name().to_owned(), c.type_().clone()))
            .collect();
        Ok((prepared.params().to_vec(), columns))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_outside_quotes() {
        assert_eq!(placeholders("SELECT $1, $2 WHERE x = $12"), 12);
        assert_eq!(placeholders("SELECT '$5', $1"), 1);
        assert_eq!(placeholders("SELECT 1"), 0);
    }

    #[test]
    fn a_statement_against_what_was_prepared() {
        static S: Statement<(i64, String), (String, i32)> =
            Statement::new("s", "SELECT name, n FROM t WHERE id = $1 AND name = $2");
        assert!(S.problems().is_empty());
        let ok = S.prepared(
            &[Type::INT8, Type::TEXT],
            &[
                ("name".to_owned(), Type::VARCHAR),
                ("n".to_owned(), Type::INT4),
            ],
        );
        assert!(ok.is_empty(), "{ok:?}");
        let wrong = S.prepared(
            &[Type::INT4],
            &[
                ("name".to_owned(), Type::TEXT),
                ("n".to_owned(), Type::INT8),
            ],
        );
        assert_eq!(wrong.len(), 3, "{wrong:?}");
        assert!(
            wrong[0].contains("takes 1 parameters, and says 2"),
            "{wrong:?}"
        );
        assert!(
            wrong[1].contains("$1: `i64` is not read from or written as a `int4`"),
            "{wrong:?}"
        );
        assert!(
            wrong[2].contains("column `n`: `i32` is not read from or written as a `int8`"),
            "{wrong:?}"
        );
        static T: Statement<(i64,), (i32,)> = Statement::new("t", "SELECT 1");
        assert_eq!(
            T.problems(),
            ["the statement `t` uses $0 at most, and says 1 parameters"]
        );
    }
}
