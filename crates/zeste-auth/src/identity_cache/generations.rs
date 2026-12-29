//! Where an identity's tables' generations are read: the cache plugin's
//! (shared by the processes through its store), or the process's own,
//! raised by an observer of its writes ([`Local`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use zeste::api::Generations;
use zeste::db::locks::Held as _;
use zeste::db::observe::Observe;

/// The generations of the process: a counter per table, raised when this
/// process commits a write to it. Other processes' writes are not seen:
/// the time to live bounds them.
#[derive(Default)]
pub(crate) struct Local(Mutex<HashMap<(String, String), u64>>);

impl Observe for Local {
    fn committed(&self, database: &str, tables: &[&'static str]) {
        let mut counters = self.0.held();
        for table in tables {
            *counters
                .entry((database.to_owned(), (*table).to_owned()))
                .or_default() += 1;
        }
    }
}

impl Local {
    fn read(&self, database: &str, tables: &[String]) -> Vec<String> {
        let counters = self.0.held();
        tables
            .iter()
            .map(|t| {
                let n = counters.get(&(database.to_owned(), t.clone()));
                n.copied().unwrap_or(0).to_string()
            })
            .collect()
    }
}

/// The generations an identity cache reads: the shared ones once the
/// application has them (the cache plugin), the process's otherwise.
#[derive(Default)]
pub(crate) struct Source {
    pub(crate) local: Arc<Local>,
    pub(crate) shared: OnceLock<Arc<dyn Generations>>,
}

impl Source {
    /// The generation of each of `tables`, in order.
    pub(crate) async fn read(&self, database: &str, tables: &[String]) -> Vec<String> {
        match self.shared.get() {
            Some(shared) => shared.read(database, tables).await,
            None => self.local.read(database, tables),
        }
    }
}
