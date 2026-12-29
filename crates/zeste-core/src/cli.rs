//! The commands of an application: its migrations, its checks, its OpenAPI
//! document, its server, and its own commands beside them.
//!
//! The application's `main` is one line, that no change of the application
//! touches:
//!
//! ```ignore
//! # // from: examples/hello/src/main.rs#main
//! fn main() -> std::process::ExitCode {
//!     zeste::cli::main(hello::app())
//! }
//! ```
//!
//! and `cargo run -p app -- help` lists what it runs. Commands of the
//! application's own, and a server of its own, are added with [`Cli`]:
//!
//! ```ignore
//! # // from: examples/api/src/main.rs#main
//! fn main() -> std::process::ExitCode {
//!     zeste::cli::Cli::new(api::app())
//!         .command(
//!             "import-stations",
//!             "loads stations from a CSV file",
//!             import_stations,
//!         )
//!         .serve(serve::serve)
//!         .main()
//! }
//! ```
//!
//! ```no_run
//! async fn import_stations(cmd: zeste::api::CommandInput) -> zeste::cli::Result {
//!     let db = cmd.db()?; // --database, DATABASE_URL or --to
//!     let _ = db.query_sql::<(i64,)>("SELECT 1", &[]).await?;
//!     // … cmd.args, cmd.app …
//!     Ok(())
//! }
//! ```
//!
//! The database is `DATABASE_URL`, or `--database URL` when given; with
//! `--to stats`, the domains of the models of that database, at
//! `DATABASE_URL_STATS` or `--database`. The
//! arguments are parsed by hand: this module is compiled into every
//! application, and an argument parser is not worth its build time there.
//!
//! [`Cli::run`] reads the options every command shares (`Options`), runs
//! the application's command or a plugin's of that name, or else zeste's:
//! a dispatch of one line per command, each command a method of `Cli` in
//! the file of its family:
//!
//! - `options.rs`: how the options are read and taken;
//! - `usage.rs`: what `help` prints, and the errors that end with it;
//! - `migrate.rs`: `make`, `check`, `status`, `migrate`, `constraints`;
//! - `database.rs`: `verify`, `schema`, `dbcheck`, and what `serve` says of
//!   its database ([`database_problems`]);
//! - `rules.rs`: `dbcheck --rules`, the keys' rules against a Django
//!   application's;
//! - `openapi.rs`, `routes.rs`: the OpenAPI document, the routes;
//! - `serve.rs`: `serve`, zeste's server or the application's;
//! - `unpaged.rs`: what `dbcheck` says of a list without pagination whose
//!   table outgrows its `max_rows` ([`unpaged_warnings`]).

mod database;
mod fixtures;
mod migrate;
mod openapi;
mod options;
mod routes;
mod rules;
mod serve;
#[cfg(test)]
mod tests;
mod unpaged;
mod usage;

use std::error::Error as StdError;
use std::future::Future;
use std::pin::Pin;
use std::process::ExitCode;

use serve::Server;
use usage::usage_error;
use zeste_api::{Application, CommandInput};
use zeste_db::migrations;

pub use database::{database_problems, verify};
pub use routes::routes;
pub use serve::{BIND, Serve, serve_default};
pub use unpaged::unpaged_warnings;

/// What a command fails with: any error, `?` converts it. The same type
/// as a plugin's [`CommandError`](zeste_api::CommandError), so that the
/// errors of [`CommandInput`] (`cmd.db()?`) convert too.
pub type Error = Box<dyn StdError + Send + Sync>;

/// What a command returns.
pub type Result<T = ()> = std::result::Result<T, Error>;

type LocalFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// A command of the application's own, as [`Cli::command`] is given it.
pub(crate) trait Command {
    fn run(&self, cmd: CommandInput) -> LocalFuture<'_, Result>;
}

/// A command as an async function of its [`CommandInput`].
struct CommandFn<F>(F);

impl<F> Command for CommandFn<F>
where
    F: AsyncFn(CommandInput) -> Result,
{
    fn run(&self, cmd: CommandInput) -> LocalFuture<'_, Result> {
        Box::pin((self.0)(cmd))
    }
}

/// A command of the application's own: its name, what the usage says
/// of it, and what it runs.
struct Own {
    name: String,
    about: String,
    run: Box<dyn Command>,
}

/// The command line of an application: zeste's commands, and the
/// application's own.
pub struct Cli {
    app: Application,
    commands: Vec<Own>,
    server: Option<Box<dyn Server>>,
}

/// Writes zeste's events, and the application's, to the standard error:
/// what the command line does before any command, unless the application
/// set up `tracing` itself before.
///
/// - `RUST_LOG` says what is written (`info` by default; `zeste::sql=debug`
///   adds every statement and its duration);
/// - `ZESTE_LOG=json` writes one JSON object per line, what a log collector
///   reads; otherwise text.
pub fn logging() {
    use tracing_subscriber::EnvFilter;

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr);
    // An application that set up its own subscriber keeps it.
    // A value that is neither is said by the command that follows
    // (`Application::setting_problems`); the log is text meanwhile.
    let _ = match zeste_db::settings::log_json() {
        Ok(true) => builder.json().try_init(),
        _ => builder.try_init(),
    };
}

/// The command line of `app`, with zeste's commands only.
pub fn main(app: Application) -> ExitCode {
    Cli::new(app).main()
}

impl Cli {
    /// The command line of `app`: zeste's commands and the plugins', the
    /// application's added with [`Cli::command`], zeste's server unless
    /// [`Cli::serve`] gives another.
    pub fn new(app: Application) -> Cli {
        Cli {
            app,
            commands: Vec::new(),
            server: None,
        }
    }

    /// A command of the application's own, listed in the usage with
    /// `about`. It is given a [`CommandInput`], as a plugin's command is:
    /// the application (`cmd.app`), its arguments (those after its name,
    /// `cmd.args`), and the database the command line names, connected
    /// when it asks for it (`cmd.db()?`: `--database`, `DATABASE_URL`, or
    /// `--to stats`). A name of zeste's is taken by the application's.
    pub fn command<F>(mut self, name: &str, about: &str, run: F) -> Cli
    where
        F: AsyncFn(CommandInput) -> Result + 'static,
    {
        self.commands.push(Own {
            name: name.to_owned(),
            about: about.to_owned(),
            run: Box::new(CommandFn(run)),
        });
        self
    }

    /// Runs the command of the process's arguments.
    pub fn main(self) -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        self.main_with(&args)
    }

    /// Runs the command of `args` (without the program's name).
    pub fn main_with(self, args: &[String]) -> ExitCode {
        logging();
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("error: {error}");
                return ExitCode::FAILURE;
            }
        };
        match runtime.block_on(self.run(args)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("error: {error}");
                ExitCode::FAILURE
            }
        }
    }

    /// Runs the command of `args`, in the caller's runtime.
    pub async fn run(&self, args: &[String]) -> Result {
        let Some((name, rest)) = args.split_first() else {
            println!("{}", self.usage());
            return Ok(());
        };
        let mut options = Options::parse(rest)?;
        // A setting that cannot be read stops every command but `help`:
        // none would run as it was meant to.
        let problems = self.app.setting_problems();
        if !problems.is_empty() && !matches!(name.as_str(), "help" | "--help" | "-h") {
            return Err(problems.join("\n").into());
        }
        if let Some(outcome) = self.run_given(name, &mut options).await {
            return outcome;
        }
        match name.as_str() {
            "help" | "--help" | "-h" => {
                println!("{}", self.usage());
                Ok(())
            }
            "make" | "check" => self.make_or_check(name, options).await,
            "status" | "migrate" | "constraints" => self.migrate(name, options).await,
            "verify" => self.verify_migrations(options).await,
            "schema" => self.schema(name, options).await,
            "dbcheck" => self.dbcheck(options).await,
            "dumpdata" => self.dumpdata(options).await,
            "loaddata" => self.loaddata(options).await,
            "openapi" => self.openapi(options),
            "routes" => self.print_routes(options),
            "serve" => self.listen(options).await,
            _ => Err(format!("unknown command `{name}`\n\n{}", self.usage()).into()),
        }
    }

    /// The application's command named `name`, or else the plugins', run;
    /// `None` when neither has one. The application's commands and the
    /// plugins' are given the same: the database the command line names,
    /// connected when asked for.
    #[allow(
        clippy::unreachable,
        reason = "a developer's command; the branch is entered when one of the two is there"
    )]
    async fn run_given(&self, name: &str, options: &mut Options) -> Option<Result> {
        let own = self.commands.iter().find(|own| own.name == *name);
        let plugin = self
            .app
            .plugin_commands()
            .iter()
            .find(|command| command.name == *name);
        if own.is_none() && plugin.is_none() {
            return None;
        }
        let database = options.database().map_err(|e| e.to_string());
        let cmd = CommandInput::new(
            self.app.clone(),
            std::mem::take(&mut options.rest),
            database,
        );
        Some(match (own, plugin) {
            (Some(own), _) => own.run.run(cmd).await,
            (None, Some(plugin)) => (plugin.run)(cmd).await,
            (None, None) => unreachable!("one of them"),
        })
    }
}

impl AsRef<Cli> for Cli {
    fn as_ref(&self) -> &Cli {
        self
    }
}

impl Cli {
    /// The application's own command `name` (added with [`Cli::command`]),
    /// run with `cmd`; `None` when it has none of that name: what a
    /// test's [`command`](crate::testing::Test::command) runs, given this
    /// command line.
    #[cfg(feature = "testing")]
    pub(crate) fn own(&self, name: &str) -> Option<&dyn Command> {
        let own = self.commands.iter().find(|own| own.name == *name)?;
        Some(own.run.as_ref())
    }
}

/// The options common to the commands, and what is left.
struct Options {
    /// `--database URL`.
    database: Option<String>,
    /// `--to NAME`: the database a command that reads or migrates one
    /// works on, by the name the models give it (`default` without it).
    to: Option<String>,
    /// The other arguments, in order: the command's own options take
    /// from them.
    rest: Vec<String>,
}

/// The domains whose models are in `database` (`default`, or a name of
/// `#[model(database = "…")]`); an error when none is.
fn of_database(domains: &[migrations::Domain], database: &str) -> Result<Vec<migrations::Domain>> {
    let out: Vec<migrations::Domain> = domains
        .iter()
        .filter(|d| d.database() == database)
        .cloned()
        .collect();
    if out.is_empty() {
        return Err(format!("no domain has its models in the database `{database}`").into());
    }
    Ok(out)
}

/// The application's tables in `database`.
fn tables_of(app: &Application, database: &str) -> Vec<zeste_query::Table> {
    app.schema()
        .into_iter()
        .filter(|t| t.database == database)
        .collect()
}
