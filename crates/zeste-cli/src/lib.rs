//! The `zeste` tool.
//!
//! Outside a project it creates one (`zeste new`), or writes one from a
//! database (`zeste inspect`, through a plan to edit). Inside, it grows it
//! (`zeste add domain|layer|model|resource`), checks how its crates depend
//! on each other (`zeste doctor`), and runs every other command as the
//! application's own: `zeste migrate` is `cargo run -q -p <app> -- migrate`,
//! with `.env` given to it as environment.
//!
//! This library is the tool, for its two binaries (`zeste`, and `cargo-zeste`
//! for `cargo zeste …`): [`main`] reads the arguments into the types below
//! ([`NewArgs`], [`Add`], [`InspectArgs`]: clap's derives, their doc
//! comments the `--help`) and runs the command's module:
//!
//! - `new.rs`: `zeste new`, a workspace from `templates/new/`;
//! - `add.rs` (`add/`): `zeste add`, a domain, a layer, a model, a resource;
//! - `inspect.rs` (`inspect/`): `zeste inspect`, a plan from a database's
//!   catalogue, then the models (and an API) it says;
//! - `doctor.rs`: `zeste doctor`, the rules between crates;
//! - `project.rs`: the project the tool runs in, and the application's own
//!   commands run through `cargo run`;
//! - `templates.rs` (`templates/`): what the tool writes, from the files of
//!   the crate's `templates/` folder;
//! - `edit.rs` (`edit/`): the lists the tool wrote, grown in place;
//! - `names.rs`: the names of domains, layers, crates and models.

#![warn(missing_docs)]

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};

pub mod add;
mod doctor;
pub mod edit;
mod external;
mod inspect;
pub mod names;
mod new;
pub mod project;
mod templates;

/// What every command answers: an error is printed as `error: …` and the
/// tool exits with a failure.
pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

// The command line, read by clap. No doc comment on it: it would be the
// tool's long `--help`.
#[derive(Parser)]
#[command(
    name = "zeste",
    version,
    about = "zeste: create a project, grow it, run its commands",
    after_help = "Any other command is the application's: `zeste check`, `zeste make`, \
                  `zeste migrate`, `zeste serve`, `zeste help-app` for its list.",
    allow_external_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

// The tool's commands; their doc comments are their `--help`. Any other
// is the application's (`App`), run by `cargo run`.
#[derive(Subcommand)]
enum Command {
    /// A new project: a workspace that builds, passes `check` and serves.
    New(NewArgs),
    /// Adds a domain, a layer, a model or a resource.
    #[command(subcommand)]
    Add(Add),
    /// Models from a database: writes a plan to edit, then applies it.
    Inspect(InspectArgs),
    /// The rules between crates the compiler does not enforce.
    Doctor,
    /// The application's own list of commands.
    HelpApp,
    #[command(external_subcommand)]
    App(Vec<OsString>),
}

/// The web framework a new project is built with (`--web`).
// The variants have no doc: it would be their help in `--help`'s list of
// possible values.
#[allow(missing_docs)]
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Web {
    Axum,
    Actix,
}

impl Web {
    /// zeste's feature for it, in the application's manifest.
    pub fn feature(self) -> &'static str {
        match self {
            Web::Axum => "axum",
            Web::Actix => "actix",
        }
    }
}

/// Who serves a new project's application (`--serve`).
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ServeWith {
    /// zeste's `serve`.
    Zeste,
    /// A function of the application's own, in `app/src/serve.rs`.
    Own,
}

/// `zeste new`'s arguments; also what `inspect --apply --new` gives it.
#[derive(Args)]
pub struct NewArgs {
    /// The folder to create; its name is the project's.
    pub path: PathBuf,
    /// The web framework.
    #[arg(long, value_enum, default_value = "axum")]
    pub web: Web,
    /// A first domain (models and api); can be repeated.
    #[arg(long = "domain")]
    pub domains: Vec<String>,
    /// Who serves: zeste's `serve`, or a function of the application's.
    #[arg(long, value_enum, default_value = "zeste")]
    pub serve: ServeWith,
    /// Depend on a checkout of zeste, by path, to work on zeste itself (by
    /// default, on the published crate of this tool's version).
    #[arg(long, conflicts_with = "zeste_git")]
    pub zeste: Option<PathBuf>,
    /// Depend on zeste by git instead.
    #[arg(long)]
    pub zeste_git: Option<String>,
    /// The application's title, in its OpenAPI document.
    #[arg(long)]
    pub title: Option<String>,
}

/// `zeste inspect`.
#[derive(Args)]
#[command(
    after_help = "Two steps: `zeste inspect URL > inspect.toml` writes the plan (domains, \
    structs, tables left out); edit it; `zeste inspect --apply inspect.toml [--new FOLDER]` \
    writes the models. Only the catalogue is read: a replica will do."
)]
pub struct InspectArgs {
    /// The database (by default DATABASE_URL, or the project's `.env`);
    /// `json` for `zeste inspect json TABLE.COLUMN`, a draft of the type a
    /// JSON column holds (its database: DATABASE_URL, or the `.env`).
    pub url: Option<String>,
    /// After `json`: the column, `TABLE.COLUMN`.
    #[arg(value_name = "TABLE.COLUMN")]
    pub column: Option<String>,
    /// With `json`: read the first N rows only.
    #[arg(long, value_name = "N")]
    pub sample: Option<u64>,
    /// The schema to read.
    #[arg(long, default_value = "public")]
    pub schema: String,
    /// Makes the plan FILE again from the database, keeping its decisions.
    #[arg(long, value_name = "FILE", conflicts_with = "apply")]
    pub update: Option<PathBuf>,
    /// Writes the models the plan FILE says.
    #[arg(long, value_name = "FILE")]
    pub apply: Option<PathBuf>,
    /// With --apply: a new project in this folder, as `zeste new` makes it.
    #[arg(long, requires = "apply")]
    pub new: Option<PathBuf>,
    /// With --new: the web framework.
    #[arg(long, value_enum, default_value = "axum")]
    pub web: Web,
    /// With --new: depend on a checkout of zeste, by path.
    #[arg(long, conflicts_with = "zeste_git")]
    pub zeste: Option<PathBuf>,
    /// With --new: depend on zeste by git.
    #[arg(long)]
    pub zeste_git: Option<String>,
    /// With --new: the application's title.
    #[arg(long)]
    pub title: Option<String>,
    /// With --apply: the deletion rules the database does not hold (a
    /// Django application's), written by zeste's
    /// tools/django/on_delete_rules.py: the models' keys get them
    /// (`in_code`), those of the models kept too, and the foreign tables.
    #[arg(long, value_name = "FILE", requires = "apply")]
    pub rules: Option<PathBuf>,
}

/// `zeste add`'s subcommands, with their arguments.
// The positional arguments without a doc have no help in `--help` either:
// a doc comment would be theirs.
#[allow(missing_docs)]
#[derive(Subcommand)]
pub enum Add {
    /// A domain: its crates, mounted in the application.
    Domain {
        name: String,
        /// Its layers, among models, shared, ops, api.
        #[arg(long, value_delimiter = ',', default_value = "models,api")]
        layers: Vec<String>,
    },
    /// A layer a domain did not have: models, shared, ops or api.
    Layer { domain: String, layer: String },
    /// A model: its struct, with `id` and the fields given as name:RustType.
    Model {
        domain: String,
        name: String,
        fields: Vec<String>,
        /// Without the block that recalls the syntax.
        #[arg(long)]
        bare: bool,
    },
    /// A resource for a model: its serializers, filters and view.
    Resource {
        domain: String,
        model: String,
        /// Who it is for.
        #[arg(long, value_enum, default_value = "staff")]
        rule: RuleArg,
        /// Its path (by default the model's name, in the plural).
        #[arg(long)]
        path: Option<String>,
        /// The domain whose models crate has the model, when it is not
        /// found or found twice.
        #[arg(long)]
        models: Option<String>,
        /// Without the blocks that recall the syntax.
        #[arg(long)]
        bare: bool,
    },
    /// Another kind, added by a tool of its own on the `PATH`: `zeste add
    /// pages …` runs `zeste-add-pages …` (the pages' crate's).
    #[command(external_subcommand)]
    External(Vec<OsString>),
}

/// Who a resource is for (`--rule`): its `#[rule(…)]`.
// The variants have no doc: it would be their help in `--help`'s list of
// possible values.
#[allow(missing_docs)]
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RuleArg {
    Anyone,
    Authenticated,
    Staff,
    Superuser,
}

impl RuleArg {
    /// The rule as `#[rule(…)]` writes it.
    pub fn name(self) -> &'static str {
        match self {
            RuleArg::Anyone => "anyone",
            RuleArg::Authenticated => "authenticated",
            RuleArg::Staff => "staff",
            RuleArg::Superuser => "superuser",
        }
    }
}

/// Runs the tool on `args` (without the program's name).
pub fn main(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let cli = match Cli::try_parse_from(std::iter::once(OsString::from("zeste")).chain(args)) {
        Ok(cli) => cli,
        Err(error) => {
            let _ = error.print();
            return match error.use_stderr() {
                true => ExitCode::from(2),
                false => ExitCode::SUCCESS,
            };
        }
    };
    let outcome = match cli.command {
        Command::New(args) => new::run(&args).map(|()| ExitCode::SUCCESS),
        Command::Add(add) => add::run(&add).map(|()| ExitCode::SUCCESS),
        Command::Inspect(args) => inspect::run(&args),
        Command::Doctor => doctor::run(),
        Command::HelpApp => project::run_app(&[OsString::from("help")]),
        Command::App(args) => external::run(&args),
    };
    match outcome {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
