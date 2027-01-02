//! Common table expressions: [`Cte`], a query named to be read by another
//! (`WITH name AS (…)`), simple or recursive, and [`CteRef`], the handle a
//! query reads it by.
//!
//! A CTE's rows are typed by a row struct (`#[derive(Row)]`'s `CteRow`),
//! so that its columns are read as paths (`cte.c().name()`), checked when
//! the code compiles.

use std::marker::PhantomData;

use super::{Query, Readable, Select, Selected, Source};
use crate::expr::Expr;
use crate::path::{SelectItem, SelectList, Typed, Untyped};
use crate::row::CteRow;

#[derive(Debug, Clone)]
pub(crate) enum CteBody {
    Plain(Box<Select>),
    Recursive {
        base: Box<Select>,
        step: Box<Select>,
    },
}

/// A named query, readable several times.
///
/// `R` describes its columns: [`Untyped`] (the default, `Cte`) for a CTE
/// whose columns are named by text ([`Cte::new`]), a `#[derive(Row)]`
/// struct for one whose columns are its fields ([`Cte::of`]): read with
/// [`Cte::c`], typed and checked when the code compiles.
pub struct Cte<R = Untyped> {
    pub(crate) name: String,
    pub(crate) columns: Vec<String>,
    pub(crate) body: CteBody,
    _r: PhantomData<fn() -> R>,
}

// By hand: `derive` would require `R: Clone` and `R: Debug`.
impl<R> Clone for Cte<R> {
    fn clone(&self) -> Self {
        Cte {
            name: self.name.clone(),
            columns: self.columns.clone(),
            body: self.body.clone(),
            _r: PhantomData,
        }
    }
}

impl<R> std::fmt::Debug for Cte<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cte")
            .field("name", &self.name)
            .field("columns", &self.columns)
            .field("body", &self.body)
            .finish()
    }
}

/// A CTE whose columns are named by text, read with `col::<T>("name")`:
/// [`Untyped`], a [`Cte::new`]'s, only. A CTE whose columns are a row's
/// (`Cte::of`, a tree walk's `Cte<Descent<M>>`) is read with `c()`: its
/// columns by text would be checked by nobody, and a column renamed would
/// still compile and fail at its first run.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "the columns of a `Cte<{Self}>` are typed: read them with `c()`, not named by text",
    label = "`col` and `select` name a column by text, for a CTE built with `Cte::new` only",
    note = "`cte.c().key()` reads a column checked when the code compiles; `cte.values(|c| c.key())` selects it, for `in_sub`"
)]
pub trait TextColumns {}

impl TextColumns for Untyped {}

/// The name of a CTE, to read it or join to it.
pub struct CteRef<R = Untyped> {
    pub(super) name: String,
    /// The name this read of the CTE goes by, when it is not the CTE's own.
    alias: Option<String>,
    _r: PhantomData<fn() -> R>,
}

impl<R> Clone for CteRef<R> {
    fn clone(&self) -> Self {
        CteRef {
            name: self.name.clone(),
            alias: self.alias.clone(),
            _r: PhantomData,
        }
    }
}

impl<R> std::fmt::Debug for CteRef<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CteRef")
            .field("name", &self.name)
            .field("alias", &self.alias)
            .finish()
    }
}

impl<R> CteRef<R> {
    pub(crate) fn named(name: &str) -> Self {
        CteRef {
            name: name.to_owned(),
            alias: None,
            _r: PhantomData,
        }
    }

    /// The name its columns are read under: the alias, or the CTE's own.
    pub(super) fn read_as(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }

    /// A second, independent read of the same CTE, under another name: what
    /// a self-comparison needs.
    pub fn alias(&self, alias: &str) -> CteRef<R> {
        CteRef {
            name: self.name.clone(),
            alias: Some(alias.to_owned()),
            _r: PhantomData,
        }
    }

    /// A column of this read of the CTE, named by text, its type claimed:
    /// **not checked** before the query runs (a name misspelt is
    /// PostgreSQL's error, a type or a null claimed wrongly the reading's).
    /// Only on a CTE whose columns are named by text ([`Cte::new`]): a CTE
    /// of a row, or a tree walk, has its columns checked, [`CteRef::c`],
    /// and naming them by text is refused when the code compiles.
    ///
    /// Its name is absolute: it means the same thing in a sub-query, which
    /// is how two reads are correlated.
    pub fn col<T>(&self, col: &str) -> Typed<T>
    where
        R: TextColumns,
    {
        Typed::new(Expr::Alias {
            alias: self.read_as().to_owned(),
            col: col.to_owned(),
        })
    }

    /// A query on the CTE: add `filter`s and choose `columns`.
    pub fn query(&self) -> Select {
        let source = Source::Cte {
            name: self.name.clone(),
            alias: self.alias.clone(),
        };
        Select::from_source(source, &[])
    }

    /// `SELECT <col> FROM <cte>`, the column named by text (not checked).
    /// Only on a CTE whose columns are named by text: a typed one has
    /// [`CteRef::values`].
    pub fn select(&self, col: &str) -> Select
    where
        R: TextColumns,
    {
        self.query().columns(self.col::<()>(col))
    }
}

impl<R: CteRow> CteRef<R> {
    /// The columns of this read of the CTE, typed by the row's fields:
    /// `busy.c().station()`.
    pub fn c(&self) -> R::Columns {
        R::columns_of(self.read_as())
    }

    /// `SELECT … FROM <cte>`, the columns chosen from the row's:
    /// `busy.values(|c| c.station())`, for `in_sub`.
    pub fn values<L: SelectList>(&self, columns: impl FnOnce(R::Columns) -> L) -> Selected<L::Out> {
        Selected::new(self.query().columns(columns(self.c())))
    }
}

impl Cte {
    /// A CTE whose columns are named by text: `cte.col::<T>("name")` reads
    /// one, unchecked. [`Cte::of`] names them by a row's fields.
    pub fn new(name: &str, columns: &[&str], body: impl Into<Select>) -> Cte {
        Cte {
            name: name.to_owned(),
            columns: columns.iter().map(|c| (*c).to_owned()).collect(),
            body: CteBody::Plain(Box::new(body.into())),
            _r: PhantomData,
        }
    }

    /// `WITH RECURSIVE name(columns) AS (base UNION ALL step)`. `step` receives
    /// the reference to the CTE to join to it.
    pub fn recursive<S: Into<Select>>(
        name: &str,
        columns: &[&str],
        base: impl Into<Select>,
        step: impl FnOnce(&CteRef) -> S,
    ) -> Cte {
        let r = CteRef::named(name);
        Cte {
            name: name.to_owned(),
            columns: columns.iter().map(|c| (*c).to_owned()).collect(),
            body: CteBody::Recursive {
                base: Box::new(base.into()),
                step: Box::new(step(&r).into()),
            },
            _r: PhantomData,
        }
    }
}

impl<R> Cte<R> {
    /// The handle a query reads the CTE by (`FROM name`, `join_cte`).
    pub fn r(&self) -> CteRef<R> {
        CteRef::named(&self.name)
    }

    /// A column named by text, its type claimed: not checked (see
    /// [`CteRef::col`]). Only on a CTE whose columns are named by text
    /// ([`Cte::new`]); a typed one has [`Cte::c`].
    pub fn col<T>(&self, col: &str) -> Typed<T>
    where
        R: TextColumns,
    {
        self.r().col(col)
    }

    /// `SELECT <col> FROM <cte>`, the column named by text (not checked).
    /// Only on a CTE whose columns are named by text; a typed one has
    /// [`Cte::values`].
    pub fn select(&self, col: &str) -> Select
    where
        R: TextColumns,
    {
        self.r().select(col)
    }

    /// The same CTE, as a query's `WITH` holds it.
    pub(crate) fn untyped(&self) -> Cte {
        Cte {
            name: self.name.clone(),
            columns: self.columns.clone(),
            body: self.body.clone(),
            _r: PhantomData,
        }
    }
}

impl<R: CteRow> Cte<R> {
    /// A CTE whose columns are a row's fields: `query` selects a
    /// `#[derive(Row)]` struct's columns, and the CTE's are named after its
    /// fields, read with [`Cte::c`].
    pub fn of<M>(name: &str, query: Query<M, R>) -> Cte<R> {
        Cte {
            name: name.to_owned(),
            columns: R::NAMES.iter().map(|c| (*c).to_owned()).collect(),
            body: CteBody::Plain(Box::new(query.select)),
            _r: PhantomData,
        }
    }

    /// `WITH RECURSIVE`, its columns a row's: `base` and the query `step`
    /// returns select the row's columns; `step` receives the CTE, to join
    /// to it and read its columns ([`CteRef::c`]).
    pub fn recursive_of<M, N>(
        name: &str,
        base: Query<M, R>,
        step: impl FnOnce(&CteRef<R>) -> Query<N, R>,
    ) -> Cte<R> {
        let r = CteRef::named(name);
        Cte {
            name: name.to_owned(),
            columns: R::NAMES.iter().map(|c| (*c).to_owned()).collect(),
            body: CteBody::Recursive {
                base: Box::new(base.select),
                step: Box::new(step(&r).select),
            },
            _r: PhantomData,
        }
    }

    /// Its columns, typed by the row's fields: `busy.c().station()`.
    pub fn c(&self) -> R::Columns {
        self.r().c()
    }

    /// A CTE of a row whose body zeste writes (the tree walks'): the body
    /// selects the row's columns, in order.
    pub(crate) fn plain_rows(name: &str, body: impl Into<Select>) -> Cte<R> {
        Cte {
            name: name.to_owned(),
            columns: R::NAMES.iter().map(|c| (*c).to_owned()).collect(),
            body: CteBody::Plain(Box::new(body.into())),
            _r: PhantomData,
        }
    }

    /// The same, recursive.
    pub(crate) fn recursive_rows(
        name: &str,
        base: Select,
        step: impl FnOnce(&CteRef<R>) -> Select,
    ) -> Cte<R> {
        let r = CteRef::named(name);
        Cte {
            name: name.to_owned(),
            columns: R::NAMES.iter().map(|c| (*c).to_owned()).collect(),
            body: CteBody::Recursive {
                base: Box::new(base),
                step: Box::new(step(&r)),
            },
            _r: PhantomData,
        }
    }

    /// `SELECT … FROM <cte>`, the columns chosen from the row's:
    /// `busy.values(|c| c.station())`, for `in_sub`.
    pub fn values<L: SelectList>(&self, columns: impl FnOnce(R::Columns) -> L) -> Selected<L::Out> {
        self.r().values(columns)
    }

    /// Its rows, read as the row: `db.rows(&cte.rows())` is a `Vec<R>`.
    pub fn rows(&self) -> CteRows<R> {
        let r = self.r();
        let mut select = r.query().with(self);
        select.columns = R::READ
            .iter()
            .map(|col| SelectItem {
                expr: Expr::Alias {
                    alias: self.name.clone(),
                    col: (*col).to_owned(),
                },
                alias: None,
            })
            .collect();
        CteRows {
            select,
            _r: PhantomData,
        }
    }
}

/// Rows read from a CTE, as `R`: what [`Cte::rows`] gives, and a tree
/// walk's `with_start()`. `db.rows(&rows)` is a `Vec<R>`, nothing written.
/// It holds the `WITH`.
pub struct CteRows<R> {
    select: Select,
    _r: PhantomData<fn() -> R>,
}

impl<R> CteRows<R> {
    pub(crate) fn new(select: Select) -> Self {
        CteRows {
            select,
            _r: PhantomData,
        }
    }
}

impl<R> Clone for CteRows<R> {
    fn clone(&self) -> Self {
        CteRows {
            select: self.select.clone(),
            _r: PhantomData,
        }
    }
}

impl<R> std::fmt::Debug for CteRows<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.select.fmt(f)
    }
}

impl<R> std::ops::Deref for CteRows<R> {
    type Target = Select;
    fn deref(&self) -> &Select {
        &self.select
    }
}

impl<R> From<CteRows<R>> for Select {
    fn from(rows: CteRows<R>) -> Select {
        rows.select
    }
}

impl<R> Readable<R> for CteRows<R> {
    type Shape = super::also::Whole;
    fn as_select(&self) -> &Select {
        &self.select
    }
}
