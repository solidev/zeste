//! The commands of the migrations: `make` and `check` (the models of every
//! database, `check` first making sure they hold together), and `status`,
//! `migrate` and `constraints` (the domains of one database, `--to`).
//!
//! Each hands its arguments to [`zeste_db::migrations::run`], which writes
//! or applies the migrations; a misuse it reports ends with the usage.

use zeste_api::Application;
use zeste_db::migrations;

use super::{Cli, Options, Result, of_database, tables_of, usage_error};

impl Cli {
    /// `make` and `check`: on every database's models, none named.
    pub(super) async fn make_or_check(&self, name: &str, options: Options) -> Result {
        options.no_database()?;
        options.every_database()?;
        let app = &self.app;
        if name == "check" {
            check_resources(app)?;
            check_names(app)?;
        }
        let mut args = vec![name.to_owned()];
        args.extend(options.rest);
        migrations::run(app.migrations(), app.declared_relations(), &args)
            .await
            .map_err(|error| usage_error(error, &self.usage()))
    }

    /// `status`, `migrate` and `constraints`: on the domains of the
    /// database `--to` names, at the address the options give.
    pub(super) async fn migrate(&self, name: &str, mut options: Options) -> Result {
        let app = &self.app;
        let domains = of_database(app.migrations(), options.target())?;
        let url = options.database()?;
        let mut args = vec![name.to_owned(), url];
        args.extend(options.rest);
        migrations::run(&domains, app.declared_relations(), &args)
            .await
            .map_err(|error| usage_error(error, &self.usage()))
    }
}

/// What `check` asks of the resources, printed: extensions, options,
/// paths, rules, throttles, documents, orderings. The notes and warnings
/// are said, not refused: the environment `check` runs in is not always
/// the one the application runs in.
fn check_resources(app: &Application) -> Result {
    for unread in app.unread_settings() {
        println!("note: {unread}");
    }
    let mut problems = app.missing_extensions();
    problems.extend(app.option_problems());
    problems.extend(app.route_problems());
    problems.extend(app.plugin_problems());
    problems.extend(app.throttle_problems());
    problems.extend(app.document_problems());
    problems.extend(app.file_problems());
    let (paging, mut warnings) = app.pagination_problems();
    problems.extend(paging);
    warnings.extend(app.plugin_warnings());
    warnings.extend(app.document_warnings());
    for warning in &warnings {
        println!("warning: {warning}");
    }
    for problem in &problems {
        println!("{problem}");
    }
    if !problems.is_empty() {
        return Err(
            "the resources need extensions no domain declares, have options no \
             plugin reads, paths taken twice, operations that do not say who may \
             call them, or orderings a cursor cannot follow"
                .into(),
        );
    }
    Ok(())
}

/// The names PostgreSQL would cut, or have twice, printed: per database,
/// where a name must be the only one.
fn check_names(app: &Application) -> Result {
    let mut databases: Vec<&str> = app.migrations().iter().map(|d| d.database()).collect();
    databases.sort_unstable();
    databases.dedup();
    let mut names = Vec::new();
    for database in databases {
        let state = migrations::State::of(&tables_of(app, database));
        names.extend(state.name_problems());
    }
    for problem in &names {
        println!("{problem}");
    }
    if !names.is_empty() {
        return Err(format!(
            "{} names the database cannot have as the models say them",
            names.len()
        )
        .into());
    }
    Ok(())
}
