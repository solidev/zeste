//! What an insert does when its row would break a unique (`ON CONFLICT`):
//! nothing, or an update of some columns. What the upserts and the bulk
//! writes of zeste-db write; not an API of its own (Django's names are on
//! `Db`: `get_or_create`, `update_or_create`, `bulk_create_with`).

use crate::expr::{Expr, PathRef};
use crate::meta::Model;
use crate::object::Match;
use crate::query::Update;

/// The unique an `ON CONFLICT` names: its columns, and the condition of
/// a partial unique index, which PostgreSQL needs to infer it.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The columns, in order.
    pub columns: Vec<&'static str>,
    /// `WHERE …` of a partial unique index.
    pub condition: Option<&'static str>,
}

impl Target {
    /// The target of a match by a unique; `None` for columns, which no
    /// `ON CONFLICT` can name.
    pub fn of(matched: &Match) -> Option<Target> {
        match matched {
            Match::Unique {
                columns, condition, ..
            } => Some(Target {
                columns: columns.to_vec(),
                condition: *condition,
            }),
            Match::Columns(_) => None,
        }
    }
}

/// A column an `ON CONFLICT DO UPDATE` sets: to a value, or to the value
/// the row inserted would have had (`EXCLUDED.column`).
#[doc(hidden)]
#[derive(Debug, Clone)]
pub enum Set {
    /// `column = <value>`.
    To(PathRef, Expr),
    /// `column = EXCLUDED.column`.
    Excluded(&'static str),
}

/// `ON CONFLICT …`.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub enum OnConflict {
    /// `ON CONFLICT [(target)] DO NOTHING`: no target is any unique.
    Nothing(Option<Target>),
    /// `ON CONFLICT (target) DO UPDATE SET …`.
    Update(Target, Vec<Set>),
}

impl OnConflict {
    /// `DO UPDATE SET` what `update` sets (literals, behaviours' included).
    pub fn update<M: Model>(target: Target, update: Update<M>) -> OnConflict {
        let sets = update.into_sets().into_iter();
        OnConflict::Update(target, sets.map(|(c, e)| Set::To(c, e)).collect())
    }
}
