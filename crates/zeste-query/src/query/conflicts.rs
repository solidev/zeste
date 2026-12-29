//! [`Conflicts`]: what a bulk insert does with a row that breaks a
//! unique, Django's `bulk_create(ignore_conflicts=…, update_conflicts=…)`.

use std::marker::PhantomData;

use super::Target;
use crate::object::{ColumnOf, Match, Object};

/// What `db.bulk_create_with(&rows, …)` does with a row that breaks a
/// unique: `Conflicts::ignore()` (any unique, the row not inserted), or
/// `Conflicts::update(unique, &[columns])` (the row there written).
pub struct Conflicts<M: Object> {
    kind: Kind<M>,
    _m: PhantomData<fn() -> M>,
}

enum Kind<M: Object> {
    Fail,
    Ignore,
    Update(Target, Vec<M::Column>),
}

impl<M: Object> Conflicts<M> {
    /// The statement fails, and nothing is written: `bulk_create`'s.
    pub fn fail() -> Self {
        Conflicts {
            kind: Kind::Fail,
            _m: PhantomData,
        }
    }

    /// A row that breaks any unique is not inserted (`ON CONFLICT DO
    /// NOTHING`), and not answered: Django's `ignore_conflicts=True`.
    pub fn ignore() -> Self {
        Conflicts {
            kind: Kind::Ignore,
            _m: PhantomData,
        }
    }

    /// A row that meets another on `target` writes these columns of it
    /// (and the behaviours' own, `updated`): Django's
    /// `update_conflicts=True, unique_fields=…, update_fields=…`. The
    /// target is one of the model's uniques: many rows have no Django
    /// algorithm to fall back to, as an upsert by columns has. It is the
    /// model's own enum (not any `Unique<M>`): the model may not be known
    /// yet where the conflicts are written, and a wrong target is then
    /// told the enum it must be, `expected CommuneUnique`.
    pub fn update<C: ColumnOf<M>>(target: M::Unique, columns: &[C]) -> Self {
        let target = match Match::unique::<M>(target) {
            Match::Unique {
                columns, condition, ..
            } => Target {
                columns: columns.to_vec(),
                condition,
            },
            Match::Columns(columns) => Target {
                columns,
                condition: None,
            },
        };
        Conflicts {
            kind: Kind::Update(target, columns.iter().map(|c| c.column()).collect()),
            _m: PhantomData,
        }
    }

    /// Rows that break a unique are ignored.
    #[doc(hidden)]
    pub fn ignores(&self) -> bool {
        matches!(self.kind, Kind::Ignore)
    }

    /// The target and the columns of an update.
    #[doc(hidden)]
    pub fn update_target(&self) -> Option<(&Target, &[M::Column])> {
        match &self.kind {
            Kind::Update(target, columns) => Some((target, columns)),
            _ => None,
        }
    }
}
