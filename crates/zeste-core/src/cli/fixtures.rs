//! `dumpdata` and `loaddata`: the rows of the application's tables as
//! fixtures, in Django's format ([`zeste_db::fixtures`]).

use zeste_db::Db;
use zeste_db::serde_json::{self, Value};

use super::{Cli, Options, Result, tables_of};

impl Cli {
    /// `dumpdata [TABLE...] [--output FILE]`: every row of the tables
    /// named (a table's name, or Django's `app.model`), of every table
    /// without one, as a JSON list; in `FILE`, or printed.
    pub(super) async fn dumpdata(&self, mut options: Options) -> Result {
        let output = options.take("--output");
        let url = options.database()?;
        let named = std::mem::take(&mut options.rest);
        let every = tables_of(&self.app, options.target());
        let tables = match named.is_empty() {
            true => every,
            false => {
                let mut chosen = Vec::new();
                for name in &named {
                    let wanted = name.to_ascii_lowercase().replace('.', "_");
                    let table = every
                        .iter()
                        .find(|t| t.name == name.as_str() || t.name == wanted)
                        .ok_or_else(|| {
                            format!("dumpdata: `{name}` is no table of the application")
                        })?;
                    chosen.push(*table);
                }
                chosen
            }
        };
        let objects = zeste_db::fixtures::dump(&Db::connect(&url)?, &tables).await?;
        let text = serde_json::to_string_pretty(&Value::Array(objects))?;
        match output {
            Some(path) => std::fs::write(&path, text + "\n")?,
            None => println!("{text}"),
        }
        Ok(())
    }

    /// `loaddata FILE...`: the fixtures of each file (a JSON list) written
    /// into the tables, all files in one transaction.
    pub(super) async fn loaddata(&self, mut options: Options) -> Result {
        let url = options.database()?;
        let files = std::mem::take(&mut options.rest);
        if files.is_empty() {
            return Err("loaddata: name a fixture file (a JSON list)".into());
        }
        let mut objects = Vec::new();
        for file in &files {
            let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            match serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))? {
                Value::Array(list) => objects.extend(list),
                _ => return Err(format!("{file}: a fixture is a JSON list of objects").into()),
            }
        }
        let tables = tables_of(&self.app, options.target());
        let loaded = zeste_db::fixtures::load(&Db::connect(&url)?, &tables, &objects).await?;
        let rows: usize = loaded.tables.iter().map(|(_, n)| n).sum();
        println!(
            "Installed {rows} object(s) from {} fixture(s) into {} table(s).",
            files.len(),
            loaded.tables.len()
        );
        Ok(())
    }
}
