//! `zeste inspect --update`: the plan made again for the database as it is
//! now (`Plan::update`: every decision kept, what is new to `[skip]`), and
//! written into the file it was read from in place (`Plan::write_update`,
//! with `toml_edit`: a person's comments and order kept).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::{
    DATABASES_COMMENT, DOMAINS_COMMENT, EXTENSIONS_COMMENT, OBJECTS_COMMENT, SKIP_COMMENT,
    TABLES_COMMENT,
};
use crate::Result;
use crate::inspect::Plan;
use crate::inspect::text::quoted;

impl Plan {
    /// This plan made again for `fresh`, a plan proposed for the database
    /// as it is now: every decision of this one is kept, and what nobody
    /// decided about yet goes to `[skip]`.
    ///
    /// - A new table goes to `[skip]`, with the proposal in its reason
    ///   (`new: proposed as "Struct"`): moving it to `[tables]` is a copy.
    ///   An `--apply` after an `--update` writes nothing nobody asked for,
    ///   which matters for a plan trimmed to part of a database.
    /// - A new extension or object goes to `[skip]` too, with the domains
    ///   proposed for it.
    /// - What is gone from the database is dropped: tables, and the
    ///   extensions and objects of `[extensions]`, `[objects]` and `[skip]`
    ///   (`[skip]` may name an extension or an object to leave it out).
    /// - `[domains]` and `[databases]` are kept as they are: no new table is modelled, so no new
    ///   prefix needs a domain.
    ///
    /// Returns the merged plan, what is new (in `[skip]`) and what is gone.
    pub fn update(&self, fresh: &Plan) -> (Plan, BTreeSet<String>, Vec<String>) {
        let mut out = Plan::default();
        let mut new = BTreeSet::new();
        let mut gone = Vec::new();
        let is_table = |t: &str| fresh.tables.contains_key(t) || fresh.skip.contains_key(t);
        let exists = |t: &str| {
            is_table(t) || fresh.extensions.contains_key(t) || fresh.objects.contains_key(t)
        };
        keep(&self.tables, is_table, &mut out.tables, &mut gone);
        keep(&self.skip, exists, &mut out.skip, &mut gone);
        let extension = |name: &str| fresh.extensions.contains_key(name);
        keep(&self.extensions, extension, &mut out.extensions, &mut gone);
        let object = |name: &str| fresh.objects.contains_key(name);
        keep(&self.objects, object, &mut out.objects, &mut gone);
        let decided = |out: &Plan, name: &str| {
            out.tables.contains_key(name)
                || out.skip.contains_key(name)
                || out.extensions.contains_key(name)
                || out.objects.contains_key(name)
        };
        for (name, why) in fresh.found() {
            if !decided(&out, &name) {
                out.skip.insert(name.clone(), why);
                new.insert(name);
            }
        }
        out.domains = self.domains.clone();
        out.databases = self.databases.clone();
        out.api = match (&self.api, &fresh.api) {
            (Some(mine), Some(theirs)) => Some(mine.update(theirs, &new, &out)),
            (mine, theirs) => mine.clone().or_else(|| theirs.clone()),
        };
        (out, new, gone)
    }

    /// What a fresh proposal has, each with what `[skip]` says of it when
    /// nobody decided about it yet: its tables (with the proposal), its
    /// skipped tables (with why), its extensions and objects (with the
    /// domains proposed).
    fn found(&self) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = Vec::new();
        for (table, plan) in &self.tables {
            found.push((
                table.clone(),
                format!("new: proposed as {}", plan.to_text()),
            ));
        }
        for (table, why) in &self.skip {
            found.push((table.clone(), why.clone()));
        }
        for (name, domains) in &self.extensions {
            found.push((
                name.clone(),
                format!("new: an extension, proposed for {}", domains.join(", ")),
            ));
        }
        for (name, domain) in &self.objects {
            found.push((
                name.clone(),
                format!("new: an object, proposed for {domain}"),
            ));
        }
        found
    }

    /// Writes an update into the plan file it was read from, in place:
    /// what is not in `merged` any more is removed, what is new is added at
    /// the end of its section with `# new`, and the rest (comments, blank
    /// lines, the order a person gave) is left as it is. What is gone is
    /// listed at the end of the file.
    pub fn write_update(
        &self,
        document: &mut toml_edit::DocumentMut,
        new: &BTreeSet<String>,
        gone: &[String],
    ) -> Result {
        let text = |map: &BTreeMap<String, String>| -> BTreeMap<String, String> {
            map.iter().map(|(k, v)| (k.clone(), quoted(v))).collect()
        };
        let sections: [(&str, &str, BTreeMap<String, String>); 6] = [
            ("domains", DOMAINS_COMMENT, text(&self.domains)),
            ("databases", DATABASES_COMMENT, text(&self.databases)),
            (
                "extensions",
                EXTENSIONS_COMMENT,
                self.extensions
                    .iter()
                    .map(|(k, d)| {
                        let list: Vec<String> = d.iter().map(|d| quoted(d)).collect();
                        (k.clone(), format!("[{}]", list.join(", ")))
                    })
                    .collect(),
            ),
            ("objects", OBJECTS_COMMENT, text(&self.objects)),
            (
                "tables",
                TABLES_COMMENT,
                self.tables
                    .iter()
                    .map(|(k, t)| (k.clone(), t.to_text()))
                    .collect(),
            ),
            ("skip", SKIP_COMMENT, text(&self.skip)),
        ];
        for (name, comment, wanted) in &sections {
            let section = section(document.as_table_mut(), name, comment, wanted)?;
            sync(section, wanted, new)?;
        }
        if let Some(api) = &self.api {
            if !document.contains_key("api") {
                let written: toml_edit::DocumentMut = api.to_text().parse()?;
                document.insert("api", written["api"].clone());
            }
            let table = document["api"]
                .as_table_mut()
                .ok_or("[api] is not a table")?;
            let wanted = text(&api.skip);
            let skip = section(table, "skip", "", &wanted)?;
            sync(skip, &wanted, new)?;
        }
        if !gone.is_empty() {
            let mut trailing = document.trailing().as_str().unwrap_or("").to_owned();
            for name in gone {
                let _ = writeln!(trailing, "# gone from the database: {name}");
            }
            document.set_trailing(trailing);
        }
        Ok(())
    }
}

/// The entries of `mine` that still `exist` copied to `out`; the others'
/// names pushed to `gone`.
fn keep<V: Clone>(
    mine: &BTreeMap<String, V>,
    exists: impl Fn(&str) -> bool,
    out: &mut BTreeMap<String, V>,
    gone: &mut Vec<String>,
) {
    for (name, value) in mine {
        match exists(name) {
            true => {
                out.insert(name.clone(), value.clone());
            }
            false => gone.push(name.clone()),
        }
    }
}

/// The section `name` of `parent`, made (with `comment` above it) when it
/// is missing and something goes in it.
fn section<'a>(
    parent: &'a mut toml_edit::Table,
    name: &str,
    comment: &str,
    wanted: &BTreeMap<String, String>,
) -> Result<&'a mut toml_edit::Table> {
    if !parent.contains_key(name) {
        let mut table = toml_edit::Table::new();
        // An empty section is written too, as a first proposal has it, only
        // when something goes in it.
        table.set_implicit(wanted.is_empty());
        table.decor_mut().set_prefix(comment);
        parent.insert(name, toml_edit::Item::Table(table));
    }
    Ok(parent[name]
        .as_table_mut()
        .ok_or_else(|| format!("[{name}] is not a table"))?)
}

/// Makes `table`'s entries those of `wanted` (key → the value as TOML):
/// those it lacks added at its end, marked `# new` when in `new`; those
/// `wanted` lacks removed. An entry in both is left as it is written.
fn sync(
    table: &mut toml_edit::Table,
    wanted: &BTreeMap<String, String>,
    new: &BTreeSet<String>,
) -> Result {
    let extra: Vec<String> = table
        .iter()
        .map(|(k, _)| k.to_owned())
        .filter(|k| !wanted.contains_key(k))
        .collect();
    for key in extra {
        table.remove(&key);
    }
    for (key, value) in wanted {
        if table.contains_key(key) {
            continue;
        }
        let mut value: toml_edit::Value = value
            .parse()
            .map_err(|e| format!("{key}: {value} is not a TOML value: {e}"))?;
        if new.contains(key) {
            value.decor_mut().set_suffix("  # new");
        }
        table.insert(key, toml_edit::Item::Value(value));
    }
    Ok(())
}
