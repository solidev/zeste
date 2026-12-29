//! A function of the application's database, declared once with its
//! types by `zeste::sql_function!` (zeste-macros): [`SqlFunction`], what a
//! domain creates it from and `zeste check` knows it by, and what the
//! typed function the macro writes is made of ([`NotNullArgument`],
//! [`__declared`]).
//!
//! ```ignore
//! # // from: examples/queries/src/models/article.rs#sql-function
//! zeste::sql_function!(
//!     /// The text without accents, in capitals, its blanks single.
//!     pub normalize_text(Option<String>) -> String
//! );
//! ```
//!
//! `normalize_text(Article::name())` is then a `Typed<String, _>` of the
//! name's nullity, `normalize_text::FUNCTION` its [`SqlFunction`]: the name,
//! the arguments (`["text"]`), the result.

use crate::expr::Expr;
use crate::path::{NotNull, Typed};

/// A function of the database, as `zeste::sql_function!` declares it:
/// its name, its arguments' SQL types and its result's. A domain creates
/// it (`zeste::migrations::Domain::function`), and the checks find it by
/// [`signature`](SqlFunction::signature), as PostgreSQL names it
/// (`normalize_text(text)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SqlFunction {
    /// Its name, as SQL calls it.
    pub name: &'static str,
    /// Each argument's SQL type, in order (`text`).
    pub arguments: &'static [&'static str],
    /// The SQL type it gives.
    pub returns: &'static str,
}

impl SqlFunction {
    /// `name(type, type)`: what PostgreSQL calls it among the functions
    /// of a schema (`pg_get_function_identity_arguments`, its arguments
    /// unnamed), what `zeste inspect` and `zeste dbcheck` read.
    pub fn signature(&self) -> String {
        format!("{}({})", self.name, self.arguments.join(", "))
    }
}

/// The nullity of a value given to an argument declared `T`, not
/// `Option<T>`: only a value never null.
#[diagnostic::on_unimplemented(
    message = "a value that may be null is given to an argument the SQL function declares never null",
    label = "this value may be null",
    note = "declare the argument `Option<T>` in `sql_function!` if the function takes a null (a `STRICT` one gives null for it), or give a value never null (`func::coalesce((value, default))`)"
)]
pub trait NotNullArgument {}

impl NotNullArgument for NotNull {}

/// What the function `sql_function!` writes calls: the declared
/// function of these arguments, of nullity `N`.
#[doc(hidden)]
pub fn __declared<T, N>(name: &'static str, arguments: Vec<Expr>) -> Typed<T, N> {
    Typed::new(Expr::Func(name, arguments))
}
