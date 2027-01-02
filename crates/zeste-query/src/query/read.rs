//! What a query becomes to be read: its count, its rows by key
//! (`keyed`), only some of its columns (`only`), and the rows of a
//! relation reached through it (`through`).

use super::{ExplicitJoin, Query, Select, Source};
use crate::error::Error;
use crate::expr::{Cond, Expr, Op, PathRef};
use crate::meta::{Hop, HopKind, Model};
use crate::path::{SelectItem, Typed};

impl<M: Model, Out> Query<M, Out> {
    /// `SELECT COUNT(*)` with the same filters, without ordering or
    /// pagination. For a grouped query: how many groups it has.
    pub fn count(&self) -> Select {
        let count = SelectItem {
            expr: Expr::Func("COUNT", vec![Expr::Raw("*")]),
            alias: None,
        };
        let mut select = self.select.clone();
        select.order.clear();
        select.limit = None;
        select.offset = None;
        select.extras.clear();
        if select.group_by.is_empty() {
            select.columns = vec![count];
            return select;
        }
        // Counting the rows of a grouped query would count inside each
        // group: the groups are counted from outside.
        select.columns = vec![SelectItem {
            expr: Expr::Raw("1"),
            alias: None,
        }];
        let source = Source::Derived {
            select: Box::new(select),
            alias: "counted".to_owned(),
        };
        let mut outer = Select::from_source(source, &[]);
        outer.columns = vec![count];
        outer
    }

    /// One column of the model as it is read: through its own reading
    /// when it has one, under its own name.
    pub(super) fn read(col: &'static str) -> SelectItem {
        let stored = Expr::Col(PathRef {
            root: M::TABLE,
            hops: Vec::new(),
            col,
        });
        match M::COLUMN_READS.iter().find(|(name, _)| *name == col) {
            Some((_, template)) => SelectItem {
                expr: Expr::Wrapped(template, Box::new(stored)),
                alias: Some(col.to_owned()),
            },
            None => SelectItem {
                expr: stored,
                alias: None,
            },
        }
    }

    /// The model columns preceded by a `key` column: the form read by the
    /// batch loaders, which group rows by that key.
    pub fn keyed(self, key: impl Into<SelectItem>) -> Select {
        let mut select = self.select;
        let mut columns = vec![key.into()];
        columns.extend(M::COLUMNS.iter().map(|col| Self::read(col)));
        select.columns = columns;
        select
    }

    /// The same query reading only these columns of the model, in this
    /// order.
    pub fn only(&self, columns: &[&'static str]) -> Select {
        let mut select = self.select.clone();
        select.columns = columns.iter().map(|col| Self::read(col)).collect();
        select.extras.clear();
        select
    }

    /// [`Query::only`], and after these columns other values (a cursor's,
    /// read from the same rows).
    #[doc(hidden)]
    pub fn only_then(&self, columns: &[&'static str], then: Vec<SelectItem>) -> Select {
        let mut select = self.only(columns);
        select.columns.extend(then);
        select
    }

    /// Joins the link table of an m2m whose target is `M`. Returns the query
    /// and the link-table column that designates the origin: what is needed
    /// to batch-load the `M` linked to a set of origins.
    pub fn through<K>(mut self, hop: &'static Hop) -> Result<(Self, Typed<K>), Error> {
        let HopKind::M2m {
            through,
            through_from,
            through_to,
        } = hop.kind
        else {
            return Err(Error::Unsupported(format!(
                "`{}` is not a many-to-many relation",
                hop.name
            )));
        };
        if hop.to_table != M::TABLE {
            return Err(Error::RootMismatch {
                column: hop.name.to_owned(),
                path_root: hop.to_table,
                scope_root: M::TABLE.to_owned(),
            });
        }
        let alias = format!("{}_through", hop.name);
        let link = |col: &str| Expr::Alias {
            alias: alias.clone(),
            col: col.to_owned(),
        };
        let target_key = Expr::Col(PathRef {
            root: M::TABLE,
            hops: Vec::new(),
            col: hop.to_col,
        });
        self.select.joins.push(ExplicitJoin {
            table: through.to_owned(),
            alias: alias.clone(),
            on: Cond::Cmp(link(through_to), Op::Eq, target_key),
        });
        Ok((self, Typed::new(link(through_from))))
    }
}
