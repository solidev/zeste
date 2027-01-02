//! The plan's `[databases]`: the domains whose tables are in another
//! database of the application (an old application's, read beside the
//! default one). Their models say it (`database = "…"`), and their crate is
//! not given to `app()`, which would migrate it: `mounted = false` in its
//! manifest, which `doctor` reads. They get no API, no foreign tables and
//! no test that copies their rows; the test that reads them is in the
//! crate itself.

use std::collections::BTreeSet;

use zeste_db::inspect::Inspected;

use super::Plan;

/// The database of a model that says none.
pub(super) const DEFAULT: &str = "default";

impl Plan {
    /// The database of a domain: `default`, or that of `[databases]`.
    pub fn database_of(&self, domain: &str) -> &str {
        self.databases.get(domain).map_or(DEFAULT, String::as_str)
    }

    /// Whether a table is in the default database: the application
    /// migrates it, serves it, deletes from it.
    pub(super) fn is_default(&self, table: &str) -> bool {
        self.database_of(self.domain_of(table)) == DEFAULT
    }
}

/// What `[databases]` cannot say: a domain without a table, a name that is
/// none, a key from one database to another.
pub(super) fn check(plan: &Plan, inspected: &Inspected) -> Vec<String> {
    let mut errors = Vec::new();
    let domains: BTreeSet<&str> = plan.tables.keys().map(|t| plan.domain_of(t)).collect();
    for (domain, database) in &plan.databases {
        if !domains.contains(domain.as_str()) {
            errors.push(format!(
                "[databases] {domain}: not a domain of the plan's tables"
            ));
        }
        let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(c);
        if database.is_empty() || !database.chars().all(ok) {
            errors.push(format!(
                "[databases] {domain}: `{database}` is not a database's name (lower-case \
                 letters, digits, `_`, `-`)"
            ));
        }
    }
    for table in &inspected.state.tables {
        if !plan.tables.contains_key(&table.name) {
            continue;
        }
        let mine = plan.database_of(plan.domain_of(&table.name));
        for column in &table.columns {
            let Some(target) = column.references.as_ref().map(|r| &r.table) else {
                continue;
            };
            let theirs = plan.database_of(plan.domain_of(target));
            if plan.tables.contains_key(target) && theirs != mine {
                errors.push(format!(
                    "{}.{} points to {target}, in the database {theirs}, and its own is {mine}: \
                     a key does not go from a database to another",
                    table.name, column.name
                ));
            }
        }
    }
    errors
}

/// The variable that names a database's URL for the tests: as
/// `DATABASE_URL_LEGACY` is `migrate --to legacy`'s.
pub(super) fn source_variable(database: &str) -> String {
    match database {
        DEFAULT => "ZESTE_INSPECT_SOURCE".to_owned(),
        name => format!(
            "ZESTE_INSPECT_SOURCE_{}",
            name.to_uppercase().replace('-', "_")
        ),
    }
}
