//! [`run`]: the `make`, `check`, `status` and `migrate` commands of an
//! application's binary, read from its command line.
//!
//! `make` asks about renames on the terminal (`Terminal`), or takes them
//! from the command line.

use zeste_query::Table;

use super::diff::{Ask, NoRename};
use super::{
    Domain, INDEX, clashes, failed, make, migrate_fake_initial, migrate_only, misplaced,
    pending_changes, stale_indexes, status, unmigrated,
};
use crate::Db;
use crate::Error;

/// Asks on the terminal, after the renames given beforehand (`--rename`).
struct Terminal {
    given: Vec<String>,
    /// Those of `given` that answered a question.
    used: Vec<String>,
}

impl Terminal {
    /// Is the rename, written one of these ways, among those given?
    fn told(&mut self, ways: &[String]) -> bool {
        let told = self.given.iter().filter(|given| ways.contains(given));
        let before = self.used.len();
        self.used.extend(told.cloned());
        self.used.len() > before
    }

    fn confirm(question: &str) -> bool {
        use std::io::{IsTerminal, Write};
        if !std::io::stdin().is_terminal() {
            return false;
        }
        print!("{question} [y/N] ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let _ = std::io::stdin().read_line(&mut answer);
        matches!(answer.trim(), "y" | "Y" | "yes")
    }
}

impl Ask for Terminal {
    fn renamed_table(&mut self, from: &str, to: &str) -> bool {
        self.told(&[format!("{from}={to}")])
            || Self::confirm(&format!("Was the table {from} renamed to {to}?"))
    }
    fn renamed_column(&mut self, table: &str, from: &str, to: &str) -> bool {
        self.told(&[
            format!("{table}.{from}={to}"),
            format!("{table}.{from}={table}.{to}"),
        ]) || Self::confirm(&format!("Was {table}.{from} renamed to {table}.{to}?"))
    }
    fn renamed_value(&mut self, name: &str, from: &str, to: &str) -> bool {
        self.told(&[format!("{name}.{from}={to}")])
            || Self::confirm(&format!("Was the label {from} of {name} renamed to {to}?"))
    }
    fn unused(&self) -> Vec<String> {
        let unused = self.given.iter().filter(|given| !self.used.contains(given));
        unused.cloned().collect()
    }
}

/// The domains named, in their order; an unknown name is an error.
pub fn only_domains(domains: &[Domain], names: &[&str]) -> Result<Vec<Domain>, String> {
    if let Some(unknown) = names
        .iter()
        .find(|n| !domains.iter().any(|d| d.name == **n))
    {
        return Err(format!("--only: no domain {unknown}"));
    }
    Ok(domains
        .iter()
        .filter(|d| names.contains(&d.name.as_str()))
        .cloned()
        .collect())
}

/// The commands [`run`] reads, as `--help` says them.
pub const USAGE: &str = "\
usage:
  make [--name NAME] [--rename OLD=NEW]...   write the migrations of what changed in the models
                                             (--rename old_table=new_table, table.old_column=new_column;
                                              otherwise asked)
  check                                      fail if the models do not hold together across domains,
                                             have changes without a migration, or if a folder's
                                             index (embedded.rs) is not what its files are
  status DATABASE_URL                        what the database has, and has not
  migrate DATABASE_URL [--fake] [--fake-initial] [--only a,b]
                                             apply what it has not (--fake: only record it;
                                              --fake-initial: record a domain's first migration
                                              whose tables are there; --only: these domains only)
  constraints DATABASE_URL [--sql]           the constraints and indexes the models and the database
                                             do not have alike (--sql: the statements that give the
                                             database the models' names)";

/// The command line of an application's migrations: `args` without the
/// program's name. What it prints is for a person. `relations` are the
/// relations the application lists apart from its models
/// (`Application::relations`), which `check` checks with them.
pub async fn run(
    domains: &[Domain],
    relations: &[zeste_query::Relation],
    args: &[String],
) -> Result<(), Error> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["make", options @ ..] => run_make(domains, options),
        ["check"] => run_check(domains, relations),
        ["status", url] => run_status(domains, url).await,
        ["migrate", url, options @ ..] => run_migrate(domains, url, options).await,
        ["constraints", url, options @ ..] => run_constraints(domains, url, options).await,
        _ => Err(failed(USAGE)),
    }
}

/// `make [--name NAME] [--rename OLD=NEW]...`: the migrations written,
/// and what each does.
fn run_make(domains: &[Domain], options: &[&str]) -> Result<(), Error> {
    let (mut name, mut renames) = (None, Vec::new());
    let mut options = options.iter();
    while let Some(option) = options.next() {
        match (*option, options.next()) {
            ("--name", Some(value)) => name = Some(*value),
            ("--rename", Some(value)) => renames.push((*value).to_owned()),
            _ => return Err(failed(USAGE)),
        }
    }
    let mut terminal = Terminal {
        given: renames,
        used: Vec::new(),
    };
    let written = make(domains, &mut terminal, name)?;
    if written.is_empty() {
        println!("No change: every model has its migration.");
    }
    for migration in written {
        println!("{} {}", migration.domain, migration.name);
        for operation in &migration.operations {
            println!("    {operation}");
        }
        if migration.to_complete {
            println!(
                "    TO COMPLETE before it can be applied: {:?}",
                migration.path
            );
        }
    }
    Ok(())
}

/// `check`: the schema holds together, every change of the models has
/// its migration, each folder's index is up to date, and the binary was
/// built after them.
fn run_check(domains: &[Domain], relations: &[zeste_query::Relation]) -> Result<(), Error> {
    // First that the models hold together across domains: a
    // migration made from a schema that does not is wrong too.
    let tables: Vec<Table> = domains.iter().flat_map(|d| d.tables.clone()).collect();
    let mut problems: Vec<String> = zeste_query::lint::lint(&tables, relations)
        .iter()
        .map(ToString::to_string)
        .collect();
    problems.extend(clashes(domains));
    problems.extend(misplaced(domains));
    for problem in &problems {
        println!("{problem}");
    }
    if !problems.is_empty() {
        return Err(failed("the schema does not hold together"));
    }
    // A binary run away from its source tree (in an image): what it has is
    // its own migrations, compiled in, which `unmigrated` compares below.
    let (here, away): (Vec<Domain>, Vec<Domain>) = domains
        .iter()
        .cloned()
        .partition(|d| d.dir.is_dir() || d.embedded.is_none_or(|(files, _)| files.is_empty()));
    let changes = pending_changes(&here, &mut NoRename)?;
    for (domain, operations) in &changes {
        for operation in operations {
            println!("{domain}: {}", operation.summary());
        }
    }
    if !changes.is_empty() {
        return Err(failed("the models have changes without a migration"));
    }
    let stale = stale_indexes(&here)?;
    if !stale.is_empty() {
        return Err(failed(format!(
            "the index of the migrations ({INDEX}) is not what the folder has, for: {}. \
             Run `make`: it rewrites it",
            stale.join(", ")
        )));
    }
    // The migrations are written, but this binary was built before.
    let behind = unmigrated(domains)?;
    if !behind.is_empty() {
        return Err(failed(format!(
            "the migrations compiled in are behind the models, for: {}. \
             Build the application again",
            behind.join(", ")
        )));
    }
    if !away.is_empty() {
        let names: Vec<&str> = away.iter().map(|d| d.name.as_str()).collect();
        println!(
            "The folders of the migrations are not here, for: {}. The models are compared with \
             the migrations compiled in.",
            names.join(", ")
        );
    }
    println!("Every model has its migration.");
    Ok(())
}

/// `status DATABASE_URL`: each migration, applied or not.
async fn run_status(domains: &[Domain], url: &str) -> Result<(), Error> {
    for line in status(&Db::connect(url)?, domains).await? {
        let mark = match (line.applied, line.changed) {
            (true, false) => "[x]",
            (true, true) => "[!] edited since it was applied:",
            (false, _) => "[ ]",
        };
        println!("{mark} {} {}", line.domain, line.name);
    }
    Ok(())
}

/// `migrate DATABASE_URL [--fake] [--only a,b]`.
async fn run_migrate(domains: &[Domain], url: &str, options: &[&str]) -> Result<(), Error> {
    // `--fake` records without running; `--only a,b` applies to
    // these domains only (Django's `migrate <app> --fake`: some
    // domains' tables another program made, others zeste's own).
    let (mut fake, mut initial, mut only) = (false, false, None::<Vec<&str>>);
    let mut options = options.iter();
    while let Some(option) = options.next() {
        match (*option, options.clone().next()) {
            ("--fake", _) => fake = true,
            ("--fake-initial", _) => initial = true,
            ("--only", Some(names)) => {
                only = Some(names.split(',').map(str::trim).collect());
                options.next();
            }
            _ => return Err(failed(USAGE)),
        }
    }
    // The domains named: checked to exist, and for changes
    // without a migration; every domain is ordered below.
    let chosen: Vec<Domain>;
    let checked: &[Domain] = match &only {
        None => domains,
        Some(names) => {
            chosen = only_domains(domains, names).map_err(failed)?;
            &chosen
        }
    };
    let behind = unmigrated(checked)?;
    if !behind.is_empty() {
        println!(
            "Warning: the models have changes without a migration, for: {}.",
            behind.join(", ")
        );
    }
    let db = Db::connect(url)?;
    let done = match initial {
        true => migrate_fake_initial(&db, domains, only.as_deref()).await?,
        false => migrate_only(&db, domains, only.as_deref(), fake).await?,
    };
    if done.is_empty() {
        println!("Nothing to apply.");
    }
    let edited: Vec<String> = status(&db, domains)
        .await?
        .into_iter()
        .filter(|line| line.changed)
        .map(|line| format!("{} {}", line.domain, line.name))
        .collect();
    if !edited.is_empty() {
        println!(
            "Warning: edited since they were applied, and not applied again: {}.",
            edited.join(", ")
        );
    }
    for (domain, name) in done {
        println!(
            "{} {domain} {name}",
            if fake { "recorded" } else { "applied" }
        );
    }
    Ok(())
}

/// `constraints DATABASE_URL [--sql]`: the differences of names, or the
/// statements that give the database the models' names.
async fn run_constraints(domains: &[Domain], url: &str, options: &[&str]) -> Result<(), Error> {
    let sql = match options {
        [] => false,
        ["--sql"] => true,
        _ => return Err(failed(USAGE)),
    };
    let tables: Vec<Table> = domains.iter().flat_map(|d| d.tables.clone()).collect();
    let differences = Db::connect(url)?.check_constraints(&tables).await?;
    for difference in &differences {
        match (sql, difference.rename()) {
            (false, _) => println!("{difference}"),
            (true, Some(rename)) => println!("{rename}"),
            (true, None) => {}
        }
    }
    if !sql {
        println!("{} differences.", differences.len());
    }
    Ok(())
}
