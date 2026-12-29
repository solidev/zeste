//! Copies rows of every table, through its model, from the database the
//! models were written from into a schema migrated from nothing, and reads
//! them back: that each value as stored is written back the same. Written
//! by `zeste inspect`; runs when ZESTE_INSPECT_SOURCE (only read) and
//! ZESTE_INSPECT_REBUILD (a server where a schema `zeste_inspect_copy` is made
//! and dropped, with the source's extensions) are set.
//!
//! The keys are not checked while copying (`session_replication_role`),
//! since a table's rows are copied before those they point to: the
//! connection to the rebuilt schema needs that right (a superuser).

// Every value is cloned, whatever its type, so that one line is written
// for every column.
#![allow(clippy::clone_on_copy)]

use zeste::prelude::*;

const SCHEMA: &str = "zeste_inspect_copy";

async fn copy<M, F>(from: &Db, to: &Db, insert: F, failures: &mut Vec<String>) -> usize
where
    M: Model + FromRow + zeste::Unscoped + std::fmt::Debug,
    F: Fn(&M) -> Insert<M>,
{
    let rows = match from.all(&Query::<M>::new().limit(200)).await {
        Ok(rows) => rows,
        Err(error) => {
            failures.push(format!("{}: read: {error}", M::TABLE));
            return 0;
        }
    };
    for row in &rows {
        if let Err(error) = to.insert(&insert(row)).await {
            failures.push(format!("{}: written: {error}", M::TABLE));
            return 0;
        }
    }
    let back = match to.all(&Query::<M>::new()).await {
        Ok(back) => back,
        Err(error) => {
            failures.push(format!("{}: read back: {error}", M::TABLE));
            return 0;
        }
    };
    let shown = |rows: &[M]| {
        let mut out: Vec<String> = rows.iter().map(|r| format!("{r:?}")).collect();
        out.sort();
        out
    };
    if shown(&rows) != shown(&back) {
        failures.push(format!("{}: not read back the same", M::TABLE));
    }
    rows.len()
}

#[tokio::test(flavor = "multi_thread")]
async fn every_table_is_written_back() {
    let (Ok(source), Ok(rebuild)) = (
        std::env::var("ZESTE_INSPECT_SOURCE"),
        std::env::var("ZESTE_INSPECT_REBUILD"),
    ) else {
        return;
    };
    let fresh = Db::connect_fresh_schema(&rebuild, SCHEMA).await.expect("a schema");
    zeste::migrations::migrate(&fresh, app::app().migrations(), false)
        .await
        .expect("the migrations");
    let separator = if rebuild.contains('?') { '&' } else { '?' };
    let to = Db::connect(&format!(
        "{rebuild}{separator}options=-csearch_path%3D{SCHEMA},public%20-csession_replication_role%3Dreplica"
    ))
    .expect("the rebuilt schema");
    let from = Db::connect(&source).expect("the source");
    let mut failures = Vec::new();
    let mut rows = 0;
