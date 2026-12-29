//! The commands that compare the models with a database: `verify` (the
//! migrations applied to an empty schema, then compared), and what `serve`
//! and `dbcheck` say of the database before they go on
//! ([`database_problems`], `unknown_groups`).

use zeste_api::Application;
use zeste_db::Db;
use zeste_db::migrations;

use super::rules::rules_said;
use super::{Cli, Error, Options, Result, of_database, tables_of};

impl Cli {
    /// `verify`: the migrations applied to an empty schema of the
    /// database's, compared with the models, and with `--against URL`
    /// (and `--schema`) with the database the models were written from.
    pub(super) async fn verify_migrations(&self, mut options: Options) -> Result {
        // Before the database: an address given bare is taken as it.
        let against = options.take("--against");
        let schema = options
            .take("--schema")
            .unwrap_or_else(|| "public".to_owned());
        let url = options.database()?;
        let target = options.target().to_owned();
        options.nothing_else()?;
        verify(
            &self.app,
            &target,
            &url,
            against.as_deref().map(|a| (a, schema.as_str())),
        )
        .await
    }

    /// `schema`: the models' DDL; `schema diff`: a draft of the statements
    /// that would make the database match them.
    pub(super) async fn schema(&self, name: &str, mut options: Options) -> Result {
        let app = &self.app;
        match options.rest.as_slice() {
            [] => {
                options.no_database()?;
                println!("{}", zeste_db::schema::ddl(&app.schema()));
            }
            [diff] if diff == "diff" => {
                let url = options.database()?;
                let tables = tables_of(app, options.target());
                let changes = Db::connect(&url)?.plan_migration(&tables).await?;
                if changes.is_empty() {
                    println!("-- The database is what the models describe.");
                } else {
                    print!("{}", zeste_db::schema::migration(&changes));
                }
            }
            _ => return Err(self.misused(name)),
        }
        Ok(())
    }

    /// `dbcheck`: the database compared with the models (tables, columns,
    /// types, the foreign tables' keys), each difference printed; with
    /// `--rules FILE`, each key's `on_delete` too. The values that are not
    /// choices and the unknown groups are said; only the differences, and
    /// values no type keeps, fail. Each typed JSON column's rows are read
    /// as its type (`--sample N`: the first N of each); a row that is not
    /// one fails. A list without pagination whose table PostgreSQL
    /// estimates larger than its `max_rows` is said.
    pub(super) async fn dbcheck(&self, mut options: Options) -> Result {
        let app = &self.app;
        let url = options.database()?;
        let rules = options.take("--rules");
        let sample = match options.take("--sample") {
            Some(n) => Some(
                n.parse::<u64>()
                    .map_err(|_| format!("--sample {n}: a number of rows"))?,
            ),
            None => None,
        };
        options.nothing_else()?;
        let db = Db::connect(&url)?;
        let tables = tables_of(app, options.target());
        let mut differences = db.check_schema(&tables).await?;
        // The tables no model describes: they and their keys exist.
        differences.extend(db.check_foreign(app.foreign()).await?);
        if let Some(path) = rules {
            rules_said(app, &path)?;
        }
        for difference in &differences {
            println!("{difference}");
        }
        let statements = statements_prepared(app, &db).await?;
        let unreadable = not_choices(&db, &tables).await?;
        let not_typed = not_json(&db, &tables, sample).await?;
        // The groups the code names and no group has: said, not an error
        // (a group is data, and may come later).
        for line in unknown_groups(app, &db).await? {
            println!("{line}");
        }
        // The lists without pagination their tables outgrow: said, not an
        // error (an estimate).
        for line in super::unpaged_warnings(app, &db).await? {
            println!("{line}");
        }
        // An enumerated type's order: said, not an error.
        let differences: Vec<_> = differences
            .into_iter()
            .filter(|d| !matches!(d, zeste_db::schema::Difference::EnumOrder { .. }))
            .collect();
        if !differences.is_empty() {
            return Err(format!(
                "{} differences between the models and the database",
                differences.len()
            )
            .into());
        }
        if statements > 0 {
            return Err(format!(
                "{statements} problems in the statements written by hand: their SQL, or their \
                 types (`Statement<Params, Row>`), to correct"
            )
            .into());
        }
        if not_typed > 0 {
            return Err(format!(
                "{not_typed} JSON columns hold rows their type cannot read: say the other shapes \
                 in the type (an `Option`, `#[serde(default)]`, an untagged enum of the two), \
                 or correct the rows"
            )
            .into());
        }
        if unreadable > 0 {
            return Err(format!(
                "{unreadable} columns hold values their type cannot read: add \
                 `#[choice(other)] Other(String)` to the type to keep them, or correct \
                 the rows"
            )
            .into());
        }
        println!("The database has the tables and columns the models describe.");
        Ok(())
    }
}

/// The values from before the choices, printed for every column of
/// choices that has some; how many of those columns hold values their type
/// cannot keep (an error for `dbcheck`).
async fn not_choices(db: &Db, tables: &[zeste_query::Table]) -> Result<usize> {
    let not_choices = db.check_choices(tables).await?;
    for column in &not_choices {
        println!("{column}");
    }
    Ok(not_choices.iter().filter(|c| !c.kept).count())
}

/// The typed JSON columns' rows that are not their type, printed by
/// place and reason; how many such columns (an error for `dbcheck`).
async fn not_json(db: &Db, tables: &[zeste_query::Table], sample: Option<u64>) -> Result<usize> {
    let not_json = db.check_json(tables, sample).await?;
    for column in &not_json {
        println!("{column}");
    }
    Ok(not_json.len())
}

/// What `serve` says of its database before it listens: it does not
/// answer (within five seconds), migrations are not applied, or one was
/// changed since it was. Nothing when all is well.
pub async fn database_problems(db: &Db, domains: &[migrations::Domain]) -> Vec<String> {
    let found = Found::of(db, domains).await;
    found.others.into_iter().chain(found.pending).collect()
}

/// [`database_problems`], the migrations not applied apart: `serve` says
/// the others before the application's server runs, and those once it
/// has (zeste's server, [`serve_default`](super::serve_default), says
/// them as it starts: after the migrations an application's own `serve`
/// applies first).
pub(super) struct Found {
    /// The database does not answer, or a migration was changed.
    pub others: Vec<String>,
    /// Migrations not applied.
    pub pending: Option<String>,
}

impl Found {
    pub(super) async fn of(db: &Db, domains: &[migrations::Domain]) -> Found {
        let asked = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            migrations::status(db, domains),
        )
        .await;
        let status = match asked {
            Err(_) => return Found::unreachable("the database does not answer (5 s): every request that reads it will fail until it does".to_owned()),
            Ok(Err(error)) => {
                return Found::unreachable(format!(
                    "the database does not answer: {error}. Every request that reads it will fail until it does"
                ));
            }
            Ok(Ok(status)) => status,
        };
        let listed = |keep: fn(&migrations::Status) -> bool| -> Vec<String> {
            status
                .iter()
                .filter(|s| keep(s))
                .map(|s| format!("{}/{}", s.domain, s.name))
                .collect()
        };
        let pending = listed(|s| !s.applied);
        let changed = listed(|s| s.changed);
        Found {
            pending: (!pending.is_empty()).then(|| {
                format!(
                    "{} migrations are not applied ({}): run `migrate`; until then the requests \
                     that read what they add will fail",
                    pending.len(),
                    pending.join(", ")
                )
            }),
            others: match changed.is_empty() {
                true => Vec::new(),
                false => vec![format!(
                    "{} migrations were changed after they were applied ({}): the database is \
                     not what their files say",
                    changed.len(),
                    changed.join(", ")
                )],
            },
        }
    }

    fn unreachable(problem: String) -> Found {
        Found {
            others: vec![problem],
            pending: None,
        }
    }
}

/// The slugs the rules and the fields name (`group("…")`) that no group
/// has, resource by resource, when something knows the groups
/// ([`zeste_api::KnownGroups`]).
async fn unknown_groups(app: &Application, db: &Db) -> std::result::Result<Vec<String>, Error> {
    let Some(known) = app.services().get::<zeste_api::KnownGroups>().cloned() else {
        return Ok(Vec::new());
    };
    let Some(known) = (known.0)(db.clone()).await.map_err(|e| e.to_string())? else {
        return Ok(Vec::new());
    };
    let mut lines = Vec::new();
    for mounted in app.mounted() {
        let named = mounted.served.groups();
        for slug in zeste_api::unknown_groups(&named, &known) {
            lines.push(format!(
                "{}: `group(\"{slug}\")` matches none of the {} groups: nobody is let in by it",
                mounted.served.path(),
                known.len()
            ));
        }
    }
    Ok(lines)
}

/// Applies every migration to an empty schema of its own, compares the
/// result with the models (in `database`, `default` or a name of
/// `#[model(database = "…")]`), prints the differences, and drops the
/// schema; an error when there is a difference.
///
/// With `against`, a database and its schema (the one the models were
/// written from), the schema the migrations built is also compared with
/// it, table by table, every name and every definition: what the
/// migrations build from nothing is what that database has.
pub async fn verify(
    app: &Application,
    database: &str,
    url: &str,
    against: Option<(&str, &str)>,
) -> Result {
    let schema = format!("zeste_verify_{}", std::process::id());
    let db = Db::connect_fresh_schema(url, &schema).await?;
    let domains = of_database(app.migrations(), database)?;
    let outcome = match verified(&domains, &tables_of(app, database), &db).await {
        Ok(mut differences) => match against {
            Some((source, source_schema)) => {
                compared(&domains, &db, &schema, source, source_schema)
                    .await
                    .map(|more| {
                        differences.extend(more);
                        differences
                    })
            }
            None => Ok(differences),
        },
        Err(error) => Err(error),
    };
    drop(db);
    Db::connect(url)?
        .batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
        .await?;
    let differences = outcome?;
    for difference in &differences {
        println!("{difference}");
    }
    if !differences.is_empty() {
        return Err(format!(
            "the migrations do not build what the models describe: {} differences",
            differences.len()
        )
        .into());
    }
    println!("The migrations build what the models describe.");
    if against.is_some() {
        println!("And what they build is the database the models were written from.");
    }
    Ok(())
}

/// The schema the migrations built, compared with `source`: the tables
/// the models describe, the objects of the schemas, the extensions.
async fn compared(
    domains: &[migrations::Domain],
    db: &Db,
    schema: &str,
    source: &str,
    source_schema: &str,
) -> Result<Vec<String>> {
    use zeste_db::inspect::differences;
    use zeste_db::migrations::State;

    let built = db.inspect(schema).await?.state;
    let mut original = Db::connect(source)?.inspect(source_schema).await?.state;
    let mut declared = State::default();
    for state in State::of_domains(domains) {
        declared.extensions.extend(state.extensions);
        declared.enums.extend(state.enums);
        declared.tables.extend(state.tables);
    }
    original
        .tables
        .retain(|t| declared.table(&t.name).is_some());
    // The enumerated types no model uses are not the models'.
    original
        .enums
        .retain(|e| declared.enums.iter().any(|d| d.name == e.name));
    let mut out: Vec<String> = original
        .extensions
        .iter()
        .filter(|e| !declared.extensions.contains(e))
        .map(|e| format!("extension {e}: in the source, not declared by a domain"))
        .collect();
    // The extensions are those of the whole database: compared above.
    original.extensions.clear();
    let built = State {
        extensions: Vec::new(),
        ..built
    };
    out.extend(differences(&original, &built, true).into_iter().map(|d| {
        d.replace("only in the first", "only in the source")
            .replace("only in the second", "only in what the migrations built")
    }));
    println!(
        "{} tables compared with the source, {} objects.",
        original.tables.len(),
        original.objects.len()
    );
    Ok(out)
}

/// The migrations applied to the empty schema of `db`, then its tables,
/// columns and constraints compared with `tables`: the differences.
async fn verified(
    domains: &[migrations::Domain],
    tables: &[zeste_query::Table],
    db: &Db,
) -> Result<Vec<String>> {
    let applied = migrations::migrate(db, domains, false).await?;
    println!("{} migrations applied to an empty schema.", applied.len());
    let mut differences: Vec<String> = db
        .check_schema(tables)
        .await?
        .iter()
        .map(ToString::to_string)
        .collect();
    differences.extend(
        db.check_constraints(tables)
            .await?
            .iter()
            .map(ToString::to_string),
    );
    Ok(differences)
}

/// Each statement written by hand prepared against the database, its
/// parameters and columns compared with its types: the problems said,
/// their number given.
async fn statements_prepared(app: &Application, db: &Db) -> std::result::Result<usize, String> {
    let mut problems = 0;
    for statement in app.checked_statements() {
        let said = match db.prepare_types(statement.sql()).await {
            Ok((params, columns)) => statement.prepared(&params, &columns),
            Err(error) => vec![format!(
                "the statement `{}` does not prepare: {error}",
                statement.name()
            )],
        };
        for line in &said {
            println!("{line}");
        }
        problems += said.len();
    }
    Ok(problems)
}
