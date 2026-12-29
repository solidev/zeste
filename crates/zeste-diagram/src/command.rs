//! `zeste diagram`: a command of the application's line given by this
//! crate as soon as zeste's feature `diagram` is on ([`Command`], which the
//! facade's `zeste::cli::main` installs), its options read into a
//! [`Diagram`](crate::Diagram).

use zeste::api::{CommandError, CommandInput, Plugin, Setup};

use crate::{Columns, Diagram, Format};

/// What `zeste diagram` says of itself in `help`.
const ABOUT: &str = "the models and their relations, to draw: --format d2 (by default), \
mermaid, dot, plantuml; --domains a,b, --tables t,u: only these; --exclude r,s: without \
these relations (fk, m2m, declared, unfollowed; a name; table.column); --columns \
all|keys|none; --types; --on-delete; --group (by domain); --out FILE";

/// The command `diagram`, as a plugin: the facade installs it when the
/// feature is on, so that `zeste diagram` needs no `.with(..)`.
pub struct Command;

impl Plugin for Command {
    fn install(self, setup: &mut Setup<'_>) {
        setup.command("diagram", ABOUT, |input| async move { run(input) });
    }
}

/// `diagram`: the models drawn in the format the options ask for, to the
/// standard output or `--out FILE`.
fn run(input: CommandInput) -> Result<(), CommandError> {
    let mut args = Args(input.args.clone());
    let diagram = diagram_of(&mut args).map_err(CommandError::from)?;
    let out = args.take("--out");
    args.nothing_else().map_err(CommandError::from)?;
    let source = diagram.draw(&input.app).map_err(CommandError::from)?;
    match out {
        Some(path) => std::fs::write(&path, source)
            .map_err(|error| CommandError::from(format!("{path}: {error}")))?,
        None => print!("{source}"),
    }
    Ok(())
}

/// The command's arguments, taken one by one.
struct Args(Vec<String>);

impl Args {
    /// The value of `--name value` or `--name=value`, taken out.
    fn take(&mut self, name: &str) -> Option<String> {
        let prefix = format!("{name}=");
        if let Some(at) = self.0.iter().position(|a| a.starts_with(&prefix)) {
            return Some(self.0.remove(at)[prefix.len()..].to_owned());
        }
        let at = self.0.iter().position(|a| a == name)?;
        self.0.remove(at);
        (at < self.0.len()).then(|| self.0.remove(at))
    }

    /// Whether `--name` was given, taken out.
    fn flag(&mut self, name: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|a| a != name);
        self.0.len() != before
    }

    /// An error for what is left.
    fn nothing_else(&self) -> Result<(), String> {
        match self.0.first() {
            None => Ok(()),
            Some(other) => Err(format!("diagram: unknown argument `{other}`")),
        }
    }
}

/// What `diagram`'s options ask for.
fn diagram_of(args: &mut Args) -> Result<Diagram, String> {
    let format = match args.take("--format") {
        None => Format::D2,
        Some(name) => Format::parse(&name).ok_or_else(|| {
            format!("--format {name}: the formats are d2, mermaid, dot and plantuml")
        })?,
    };
    let list = |value: Option<String>| -> Vec<String> {
        value
            .map(|v| {
                v.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    };
    let domains = list(args.take("--domains"));
    let tables = list(args.take("--tables"));
    let exclude = list(args.take("--exclude"));
    let columns = match args.take("--columns").as_deref() {
        None | Some("all") => Columns::All,
        Some("keys") => Columns::Keys,
        Some("none") => Columns::None,
        Some(other) => return Err(format!("--columns {other}: all, keys or none")),
    };
    Ok(Diagram::new(format)
        .domains(&domains)
        .tables(&tables)
        .exclude(&exclude)
        .columns(columns)
        .types(args.flag("--types"))
        .on_delete(args.flag("--on-delete"))
        .group(args.flag("--group")))
}
