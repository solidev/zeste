//! The migrations on disk: reading a folder (or what was compiled in), the
//! header of a migration file, and the folder's index, `embedded.rs`.
//!
//! A migration is `NNNN_name.sql`, its first lines saying what it depends
//! on, beside `NNNN_name.state.json`, the domain's schema once it is
//! applied: [`recorded_state`] reads the last one.

use std::path::{Path, PathBuf};

use super::state::State;
use super::{Domain, INDEX, failed};
use crate::Error;

/// A migration of a domain, by its name (`0003_family_color`).
pub type Key = (String, String);

/// A migration as it is on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    /// Its domain.
    pub domain: String,
    /// Its name, its file's without `.sql` (`0003_family_color`).
    pub name: String,
    /// The migrations of other domains it must come after.
    pub depends: Vec<Key>,
    /// The file's text.
    pub sql: String,
    /// The file.
    pub path: PathBuf,
}

pub(super) const HEADER: &str = "-- zeste migration: ";

pub(super) const DEPENDS: &str = "-- depends: ";

fn read_migration(domain: &str, path: &Path) -> Result<Migration, Error> {
    let sql = std::fs::read_to_string(path).map_err(|e| failed(format!("{path:?}: {e}")))?;
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| failed(format!("{path:?}: not a migration file name")))?
        .to_owned();
    parse_migration(domain, name, sql, path)
}

fn parse_migration(
    domain: &str,
    name: String,
    sql: String,
    path: &Path,
) -> Result<Migration, Error> {
    let mut depends = Vec::new();
    for line in sql.lines().take_while(|line| line.starts_with("--")) {
        if let Some(rest) = line.strip_prefix(DEPENDS) {
            match rest.trim().split_once(' ') {
                Some((domain, name)) => depends.push((domain.to_owned(), name.trim().to_owned())),
                None => return Err(failed(format!("{path:?}: cannot read `{line}`"))),
            }
        }
    }
    Ok(Migration {
        domain: domain.to_owned(),
        name,
        depends,
        sql,
        path: path.to_owned(),
    })
}

/// The migrations of a domain as they are applied, in order: those
/// compiled into the binary, or without them those of its folder.
pub fn migrations_of(domain: &Domain) -> Result<Vec<Migration>, Error> {
    let Some((embedded, _)) = domain.embedded else {
        return written(domain);
    };
    embedded
        .iter()
        .map(|(name, sql)| {
            let path = domain.dir.join(format!("{name}.sql"));
            parse_migration(&domain.name, (*name).to_owned(), (*sql).to_owned(), &path)
        })
        .collect()
}

/// The migrations in a domain's folder, in order: what [`make`](super::make) continues.
pub fn written(domain: &Domain) -> Result<Vec<Migration>, Error> {
    let entries = match std::fs::read_dir(&domain.dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(failed(format!("{:?}: {e}", domain.dir))),
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "sql"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| read_migration(&domain.name, path))
        .collect()
}

pub(super) fn state_path(migration: &Path) -> PathBuf {
    migration.with_extension("state.json")
}

/// The text of a folder's index: its migrations, for the compiler.
fn index_text(migrations: &[Migration]) -> String {
    let mut text = String::from(
        "// The migrations of this folder, for the binary: written by `make`, not by hand.\n(\n    &[\n",
    );
    for migration in migrations {
        text.push_str(&format!(
            "        ({:?}, include_str!({:?})),\n",
            migration.name,
            format!("{}.sql", migration.name)
        ));
    }
    text.push_str("    ],\n");
    match migrations.last() {
        Some(last) => text.push_str(&format!(
            "    include_str!({:?}),\n",
            format!("{}.state.json", last.name)
        )),
        None => text.push_str("    \"\",\n"),
    }
    text + ")\n"
}

/// Rewrites the index of each folder that is not what its files are.
/// Returns the domains whose index changed.
pub fn write_indexes(domains: &[Domain]) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    for domain in domains {
        let text = index_text(&written(domain)?);
        let path = domain.dir.join(INDEX);
        if std::fs::read_to_string(&path).is_ok_and(|now| now == text) {
            continue;
        }
        std::fs::create_dir_all(&domain.dir)
            .and_then(|()| std::fs::write(&path, text))
            .map_err(|e| failed(format!("{path:?}: {e}")))?;
        out.push(domain.name.clone());
    }
    Ok(out)
}

/// The domains whose index is not what their folder has: a migration
/// added or removed by hand. The binary would not have it.
pub fn stale_indexes(domains: &[Domain]) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    for domain in domains {
        let migrations = written(domain)?;
        let now = std::fs::read_to_string(domain.dir.join(INDEX)).ok();
        let fresh = match now {
            Some(now) => now == index_text(&migrations),
            // No folder at all is a domain without migrations.
            None => migrations.is_empty() && domain.embedded.is_none(),
        };
        if !fresh {
            out.push(domain.name.clone());
        }
    }
    Ok(out)
}

/// The state the domain's last migration left: empty before the first.
pub fn recorded_state(domain: &Domain) -> Result<State, Error> {
    let Some(last) = written(domain)?.pop() else {
        return Ok(State::default());
    };
    let path = state_path(&last.path);
    let text = std::fs::read_to_string(&path).map_err(|e| failed(format!("{path:?}: {e}")))?;
    serde_json::from_str(&text).map_err(|e| failed(format!("{path:?}: {e}")))
}
