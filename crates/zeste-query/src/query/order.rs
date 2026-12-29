//! The orders of a query read for one row: `first` (the query's order,
//! else the key), `last` (that order reversed), `latest` and `earliest`
//! (an order of their own, by [`OrderKeys`]).
//!
//! Django's: `first()` and `last()` order by the key when the queryset
//! has no order, `latest(..)` and `earliest(..)` replace it.

use super::Query;
use crate::expr::{Expr, PathRef};
use crate::meta::Model;
use crate::path::{NotNull, Null, OrderItem, Path};

/// The values `latest` and `earliest` order by: a path of the model, or a
/// tuple of them (`|t| (t.dateend(), t.id())`), each of one value per
/// row.
#[diagnostic::on_unimplemented(
    message = "`latest` and `earliest` order by paths of one value per row: `{Self}` is not one",
    label = "a column of the model, or of a model reached through relations to one",
    note = "a path through a relation to many has several values per row: order by an aggregate with `order_by` and `first`"
)]
pub trait OrderKeys {
    /// The terms, each ascending, with whether its value may be null.
    fn keys(self) -> Vec<(Expr, bool)>;
}

impl<T> OrderKeys for Path<T, NotNull> {
    fn keys(self) -> Vec<(Expr, bool)> {
        vec![(Expr::Col(self.into_path_ref()), false)]
    }
}

impl<T> OrderKeys for Path<T, Null> {
    fn keys(self) -> Vec<(Expr, bool)> {
        vec![(Expr::Col(self.into_path_ref()), true)]
    }
}

macro_rules! tuple_keys {
    ($($name:ident),+) => {
        impl<$($name: OrderKeys),+> OrderKeys for ($($name,)+) {
            #[allow(non_snake_case)]
            fn keys(self) -> Vec<(Expr, bool)> {
                let ($($name,)+) = self;
                let mut keys = Vec::new();
                $(keys.extend($name.keys());)+
                keys
            }
        }
    };
}

tuple_keys!(A);
tuple_keys!(A, B);
tuple_keys!(A, B, C);
tuple_keys!(A, B, C, D);

impl<M: Model, Out> Query<M, Out> {
    /// The model's key, ascending: the order of a query that has none.
    pub(super) fn by_key() -> OrderItem {
        let key = PathRef {
            root: M::TABLE,
            hops: Vec::new(),
            col: M::PK,
        };
        OrderItem::new(Expr::Col(key), false, false)
    }

    /// The query as `first` reads it: its own order, else by the key;
    /// one row.
    #[doc(hidden)]
    pub fn for_first(self) -> Self {
        let query = match self.select.order.is_empty() {
            true => self.order_by([Self::by_key()]),
            false => self,
        };
        query.limit(1)
    }

    /// The query as `last` reads it: its order reversed (each term the
    /// other way, an explicit `NULLS FIRST` or `LAST` too), else by the
    /// key descending; one row.
    #[doc(hidden)]
    pub fn for_last(self) -> Self {
        let order: Vec<OrderItem> = match self.select.order.is_empty() {
            true => vec![Self::by_key().reversed()],
            false => self
                .select
                .order
                .iter()
                .cloned()
                .map(OrderItem::reversed)
                .collect(),
        };
        self.reorder(order).limit(1)
    }

    /// The query as `latest` (`desc`) or `earliest` reads it: ordered by
    /// `keys` alone, a nullable one's nulls last both ways (a row without
    /// a date is neither the latest nor the earliest); one row.
    #[doc(hidden)]
    pub fn for_extreme(self, keys: impl OrderKeys, desc: bool) -> Self {
        let order: Vec<OrderItem> = keys
            .keys()
            .into_iter()
            .map(|(expr, nullable)| {
                let mut item = OrderItem::new(expr, desc, nullable);
                if nullable && desc {
                    item.nulls_first = Some(false);
                }
                item
            })
            .collect();
        self.reorder(order).limit(1)
    }
}

#[cfg(test)]
mod tests;
