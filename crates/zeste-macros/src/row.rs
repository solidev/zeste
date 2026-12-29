//! `#[derive(Row)]`: a struct whose fields say where their columns come
//! from, read as the rows of a query of one model.
//!
//! From the fields, in their order, the derive writes the select list
//! (`columns()`), the reading of a row (`FromRow`), and the bounds that
//! hold each field's type to what its column gives (`ReadAs`, through
//! `zeste::query::row::read_as`): the three come from one list and cannot
//! drift apart. No name is looked up when a row is read.
//!
//! It also writes `Serialize` and `JsonSchema`, as `#[derive(Serializer)]`
//! does: a key whose model has a prefix goes out with it, and is described
//! so; `#[row(name = "…")]` is a field's name on the wire.
//!
//! A field `#[row(nested = region.parent)]` is another row of the model at
//! the end of that path, read in the same query: its columns are written
//! from the path (`zeste::db::nested`), appended to the select list, and
//! read from where they start; behind a nullable key it is an `Option`,
//! and a column more says whether the row is there. A row nests only where
//! its own columns are all written from the path it is given: an `expr`
//! written from the model's root (`expr = Region::…`) is refused there, by
//! a trait the derive writes with the field's name in its sentence.
//!
//! [`expand`] parses, checks, then writes:
//!
//! - `def.rs`: the struct into a [`RowDef`], its fields through `field.rs`
//!   (a field's `#[row(..)]`);
//! - `check.rs`: the mistakes that need the whole row (two fields of one
//!   name on the wire; what a row without a model cannot have);
//! - `emit.rs`: the items of a row of a model, in order, one file per
//!   concern in `emit/`; `cte.rs`: a row and a CTE (`CteRow`, its columns'
//!   struct), and the items of a row without a model (`#[row(cte)]`).

mod check;
mod cte;
mod def;
mod emit;
mod field;

use proc_macro2::{Span, TokenStream};
use syn::{DeriveInput, Expr, Ident, Path, Result, Type, Visibility};

/// `#[derive(Row)]`: the struct parsed and checked, then the items of a
/// row of its model written, or those of a row without a model
/// (`#[row(cte)]`).
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    crate::dates::refuse_chrono(&input)?;
    let row = RowDef::parse(&input)?;
    match &row.model {
        Some(model) => {
            check::wire_names(&row)?;
            Ok(emit::all(&row, model))
        }
        None => {
            check::without_model(&row)?;
            Ok(cte::without_model(&row))
        }
    }
}

/// A row, as its derive reads it: what every generated item is written
/// from.
struct RowDef {
    /// The struct's name.
    ident: Ident,
    /// The struct's visibility, given to the items made beside it (its
    /// CTE's columns, the trait that refuses its nesting).
    vis: Visibility,
    /// The struct's doc comment: its schema's description.
    doc: Option<String>,
    /// `of = Model`: the model whose queries it reads; `None` for
    /// `#[row(cte)]`, a row without a model.
    model: Option<Path>,
    fields: Vec<Field>,
}

impl RowDef {
    /// The fields sent (all but `hidden`): the schema's `required`, the
    /// serialized map's size.
    fn sent(&self) -> impl Iterator<Item = &Field> {
        self.fields.iter().filter(|f| !f.hidden)
    }
}

/// Where a field's value comes from.
enum Source {
    /// No attribute: the model's column of the field's name.
    Column,
    /// `from = region.name`: a path from the model.
    From(Vec<Ident>),
    /// `expr = …`: any expression of a known type, written from the
    /// model (`Station::departures().count()`) or as a closure on its path
    /// (`|s| s.departures().count()`).
    Expr(Box<Expr>),
    /// `skip`: computed in Rust, not read; its `Default` until the code
    /// sets it.
    Skip,
    /// `nested = region.parent`: another row of the model at the end of
    /// the path, read in the same query through its joins.
    Nested(Vec<Ident>),
}

/// One field of a row: what its `#[row(..)]` says.
struct Field {
    ident: Ident,
    ty: Type,
    source: Source,
    /// Where its source (`from`, `expr`) is written: what a row without a
    /// model refuses.
    source_span: Option<Span>,
    /// Where `nested` is written: what a row without a model refuses.
    nested_span: Option<Span>,
    /// Its name on the wire: `name = "…"`, or the field's.
    json: String,
    /// Where `name = "…"` is written.
    name_span: Option<Span>,
    /// `hidden`: read, but neither sent nor in the schema.
    hidden: bool,
    doc: Option<String>,
}
