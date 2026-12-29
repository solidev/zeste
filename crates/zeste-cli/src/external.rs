//! Commands of tools of their own, cargo's way: `zeste xyz …` that the tool
//! does not know runs `zeste-xyz …` when one is on the `PATH`, else the
//! application's own command (`cargo run -p <app> -- xyz …`); `zeste add
//! kind …` that it does not know runs `zeste-add-kind …`. Such a tool gets
//! the project's root in `ZESTE_PROJECT` (when the tool runs in one), and
//! writes the project with this crate as a library (`zeste_cli::project`,
//! `zeste_cli::add`, `zeste_cli::edit`, `zeste_cli::names`).

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::Result;
use crate::project::{Project, run_app};

/// `zeste xyz …`: `zeste-xyz` on the `PATH`, else the application's command.
pub fn run(args: &[OsString]) -> Result<ExitCode> {
    let Some(name) = args.first().and_then(|a| a.to_str()) else {
        return run_app(args);
    };
    match on_path(&format!("zeste-{name}")) {
        Some(tool) => spawn(tool, &args[1..]),
        None => run_app(args),
    }
}

/// `zeste add kind …`: `zeste-add-kind` on the `PATH`.
pub fn run_add(args: &[OsString]) -> Result {
    let kind = args.first().and_then(|a| a.to_str()).unwrap_or_default();
    let name = format!("zeste-add-{kind}");
    let tool = on_path(&name).ok_or_else(|| {
        format!(
            "zeste add {kind}: not a kind the tool knows (domain, layer, model, resource), and no \
             `{name}` on the PATH: install the crate that gives it (`zeste add pages` is \
             `cargo install zeste-pages-cli`)"
        )
    })?;
    match spawn(tool, &args[1..])? {
        code if code == ExitCode::SUCCESS => Ok(()),
        _ => Err(format!("{name} failed").into()),
    }
}

/// Runs `tool` with `args`, the project's root in `ZESTE_PROJECT`.
fn spawn(tool: PathBuf, args: &[OsString]) -> Result<ExitCode> {
    let mut command = std::process::Command::new(&tool);
    command.args(args);
    if let Ok(project) = Project::find() {
        command.env("ZESTE_PROJECT", &project.root);
    }
    let status = command
        .status()
        .map_err(|error| format!("{}: {error}", tool.display()))?;
    Ok(match status.code() {
        Some(0) => ExitCode::SUCCESS,
        Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        None => ExitCode::FAILURE,
    })
}

/// The executable `name` on the `PATH`, if any.
fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
}
