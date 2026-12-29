//! How the options are read: `Options::parse` takes `--database URL` and
//! `--to NAME` out of what follows the command's name, and keeps the rest.
//!
//! A command then takes its own options from the rest (`take`, `flag`),
//! says what it refuses (`no_database`, `every_database`), and fails on
//! what is left (`nothing_else`): an option no command reads is an error,
//! never ignored.

use super::{Options, Result};

impl Options {
    /// `--database` and `--to` taken out of `args`, the rest kept in order.
    pub(super) fn parse(args: &[String]) -> Result<Options> {
        let mut options = Options {
            database: None,
            to: None,
            rest: Vec::new(),
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            if arg == "--database" {
                let url = args.next().ok_or("--database needs a URL")?;
                options.database = Some(url.clone());
            } else if let Some(url) = arg.strip_prefix("--database=") {
                options.database = Some(url.to_owned());
            } else if arg == "--to" {
                let name = args.next().ok_or("--to needs a database's name")?;
                options.to = Some(name.clone());
            } else if let Some(name) = arg.strip_prefix("--to=") {
                options.to = Some(name.to_owned());
            } else {
                options.rest.push(arg.clone());
            }
        }
        Ok(options)
    }

    /// The database `--to` names, `default` without it.
    pub(super) fn target(&self) -> &str {
        self.to.as_deref().unwrap_or(zeste_query::DEFAULT_DATABASE)
    }

    /// The database's address: `--database`, today's bare argument
    /// (`migrate postgres://…`, accepted for a while), or `DATABASE_URL`;
    /// for `--to stats`, `DATABASE_URL_STATS`.
    pub(super) fn database(&mut self) -> Result<String> {
        if let Some(url) = self.database.take() {
            return Ok(url);
        }
        if let Some(at) = self
            .rest
            .iter()
            .position(|arg| arg.starts_with("postgres://") || arg.starts_with("postgresql://"))
        {
            return Ok(self.rest.remove(at));
        }
        let variable = match self.target() {
            zeste_query::DEFAULT_DATABASE => "DATABASE_URL".to_owned(),
            name => format!("DATABASE_URL_{}", name.to_uppercase().replace('-', "_")),
        };
        std::env::var(&variable)
            .map_err(|_| format!("no database: set {variable}, or give --database URL").into())
    }

    /// No `--to`: for a command that works on every database's models.
    pub(super) fn every_database(&self) -> Result {
        match self.to {
            Some(_) => Err("this command works on every database's models: no --to".into()),
            None => Ok(()),
        }
    }

    /// No `--database`: for a command that reads no database.
    pub(super) fn no_database(&self) -> Result {
        match self.database {
            Some(_) => Err("this command uses no database".into()),
            None => Ok(()),
        }
    }

    /// The value of `--name VALUE` or `--name=VALUE`, taken out.
    pub(super) fn take(&mut self, name: &str) -> Option<String> {
        let prefix = format!("{name}=");
        if let Some(at) = self.rest.iter().position(|arg| arg.starts_with(&prefix)) {
            return Some(self.rest.remove(at)[prefix.len()..].to_owned());
        }
        let at = self.rest.iter().position(|arg| arg == name)?;
        if at + 1 >= self.rest.len() {
            return None;
        }
        self.rest.remove(at);
        Some(self.rest.remove(at))
    }

    /// An error naming the first argument no option of the command took.
    pub(super) fn nothing_else(&self) -> Result {
        match self.rest.first() {
            Some(arg) => Err(format!("unexpected argument `{arg}`").into()),
            None => Ok(()),
        }
    }
}
