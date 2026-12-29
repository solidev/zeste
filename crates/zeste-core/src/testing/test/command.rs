//! A command run in a test ([`Test::command`]): a plugin's, or the
//! application's own given its command line ([`CommandBuilder::cli`]); a
//! [`CommandBuilder`] gives its answers and variables, then runs it on the
//! test's database, as the command line would.

use std::future::{Future, IntoFuture};
use std::pin::Pin;

use super::Test;

impl Test {
    /// A command of the application's command line, run on the test's
    /// database: a plugin's (zeste-auth's `createsuperuser`), or, with
    /// [`.cli(&cli)`](CommandBuilder::cli), one the application added with
    /// `Cli::command`:
    /// `t.command("createsuperuser", ["--noinput", "--username", "admin"])
    /// .variable("ZESTE_SUPERUSER_PASSWORD", "…").await`, its questions
    /// answered by `.answers([..])`. Its error, in words.
    pub fn command<S: Into<String>>(
        &self,
        name: &str,
        args: impl IntoIterator<Item = S>,
    ) -> CommandBuilder<'_> {
        CommandBuilder {
            test: self,
            name: name.to_owned(),
            args: args.into_iter().map(Into::into).collect(),
            answers: None,
            variables: Vec::new(),
            #[cfg(feature = "cli")]
            cli: None,
        }
    }
}

/// [`Test::command`]: its answers and variables, then awaited.
#[must_use = "a command runs when awaited"]
pub struct CommandBuilder<'t> {
    test: &'t Test,
    name: String,
    args: Vec<String>,
    answers: Option<Vec<String>>,
    variables: Vec<(String, String)>,
    /// The command line whose own commands are looked up first.
    #[cfg(feature = "cli")]
    cli: Option<&'t crate::cli::Cli>,
}

impl<'t> CommandBuilder<'t> {
    /// The answers to its questions, in order, as typed on a terminal.
    pub fn answers<S: Into<String>>(mut self, answers: impl IntoIterator<Item = S>) -> Self {
        self.answers = Some(answers.into_iter().map(Into::into).collect());
        self
    }

    /// The application's command line (`app::cli()`, the `Cli` its
    /// `main` runs): its own commands (`Cli::command`) found first, then
    /// the plugins', as `app <command>` finds them.
    #[cfg(feature = "cli")]
    pub fn cli(mut self, cli: &'t impl AsRef<crate::cli::Cli>) -> Self {
        self.cli = Some(cli.as_ref());
        self
    }

    /// An environment variable it reads, for it alone.
    pub fn variable(mut self, name: &str, value: &str) -> Self {
        self.variables.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Runs it: its error, in words.
    pub async fn run(self) -> Result<(), String> {
        #[cfg(feature = "cli")]
        if let Some(own) = self.cli.and_then(|cli| cli.own(&self.name)) {
            return own.run(self.input()).await.map_err(|e| e.to_string());
        }
        let input = self.input();
        let name = &self.name;
        let Some(command) = self
            .test
            .app
            .plugin_commands()
            .iter()
            .find(|command| command.name == *name)
        else {
            return Err(format!(
                "no command `{name}` among the plugins'; one of the application's own \
                 (`Cli::command`) is run given its command line: \
                 `t.command(\"{name}\", ..).cli(&app::cli())`"
            ));
        };
        (command.run)(input)
            .await
            .map_err(|error| error.to_string())
    }
}

impl CommandBuilder<'_> {
    /// What the command is given: the test's application and database,
    /// the arguments, answers and variables.
    fn input(&self) -> zeste_api::CommandInput {
        let test = self.test;
        let mut input =
            zeste_api::CommandInput::on(test.app.clone(), self.args.clone(), test.db.clone());
        if let Some(answers) = &self.answers {
            input = input.answers(answers.clone());
        }
        for (name, value) in &self.variables {
            input = input.variable(name, value);
        }
        input
    }
}

impl<'t> IntoFuture for CommandBuilder<'t> {
    type Output = Result<(), String>;
    type IntoFuture = Pin<Box<dyn Future<Output = Result<(), String>> + 't>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.run())
    }
}
