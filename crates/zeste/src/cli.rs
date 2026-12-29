//! The application's command line: zeste-core's ([`zeste_core::cli`]), with
//! the commands of the plugin crates whose features are on (`zeste
//! diagram`, `zeste messages`), which need no `.with(..)`. [`main`] and [`Cli::new`] both
//! add them: an application with commands of its own keeps zeste's.

pub use zeste_core::cli::*;

use crate::api::CommandInput;

/// The application's commands, run with the process's arguments: what
/// an application's `main` calls (`zeste::cli::main(app())`), with the
/// plugin crates' commands.
pub fn main(app: crate::Application) -> std::process::ExitCode {
    zeste_core::cli::main(with_commands(app))
}

/// `app` with the commands of the plugin crates whose features are on.
pub fn with_commands(app: crate::Application) -> crate::Application {
    #[cfg(feature = "diagram")]
    let app = app.with(zeste_diagram::Command);
    #[cfg(feature = "translate")]
    let app = app.with(zeste_translate::Command);
    app
}

/// The command line of an application: zeste's commands, the plugin
/// crates', and the application's own. zeste-core's
/// [`Cli`](zeste_core::cli::Cli), given the plugin crates' commands.
pub struct Cli(zeste_core::cli::Cli);

impl Cli {
    /// The command line of `app`: zeste's commands and the plugins', the
    /// application's added with [`Cli::command`], zeste's server unless
    /// [`Cli::serve`] gives another.
    pub fn new(app: crate::Application) -> Cli {
        Cli(zeste_core::cli::Cli::new(with_commands(app)))
    }

    /// A command of the application's own, listed in the usage with
    /// `about`; given a [`CommandInput`] (`cmd.app`, `cmd.args`,
    /// `cmd.db()?`). A name of zeste's is taken by the application's.
    pub fn command<F>(self, name: &str, about: &str, run: F) -> Cli
    where
        F: AsyncFn(CommandInput) -> Result + 'static,
    {
        Cli(self.0.command(name, about, run))
    }

    /// What `serve` runs, in place of zeste's server. The command, its
    /// options and its place in the usage stay zeste's.
    pub fn serve<F>(self, serve: F) -> Cli
    where
        F: AsyncFn(&crate::Application, Serve) -> std::io::Result<()> + 'static,
    {
        Cli(self.0.serve(serve))
    }

    /// Runs the command of the process's arguments.
    pub fn main(self) -> std::process::ExitCode {
        self.0.main()
    }

    /// Runs the command of `args` (without the program's name).
    pub fn main_with(self, args: &[String]) -> std::process::ExitCode {
        self.0.main_with(args)
    }

    /// Runs the command of `args`, in the caller's runtime.
    pub async fn run(&self, args: &[String]) -> Result {
        self.0.run(args).await
    }

    /// The usage: every command, zeste's, the plugins' and the
    /// application's.
    pub fn usage(&self) -> String {
        self.0.usage()
    }
}

/// zeste-core's command line inside: what a test's
/// `t.command(..).cli(&cli)` reads the application's own commands from.
impl AsRef<zeste_core::cli::Cli> for Cli {
    fn as_ref(&self) -> &zeste_core::cli::Cli {
        &self.0
    }
}

#[cfg(test)]
mod tests;
