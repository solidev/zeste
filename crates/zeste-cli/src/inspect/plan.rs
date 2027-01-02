//! The plan's behaviour: what the tool proposes for a database
//! (`Plan::propose`), the domain of a table; the plan as text and read back
//! (`plan/text.rs`), and made again for the database as it is now
//! (`plan/update.rs`).
//!
//! `Plan` and `TablePlan` are in `inspect.rs`: every step reads them.

use std::collections::BTreeSet;

use zeste_db::inspect::Inspected;
use zeste_db::migrations::TableState;

use super::api::ApiPlan;
use super::names::{camel, default_domain, prefix};
use super::types::{cannot, link_of};
use super::{Plan, TablePlan};

mod text;
mod update;

impl Plan {
    /// What the tool proposes for a database: a model per table that can
    /// be one (the others in `[skip]`, with why), the link tables'
    /// relations, each object and extension with the domains that need it,
    /// and the API.
    pub fn propose(inspected: &Inspected) -> Plan {
        let mut plan = Plan::default();
        plan.model_tables(inspected);
        plan.link_tables(inspected);
        let domains: BTreeSet<String> = plan
            .tables
            .keys()
            .map(|t| plan.domain_of(t).to_owned())
            .collect();
        let first = domains.iter().next().cloned().unwrap_or_default();
        plan.place_objects(inspected, &domains, &first);
        plan.place_extensions(inspected, &first);
        plan.api = Some(ApiPlan::propose(&plan, inspected));
        plan
    }

    /// A model per table, its domain that of its prefix; what cannot be
    /// modelled, and what the database leaves out, in `[skip]`.
    fn model_tables(&mut self, inspected: &Inspected) {
        for (table, why) in &inspected.left_out {
            self.skip.insert(table.clone(), why.clone());
        }
        for table in &inspected.state.tables {
            if let Some(why) = cannot(inspected, table) {
                self.skip.insert(table.name.clone(), why);
                continue;
            }
            let (prefix, rest) = prefix(&table.name);
            self.domains
                .entry(prefix.to_owned())
                .or_insert_with(|| default_domain(prefix));
            self.tables.insert(
                table.name.clone(),
                TablePlan {
                    model: camel(rest),
                    domain: None,
                    m2m: None,
                },
            );
        }
    }

    /// Link tables: the relation, on the model of the first key, when both
    /// ends are modelled in the link's domain.
    fn link_tables(&mut self, inspected: &Inspected) {
        for table in &inspected.state.tables {
            let Some((from, to)) = link_of(table) else {
                continue;
            };
            let (from_table, to_table) = (
                &from.references.as_ref().unwrap().table,
                &to.references.as_ref().unwrap().table,
            );
            let domain = self.domain_of(&table.name);
            let same = [from_table, to_table]
                .iter()
                .all(|t| self.tables.contains_key(*t) && self.domain_of(t) == domain);
            if !same || !self.tables.contains_key(&table.name) {
                continue;
            }
            let relation = table
                .name
                .strip_prefix(&format!("{from_table}_"))
                .unwrap_or(prefix(&table.name).1)
                .to_owned();
            let owner = self.tables[from_table].model.clone();
            self.tables.get_mut(&table.name).unwrap().m2m = Some(format!("{owner}.{relation}"));
        }
    }

    /// Each object goes with the first domain that uses it, or that of its
    /// prefix, or the first.
    fn place_objects(&mut self, inspected: &Inspected, domains: &BTreeSet<String>, first: &str) {
        let state = &inspected.state;
        let names = state.objects.iter().map(|o| &o.name);
        for name in names.chain(state.enums.iter().map(|e| &e.name)) {
            let word = name.split('(').next().unwrap_or(name);
            let user = inspected
                .state
                .tables
                .iter()
                .filter(|t| self.tables.contains_key(&t.name))
                .find(|t| mentions(t, word))
                .map(|t| self.domain_of(&t.name).to_owned());
            let by_prefix = self
                .domains
                .get(prefix(name).0)
                .filter(|d| domains.contains(*d))
                .cloned();
            self.objects.insert(
                name.clone(),
                user.or(by_prefix).unwrap_or_else(|| first.to_owned()),
            );
        }
    }

    /// Each extension with the domains that use it (by a table, or by an
    /// object they create), or the first.
    fn place_extensions(&mut self, inspected: &Inspected, first: &str) {
        for extension in &inspected.state.extensions {
            let users: BTreeSet<String> = inspected
                .state
                .tables
                .iter()
                .filter(|t| self.tables.contains_key(&t.name))
                .filter(|t| uses_extension(t, extension))
                .map(|t| self.domain_of(&t.name).to_owned())
                .chain(
                    inspected
                        .state
                        .objects
                        .iter()
                        .filter(|o| uses_word(&o.sql, extension_word(extension)))
                        .filter_map(|o| self.objects.get(&o.name).cloned()),
                )
                .collect();
            let users = match users.is_empty() {
                true => vec![first.to_owned()],
                false => users.into_iter().collect(),
            };
            self.extensions.insert(extension.clone(), users);
        }
    }

    /// The domain of a planned table.
    pub fn domain_of<'a>(&'a self, table: &'a str) -> &'a str {
        if let Some(domain) = self.tables.get(table).and_then(|t| t.domain.as_deref()) {
            return domain;
        }
        let prefix = prefix(table).0;
        self.domains.get(prefix).map_or(prefix, String::as_str)
    }
}

/// The comments above the plan file's sections, written by a proposal and
/// by an update that adds a section.
const DOMAINS_COMMENT: &str = "# A domain per prefix of the tables' names: change a name, or give two\n\
     # prefixes the same domain.\n";

const DATABASES_COMMENT: &str = "\n# The domains whose tables are in another database than the application's\n\
     # default one: domain = \"its name\". Only read: never migrated, no API.\n";

const EXTENSIONS_COMMENT: &str = "\n# The extensions the tables need, with the domains whose first migration\n\
     # creates them.\n";

const OBJECTS_COMMENT: &str = "\n# Types, functions and configurations the tables need, with the domain that\n\
     # creates them.\n";

const TABLES_COMMENT: &str = "\n# Every table modelled, in its domain: table = \"Struct\", or\n\
     # { model = \"Struct\", domain = \"…\", m2m = \"Model.relation\" } (m2m: a link table,\n\
     # the relation it carries on the model of its first key).\n";

const SKIP_COMMENT: &str = "\n# Left out, with why: nothing is written for them, and a key to one of them\n\
     # is a key to a table no model describes.\n";

/// Whether a table names `word`: as a column's type, in a default, a
/// generated column, an index or a check.
fn mentions(table: &TableState, word: &str) -> bool {
    table.columns.iter().any(|c| {
        c.sql_type.strip_suffix("[]").unwrap_or(&c.sql_type) == word
            || c.default.as_deref().is_some_and(|d| uses_word(d, word))
            || c.generated.as_deref().is_some_and(|d| uses_word(d, word))
    }) || table
        .indexes
        .iter()
        .any(|i| i.sql.as_deref().is_some_and(|s| uses_word(s, word)))
        || table.checks.iter().any(|c| uses_word(&c.sql, word))
}

/// `word` in `text`, as a whole word.
fn uses_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        !part(before) && !part(after)
    })
}

/// The word that shows an extension is used.
fn extension_word(extension: &str) -> &str {
    match extension {
        "pg_trgm" => "gin_trgm_ops",
        "vector" => "vector",
        other => other,
    }
}

/// Whether a table needs `extension`: a column of its types (PostGIS's,
/// pgvector's, hstore), or its word in the table's SQL.
fn uses_extension(table: &TableState, extension: &str) -> bool {
    let types: &[&str] = match extension {
        "postgis" => &["geography", "geometry"],
        "vector" => &["vector", "halfvec"],
        "hstore" => &["hstore"],
        _ => &[],
    };
    let typed = table.columns.iter().any(|c| {
        types
            .iter()
            .any(|t| c.sql_type == *t || c.sql_type.starts_with(&format!("{t}(")))
    });
    typed
        || mentions(table, extension_word(extension))
        || (extension == "pg_trgm" && mentions(table, "gist_trgm_ops"))
}
