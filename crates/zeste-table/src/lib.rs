//! Tables written by people: what an editor composes in a page, kept in a
//! JSON column (zeste's feature `table`: the crate `zeste-table`,
//! re-exported as `zeste::table`). Not a database's table.
//!
//! A [`Table`] is a full grid of [`Cell`]s, its first rows the header, some
//! cells merged. A cell is a text, or a text per language. What a cell
//! holds is the application's: a plain text, Markdown…
//!
//! ```
//! use zeste::table::{OneLanguage, Table};
//!
//! let table: Table = Table::from_rows(vec![vec!["Product", "Price"], vec!["Soap", "< 3 €"]])?
//!     .with_head(1)?;
//! let html = table.html(OneLanguage);
//! assert!(html.contains("<th scope=\"col\">Product</th>"));
//! assert!(html.contains("<td>&lt; 3 €</td>"));
//! # Ok::<(), zeste::table::TableError>(())
//! ```
//!
//! **A `Table` that exists is a right one**: it is checked when it is made
//! and when it is read from JSON ([`TableError`] says what is refused). An
//! input then refuses a wrong one, and `zeste dbcheck` finds those a column
//! already holds.
//!
//! Its files:
//!
//! - `table.rs`: [`Table`], [`Column`], [`Merge`], how one is made and cut;
//! - `cell.rs`: [`Cell`], [`Texts`], [`OneLanguage`];
//! - `check.rs`: [`TableError`], the rules, and the grid of what the merges
//!   cover;
//! - `limits.rs`: [`Limits`], the application's own;
//! - `json.rs`: read from JSON and written to it;
//! - `schema.rs`: its OpenAPI schema, its node in a JSON column;
//! - `html.rs`: its HTML, a cell by the application ([`CellView`]);
//! - `walk.rs`: its texts one by one, read or changed.

#![warn(missing_docs)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

mod cell;
mod check;
mod html;
mod json;
mod limits;
mod schema;
mod table;
mod walk;

pub use cell::{Cell, OneLanguage, Texts};
pub use check::TableError;
pub use html::CellView;
pub use limits::Limits;
pub use table::{Align, Column, Merge, Table};

#[cfg(test)]
mod tests;
