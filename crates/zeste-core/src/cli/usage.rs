//! What `help` prints, and the errors that end with it: zeste's commands by
//! family, then the plugins' and the application's, each description
//! wrapped in its column (`described`).

use zeste_db::migrations;

use super::{BIND, Cli, Error};

impl Cli {
    /// The error of a command given arguments it does not take, with the
    /// usage.
    pub(super) fn misused(&self, name: &str) -> Error {
        format!("wrong arguments to `{name}`\n\n{}", self.usage()).into()
    }

    /// What `help` prints.
    pub fn usage(&self) -> String {
        let mut usage = self.zeste_commands();
        usage.push_str(&self.added_commands());
        usage.push_str(DATABASES);
        usage
    }

    /// zeste's commands, under the application's title and version.
    fn zeste_commands(&self) -> String {
        format!(
            r"{} {}

usage: <command> [options]

migrations
  make [--name NAME] [--rename OLD=NEW]...   write the migrations of what changed in the models
                                             (--rename old_table=new_table, table.old_column=new_column;
                                              otherwise asked)
  check                                      fail if the models do not hold together across domains,
                                             have changes without a migration, if a folder's
                                             index (embedded.rs) is not what its files are, if this
                                             binary is older than its migrations, or if a search
                                             (or the feature `trigram`, `vector`) needs an extension no
                                             domain declares
  status                                     what the database has applied, and has not
  migrate [--fake] [--fake-initial] [--only a,b]
                                             apply what it has not (--fake: only record it;
                                             --fake-initial: record a domain's first migration
                                             whose tables are there; --only: these domains)
  constraints [--sql]                        the constraints and indexes the models and the database
                                             do not have alike (--sql: the statements that rename them)
  verify [--against URL [--schema S]]        apply every migration to an empty schema, compare it
                                             with the models, drop the schema

schema
  schema                                     the DDL of the models
  schema diff                                a draft of what would make the database match the models
  dbcheck [--rules FILE] [--sample N]        compare the models with the database: tables, columns, types;
                                             the values that are not choices, in the columns of
                                             choices; the rows of typed JSON columns that are not
                                             their type (--sample: the first N rows of each); with
                                             the rules file, each key's on_delete too

  dumpdata [TABLE...] [--output FILE]       the rows of the tables (every table without one) as
                                             fixtures: Django's JSON (model, pk, fields)
  loaddata FILE...                           fixtures written into the tables, in one transaction:
                                             a row already there updated (Django's fixtures too)

api
  openapi [--domain NAME] [--out FILE]       the OpenAPI document (--domain: one domain's paths,
                                             and the components they use)
  routes                                     the routes, by domain
  serve [--bind ADDR]                        serve the API (BIND, or {BIND})
",
            self.app.title(),
            self.app.version(),
        )
    }

    /// The plugins' commands, then the application's, each family under
    /// its title when it has one.
    fn added_commands(&self) -> String {
        let mut usage = String::new();
        if !self.app.plugin_commands().is_empty() {
            usage.push_str("\nthe plugins'\n");
            for command in self.app.plugin_commands() {
                usage.push_str(&described(&command.name, &command.about));
            }
        }
        if !self.commands.is_empty() {
            usage.push_str("\nthe application's\n");
            for own in &self.commands {
                usage.push_str(&described(&own.name, &own.about));
            }
        }
        usage
    }
}

/// The end of the usage: where the database is, and `help`.
const DATABASES: &str = r#"
The database is DATABASE_URL, or --database URL when given. With models in
another database (#[model(database = "stats")]), status, migrate, constraints,
verify, schema diff and dbcheck take --to stats: that database's domains, at
DATABASE_URL_STATS or --database.
  help                                       this list"#;

/// A command and its description, as the usage lists them: the
/// description in a column of its own, wrapped at 100 characters, the
/// lines after the first indented as it is.
pub(super) fn described(name: &str, about: &str) -> String {
    const COLUMN: usize = 45;
    const WIDTH: usize = 100;
    let mut out = format!("  {name:<43}");
    if name.len() > 43 {
        out.push_str(&format!("\n{:COLUMN$}", ""));
    }
    let mut line = 0;
    for word in about.split_whitespace() {
        if line > 0 && COLUMN + line + 1 + word.len() > WIDTH {
            out.push_str(&format!("\n{:COLUMN$}", ""));
            line = 0;
        }
        if line > 0 {
            out.push(' ');
            line += 1;
        }
        out.push_str(word);
        line += word.len();
    }
    out.push('\n');
    out
}

/// A migration command's error, the usage after it when the command was
/// misused ([`migrations::USAGE`]).
pub(super) fn usage_error(error: zeste_db::Error, usage: &str) -> Error {
    let message = error.to_string();
    if message.contains(migrations::USAGE) {
        format!("wrong arguments\n\n{usage}").into()
    } else {
        message.into()
    }
}
