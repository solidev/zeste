//! The recursive queries a walk is made of: `walk_up`, the CTE of a walk
//! up from its starts, and `start_levels`, the level of each start, for a
//! walk bounded by absolute levels. `Walk` (in `tree.rs`) holds what both
//! walks share.

use super::rows::StartLevel;
use super::{Ascent, key, not_seen, parent, plus_one, seen_first, seen_next, zero};
use crate::expr::Cond;
use crate::key::Keyed;
use crate::query::{Cte, CteRef, Query};

/// The walk up from the rows `start` matches: `(start, key, parent,
/// height, seen)`, at most `max_steps` levels.
pub(super) fn walk_up<M: Keyed>(
    name: &str,
    parent_column: &'static str,
    start: Cond,
    max_steps: Option<i64>,
) -> Cte<Ascent<M>> {
    Cte::recursive_rows(
        name,
        Query::<M>::all()
            .filter(start)
            .select((
                key::<M>(),
                key::<M>(),
                parent::<M>(parent_column),
                zero(),
                seen_first::<M>(),
            ))
            .into(),
        |up: &CteRef<Ascent<M>>| {
            let c = up.c();
            let mut step = Query::<M>::all()
                .join_cte(up, key::<M>().eq(c.parent()))
                .filter(not_seen::<M>(c.seen()));
            if let Some(n) = max_steps {
                step = step.filter(c.height().lt(n));
            }
            step.select((
                c.start(),
                key::<M>(),
                parent::<M>(parent_column),
                plus_one(c.height()),
                seen_next::<M>(c.seen()),
            ))
            .into()
        },
    )
}

/// The level of each starting row, the root of its tree at 0: a walk up
/// from them to their root, then `(start, level)`. A row with no root
/// above it (a cycle in the data) has none, and is left out of a walk that
/// needs levels. Both CTEs, to declare in this order.
pub(super) fn start_levels<M: Keyed>(
    name: &str,
    parent_column: &'static str,
    start: Cond,
) -> (Cte, Cte<StartLevel<M>>) {
    let up = walk_up::<M>(&format!("{name}_up"), parent_column, start, None);
    let c = up.c();
    let levels = Cte::plain_rows(
        &format!("{name}_level"),
        up.r()
            .query()
            .filter(c.parent().is_null())
            .columns((c.start(), c.height())),
    );
    (up.untyped(), levels)
}
