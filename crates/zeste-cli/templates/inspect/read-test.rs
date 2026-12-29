//! Reads rows of every table through its model, from the database the models
//! were written from: that each value as stored reads into its Rust type.
//! Written by `zeste inspect`; runs when ZESTE_INSPECT_SOURCE is set (a replica
//! will do: it only reads).

use zeste::prelude::*;

async fn read<M: Model + FromRow + zeste::Unscoped>(db: &Db, failures: &mut Vec<String>) -> usize {
    match db.all(&Query::<M>::new().limit(1000)).await {
        Ok(rows) => rows.len(),
        Err(error) => {
            failures.push(format!("{}: {error}", M::TABLE));
            0
        }
    }
}

#[tokio::test]
async fn every_table_reads() {
    let Ok(url) = std::env::var("ZESTE_INSPECT_SOURCE") else {
        return;
    };
    let db = Db::connect(&url).expect("database");
    let mut failures = Vec::new();
    let mut rows = 0;
