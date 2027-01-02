//! `zeste inspect`: models from a database, in two steps.
//!
//! 1. `zeste inspect URL > inspect.toml` reads the catalogue and writes a
//!    plan: a domain per prefix, a struct per table, the tables left out.
//!    A person reads it and corrects it.
//! 2. `zeste inspect --apply inspect.toml` reads the database again, checks
//!    the plan against it, and writes the models crates.
//!
//! The plan holds decisions only: what the tables are made of is read
//! from the database when it is applied.
//!
//! This file holds the plan's types (`Plan`, `TablePlan`: every step reads
//! them), the reading of the database and the command's two steps (`run`,
//! `propose`). The rest, by step:
//!
//! - `names.rs`, `types.rs`: what a table's parts are called in Rust, and
//!   the Rust type of a column (whether a table can be modelled at all);
//! - `plan.rs`: the proposal; `plan/text.rs` the file and its reading,
//!   `plan/update.rs` `--update`; `api.rs` the plan's `[api]`;
//! - `databases.rs`: the domains of another database (`[databases]`);
//! - `check.rs`: what `--apply` refuses; `apply.rs`: the apply itself,
//!   writing with `model_source.rs` (a model), `lib_file.rs` (a domain's
//!   `lib.rs`), `written_tests.rs` (the tests of the rows), `foreign.rs`
//!   (the foreign tables), `rules.rs` (a rules file's deletion rules) and
//!   `api.rs` (the resources);
//! - `i18n.rs`: columns that look like one translated field, proposed;
//! - `json.rs`: `zeste inspect json TABLE.COLUMN`, a draft of a JSON
//!   column's type from its rows;
//! - `text.rs`: small helpers of the text written (TOML strings, `use`
//!   lines).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::process::ExitCode;

use zeste_db::inspect::Inspected;

use crate::project::Project;
use crate::{InspectArgs, Result};

mod api;
mod apply;
mod check;
mod databases;
mod enum_source;
mod foreign;
mod i18n;
mod json;
mod lib_file;
mod model_source;
mod names;
mod plan;
mod rules;
mod text;
mod types;
mod written_tests;

#[cfg(test)]
pub(crate) mod tests;

pub use api::ApiPlan;
pub use rules::Rules;

use apply::apply;

// --- the plan ------------------------------------------------------------

/// What a table becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TablePlan {
    /// The struct's name: `Family`.
    pub model: String,
    /// The domain, when it is not that of its prefix.
    pub domain: Option<String>,
    /// A link table: the relation it carries, `Model.relation`, declared
    /// on the model of its first key.
    pub m2m: Option<String>,
}

/// The decisions: what a person edits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// Prefix → domain.
    pub domains: BTreeMap<String, String>,
    /// Domain → the database its tables are in, by the name the
    /// application gives it: `[databases]`, those of another database than
    /// the default one.
    pub databases: BTreeMap<String, String>,
    /// Extension → the domains whose first migration creates it.
    pub extensions: BTreeMap<String, Vec<String>>,
    /// Object → the domain that creates it.
    pub objects: BTreeMap<String, String>,
    /// Table → what it becomes: the tables modelled.
    pub tables: BTreeMap<String, TablePlan>,
    /// Table → why it is left out.
    pub skip: BTreeMap<String, String>,
    /// The resources: none in a plan written before there were.
    pub api: Option<ApiPlan>,
    /// The deletion rules the database does not hold (`--rules`): not
    /// part of the file.
    pub rules: Rules,
}

// --- reading the database -------------------------------------------------

/// The database: the URL given, else `DATABASE_URL`, else the project's
/// `.env`.
fn database_url(args: &InspectArgs) -> Result<String> {
    if let Some(url) = &args.url {
        return Ok(url.clone());
    }
    if let Ok(url) = std::env::var("DATABASE_URL") {
        return Ok(url);
    }
    if let Ok(project) = Project::find()
        && let Some(url) = project.env()?.remove("DATABASE_URL")
    {
        return Ok(url);
    }
    Err("no database: give its URL, or set DATABASE_URL".into())
}

/// The database of `zeste inspect json`: DATABASE_URL, or the project's
/// `.env` (the first argument is `json`).
fn database_url_from_env(_schema: &str) -> Result<String> {
    if let Ok(url) = std::env::var("DATABASE_URL") {
        return Ok(url);
    }
    if let Ok(project) = Project::find()
        && let Some(url) = project.env()?.remove("DATABASE_URL")
    {
        return Ok(url);
    }
    Err("no database: set DATABASE_URL".into())
}

/// `postgres://user:secret@host:5432/db` → `db on host:5432`.
fn shown_url(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
    let rest = rest.split('?').next().unwrap_or(rest);
    match rest.split_once('/') {
        Some((host, db)) => format!("{db} on {host}"),
        None => rest.to_owned(),
    }
}

/// The catalogue of `schema`, read on a runtime of its own (the tool is
/// synchronous).
fn read(url: &str, schema: &str) -> Result<Inspected> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let db = zeste_db::Db::connect(url)?;
        Ok(db.inspect(schema).await?)
    })
}

// --- the command ----------------------------------------------------------

/// `zeste inspect`: the database read, then `--apply` the plan, or write
/// one (`propose`). The failure exit is a plan with tables that cannot be
/// modelled: someone has to say why they are left out.
pub fn run(args: &InspectArgs) -> Result<ExitCode> {
    match (args.url.as_deref(), &args.column) {
        (Some("json"), Some(column)) => return json::run(args, column),
        (_, Some(column)) => {
            return Err(format!(
                "`{column}`: a column is read by `zeste inspect json TABLE.COLUMN`"
            )
            .into());
        }
        _ => {}
    }
    let url = database_url(args)?;
    let inspected = read(&url, &args.schema)?;
    match &args.apply {
        Some(file) => apply(args, file, &inspected).map(|()| ExitCode::SUCCESS),
        None => propose(args, &url, &inspected),
    }
}

/// The plan, printed; or, with `--update FILE`, the plan of that file made
/// again for the database as it is now, the file edited in place and what
/// changed said.
fn propose(args: &InspectArgs, url: &str, inspected: &Inspected) -> Result<ExitCode> {
    let fresh = Plan::propose(inspected);
    let Some(file) = &args.update else {
        let mut header = format!(
            "zeste inspect: {} (schema {}).",
            shown_url(url),
            args.schema
        );
        for note in &inspected.notes {
            let _ = write!(header, "\n{note}");
        }
        for table in fresh.tables.keys() {
            let groups = inspected
                .state
                .table(table)
                .map(i18n::groups)
                .unwrap_or_default();
            for group in groups {
                let _ = write!(header, "\n{table}: {}.", group.hint());
            }
        }
        print!("{}", fresh.to_text(&header, &BTreeSet::new(), &[]));
        // The tables that cannot be modelled (not those left out anyway,
        // an extension's).
        let unseen: Vec<(&String, &String)> = fresh
            .skip
            .iter()
            .filter(|(table, _)| !inspected.left_out.iter().any(|(t, _)| t == *table))
            .collect();
        if unseen.is_empty() {
            return Ok(ExitCode::SUCCESS);
        }
        eprintln!("These tables cannot be modelled (in [skip]):");
        for (table, why) in unseen {
            eprintln!("  {table}: {why}");
        }
        return Ok(ExitCode::FAILURE);
    };
    // The file is edited in place: its comments and order are a person's.
    let text = std::fs::read_to_string(file)?;
    let mut document: toml_edit::DocumentMut = text.parse()?;
    let (plan, new, gone) = Plan::parse(&text)?.update(&fresh);
    plan.write_update(&mut document, &new, &gone)?;
    std::fs::write(file, document.to_string())?;
    eprintln!("{}: {} new, {} gone", file.display(), new.len(), gone.len());
    for name in &new {
        eprintln!("  new, in [skip]: {name}: {}", plan.skip[name]);
    }
    for name in &gone {
        eprintln!("  gone: {name}");
    }
    // A new table that cannot be modelled is an error, as in a first
    // proposal: someone has to say why it is left out.
    let cannot = new
        .iter()
        .any(|t| fresh.skip.contains_key(t) && !inspected.left_out.iter().any(|(l, _)| l == t));
    Ok(match cannot {
        true => ExitCode::FAILURE,
        false => ExitCode::SUCCESS,
    })
}
