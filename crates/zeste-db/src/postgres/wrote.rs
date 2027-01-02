//! The tables a future wrote ([`wrote`]), whatever `Db` it held: what the
//! tests' client compares with the `touches(..)` of an action.

use std::sync::{Arc, Mutex};

use crate::locks::Held as _;

tokio::task_local! {
    /// The tables written in the [`wrote`] the task runs in, if any.
    static SCOPE: Arc<Mutex<Vec<&'static str>>>;
}

/// Runs `future`, and returns its output with the tables its writes
/// changed meanwhile, each once: those kept (committed, or run outside a
/// transaction), as an [`Observe`](super::observe::Observe) is told of
/// them. SQL written by hand is told by [`Db::wrote`](super::Db::wrote); a
/// task `future` spawns is not followed.
pub async fn wrote<F: std::future::Future>(future: F) -> (F::Output, Vec<&'static str>) {
    let tables = Arc::<Mutex<Vec<&'static str>>>::default();
    let output = SCOPE.scope(tables.clone(), future).await;
    let tables = std::mem::take(&mut *tables.held());
    (output, tables)
}

/// Tells the scope this task runs in, if any, of a write that was kept.
pub(super) fn in_scope(written: &[&'static str]) {
    let _ = SCOPE.try_with(|tables| {
        let mut tables = tables.held();
        for table in written {
            if !tables.contains(table) {
                tables.push(table);
            }
        }
    });
}
